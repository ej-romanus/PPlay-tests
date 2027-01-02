//! Black that is part of a film's own pictures.

use pplay_draw::geom::{Rect, Size, rect};

/// As parts of a picture's height and width. A film from a Blu-ray is always stored as 16:9, so a wider one has bars above and below it, and an old series
/// often has them at its sides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlackBars { pub top: f64, pub bottom: f64, pub left: f64, pub right: f64 }

/// How bright the dots of a picture are, as the decoder has them: one byte each, or two of which the upper bits count.
#[derive(Clone, Copy)]
pub struct Dots<'a> { bytes: &'a [u8], width: usize, height: usize, stride: usize, is_deep: bool }

impl<'a> Dots<'a> {
    /// - `stride`: from one line to the next, in bytes.
    ///
    /// `None` for a picture that is too small to say anything, or whose bytes aren't all there.
    pub fn new(bytes: &'a [u8], width: usize, height: usize, stride: usize, is_deep: bool) -> Option<Dots<'a>> {
        let line = if is_deep { width * 2 } else { width };
        (width >= 64 && height >= 64 && stride >= line && bytes.len() >= stride * (height - 1) + line).then_some(Dots { bytes, width, height, stride, is_deep })
    }

    /// From 0 to 255.
    fn at(&self, x: usize, y: usize) -> u8 { self.bytes[y * self.stride + if self.is_deep { x * 2 + 1 } else { x }] }
}

/// Of 255. Video has its black at 16, and compression leaves a little on it.
const BLACK: u8 = 20;

impl BlackBars {
    /// The film goes up to all of its edges.
    pub const NOTHING: BlackBars = BlackBars { top: 0.0, bottom: 0.0, left: 0.0, right: 0.0 };

    /// Where the film itself is, in a picture of this size.
    pub fn film(&self, size: Size) -> Rect {
        rect(size.w * self.left, size.h * self.top, size.w * (1.0 - self.left - self.right), size.h * (1.0 - self.top - self.bottom))
    }

    /// What is black at the edges of a picture, or `None` if it says nothing: it is dark, or what is in it has no straight edges.
    pub fn of(dots: &Dots) -> Option<BlackBars> {
        let (width, height) = (dots.width, dots.height);
        let (top, bottom) = (bar(height, width, |line, at| dots.at(at, line))?, bar(height, width, |line, at| dots.at(at, height - 1 - line))?);
        let (left, right) = (bar(width, height, |line, at| dots.at(line, at))?, bar(width, height, |line, at| dots.at(width - 1 - line, at))?);
        // They are made to be alike. If they aren't, one of them is a dark part of the film.
        if top.abs_diff(bottom) > (height / 100).max(4) || left.abs_diff(right) > (width / 100).max(4) { return None }
        let part = |bar: usize, whole: usize| if bar == 0 { 0.0 } else { (bar + 1) as f64 / whole as f64 };     // the first line is often half black
        Some(BlackBars { top: part(top, height), bottom: part(bottom, height), left: part(left, width), right: part(right, width) })
    }

    /// Whether something other than black is where these bars are. Then they are none after all: a film that changes its shape, or words in them.
    pub fn hold(&self, dots: &Dots) -> bool {
        // Next to the film a little of it spills over.
        let lines = |part: f64, whole: usize| ((part * whole as f64) as usize).saturating_sub(4).min(whole);
        let (rows, below) = (lines(self.top, dots.height), lines(self.bottom, dots.height));
        let (columns, beside) = (lines(self.left, dots.width), lines(self.right, dots.width));
        let is_black = |xs: std::ops::Range<usize>, ys: std::ops::Range<usize>| {
            let mut lit = 0;
            for y in ys.step_by(2) {
                lit += xs.clone().step_by(4).filter(|x| dots.at(*x, y) > BLACK + 8).count();
                if lit > 12 { return false }
            }
            true
        };
        is_black(0..dots.width, 0..rows) && is_black(0..dots.width, dots.height - below..dots.height)
            && is_black(0..columns, 0..dots.height) && is_black(dots.width - beside..dots.width, 0..dots.height)
    }

    fn is_like(&self, other: &BlackBars) -> bool {
        [(self.top, other.top), (self.bottom, other.bottom), (self.left, other.left), (self.right, other.right)].iter().all(|(one, other)| (one - other).abs() < 0.004)
    }
}

/// How many black lines there are from an edge on. The film has to begin along most of the line where they end, or it is
/// only something bright on a black picture, such as a title.
fn bar(lines: usize, across: usize, dot: impl Fn(usize, usize) -> u8) -> Option<usize> {
    let (step, most) = ((across / 160).max(1), lines * 2 / 5);
    let lit = |line: usize| {
        let (mut count, mut all) = (0, 0);
        for at in (step / 2..across).step_by(step) {
            all += 1;
            if dot(line, at) > BLACK { count += 1 }
        }
        count as f64 / all as f64
    };
    let first = (0..most).find(|line| lit(*line) > 0.02)?;
    if first <= 2 { return Some(0) }
    (first..first + 5).any(|line| lit(line) > 0.6).then_some(first)
}

/// Makes up its mind about the bars from one picture after another. They are only cut away once several pictures agree, and come
/// back as soon as there is something in them.
#[derive(Clone, Copy, Debug, Default)]
pub struct BarsJudge {
    bars: BlackBars,
    is_done: bool,
    last: Option<BlackBars>,
    since: f64,
    alike: u32,
    looks: u32,
    was_wrong: bool,
}

impl BarsJudge {
    pub fn bars(&self) -> BlackBars { self.bars }
    /// Nothing will change any more.
    pub fn is_done(&self) -> bool { self.is_done }

    /// - `seen`: of a picture, or `None` if it says nothing.
    /// - `time`: where in the film it is, in seconds.
    pub fn see(&mut self, seen: Option<BlackBars>, time: f64) {
        if self.is_done || self.bars != BlackBars::NOTHING { return }
        self.looks += 1;
        let Some(seen) = seen else {
            // Dark for minutes on end.
            if self.looks > 1200 { self.is_done = true }
            return;
        };
        if self.last.is_some_and(|last| last.is_like(&seen)) && time >= self.since { self.alike += 1 } else { (self.last, self.since, self.alike) = (Some(seen), time, 1) }
        if seen.is_like(&BlackBars::NOTHING) {
            // A studio's sign can fill a picture whose film doesn't.
            if self.alike >= 160 { self.is_done = true }
        } else if self.alike >= 4 && time - self.since >= if self.was_wrong { 240.0 } else { 1.5 } {
            self.bars = seen;
        }
    }

    /// There was something in them. It can have been one card before the film, but a film that does it twice changes its shape.
    pub fn give_back(&mut self) {
        if self.bars == BlackBars::NOTHING { return }
        *self = BarsJudge { is_done: self.was_wrong, was_wrong: true, since: self.since, ..BarsJudge::default() };
    }
}

/// Looks at the pictures of a film for as long as bars would make it smaller. Whoever has the pictures gives it one every `EVERY` seconds while `is_on`.
#[derive(Clone, Copy, Debug, Default)]
pub struct BarsWatch { bars: BlackBars, judge: BarsJudge, is_on: bool }

impl BarsWatch {
    pub const EVERY: f64 = 0.25;

    /// The bars to cut away.
    pub fn bars(&self) -> BlackBars { self.bars }
    pub fn is_on(&self) -> bool { self.is_on }

    /// Whether bars would matter now. A film that is left alone isn't looked at, and costs nothing.
    pub fn set(&mut self, on: bool) { self.is_on = on && !self.judge.is_done() }

    /// What to do with a picture, away from the window's thread: `saw` takes the answer.
    pub fn look(&self) -> impl FnOnce(&Dots) -> (Option<BlackBars>, bool) + Send + 'static {
        let cut = self.judge.bars();
        move |dots| if cut == BlackBars::NOTHING { (BlackBars::of(dots), true) } else { (None, cut.hold(dots)) }
    }

    /// The bars to cut away from now on, if that changes.
    pub fn saw(&mut self, (seen, holds): (Option<BlackBars>, bool), time: f64) -> Option<BlackBars> {
        if !self.is_on { return None }
        if holds { self.judge.see(seen, time) } else { self.judge.give_back() }
        if self.judge.is_done() { self.is_on = false }
        if self.judge.bars() == self.bars { return None }
        self.bars = self.judge.bars();
        Some(self.bars)
    }
}
