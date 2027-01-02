//! How a line in the viewer's style stands on a screen where the film's own will.

use super::SubtitleSample;
use pplay_draw::geom::{Point, Rect, Size, point, rect, size};
use unicode_normalization::char::is_combining_mark;

/// How lines fit into a screen from where their middle is. Near a side they break into more and shorter lines, as a ball gets higher
/// that is pressed against a wall. The engine does the same for the film's own lines.
#[derive(Clone, Debug, PartialEq)]
pub struct SubtitleSpread {
    /// Which words are on each line.
    pub lines: Vec<Vec<usize>>,
    /// Below 1 where even the whole screen is too small for them.
    pub small: f64,
    pub size: Size,
    /// How wide they may be there.
    pub room: f64,
    /// Whether the side of the screen has pressed them together.
    pub is_pressed: bool,
    /// Whether the viewer says how wide they may be.
    pub is_wide: bool,
}

/// How lines break.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Breaking<'a> {
    /// The words that begin a line in any case, as long as there is room.
    pub breaks: &'a [usize],
    pub space: f64,
    /// How wide the viewer wants them at most. The breaks don't count then.
    pub wide: Option<f64>,
}

/// The narrowest they get, in heights of a line.
const LEAST_WIDE: f64 = 4.5;

impl SubtitleSpread {
    pub fn gap(screen: Size) -> f64 { 0.018 * screen.w.min(screen.h) }

    /// - `words`: how large each word is.
    /// - `middle`: from the left. Lines may be as wide as that leaves on both sides.
    pub fn of(words: &[Size], how: Breaking, middle: f64, screen: Size) -> SubtitleSpread {
        let Breaking { space, wide, .. } = how;
        let breaks = if wide.is_none() { how.breaks } else { &[] };
        let gap = SubtitleSpread::gap(screen);
        let (full, highest) = ((screen.w - 2.0 * gap).max(1.0), (screen.h - 2.0 * gap).max(1.0));
        let line = words.iter().map(|word| word.h).fold(1.0, f64::max);
        // A hair more than wanted, so that rounding doesn't break a line that just fits.
        let wanted = (2.0 * (middle.min(screen.w - middle) - gap)).min(wide.unwrap_or(f64::INFINITY) + 0.5);
        let mut room = full.min((LEAST_WIDE * line).min(full).max(wanted));
        let mut small = 1.0;
        let mut widths: Vec<f64> = Vec::with_capacity(words.len());
        loop {
            widths.clear();
            widths.extend(words.iter().map(|word| word.w * small));
            let natural = broken(&widths, breaks, space * small, f64::INFINITY);
            let fits = natural.iter().all(|line| width(line, &widths, space * small) <= room);
            let lines = if fits { natural } else { balanced(&widths, space * small, room) };
            let all = size(lines.iter().map(|line| width(line, &widths, space * small)).fold(0.0, f64::max), lines.len() as f64 * line * small);
            if small > 0.03 {
                if all.h > highest {
                    if room < full { room = full.min(room * 1.1) } else { small *= 0.95 }
                    continue;
                }
                if all.w > full {
                    small *= 0.95;
                    continue;
                }
            }
            return SubtitleSpread { lines, small, size: all, room, is_pressed: !fits && room < full, is_wide: wide.is_some() };
        }
    }

    /// Where the middle of the lines goes that somebody wants there, so that all of them stay on the screen.
    pub fn middle_near(&self, wanted: Point, screen: Size) -> Point {
        let gap = SubtitleSpread::gap(screen);
        let inside = |value: f64, size: f64, all: f64| if size + 2.0 * gap >= all { all / 2.0 } else { value.max(gap + size / 2.0).min(all - gap - size / 2.0) };
        point(inside(wanted.x, self.size.w, screen.w), inside(wanted.y, self.size.h, screen.h))
    }

    /// The middle, from how `SubtitlePlace` keeps it.
    pub fn middle(&self, x: f64, y: f64, screen: Size) -> Point {
        let gap = SubtitleSpread::gap(screen);
        self.middle_near(point(x * screen.w, gap + self.size.h / 2.0 + y * (screen.h - 2.0 * gap - self.size.h).max(0.0)), screen)
    }

    /// The reverse.
    pub fn share(&self, middle: Point, screen: Size) -> (f64, f64) {
        let gap = SubtitleSpread::gap(screen);
        let left = screen.h - 2.0 * gap - self.size.h;
        let y = if left > 1.0 { ((middle.y - gap - self.size.h / 2.0) / left).clamp(0.0, 1.0) } else { 0.5 };
        ((middle.x / screen.w.max(1.0)).clamp(0.0, 1.0), y)
    }

    /// Where they are while a finger pulls at one side of their box. The other side stays where it is.
    /// - `from`: the left and right side of the box when that began.
    /// - `by`: how far to the right the finger has gone.
    ///
    /// Where their middle is then, and how wide they may be.
    pub fn stretched(&self, from: (f64, f64), by: f64, is_right: bool, screen: Size) -> (f64, f64) {
        let gap = SubtitleSpread::gap(screen);
        let line = self.size.h / self.lines.len().max(1) as f64 / self.small.max(0.01);
        let least = (LEAST_WIDE * line).min((screen.w - 2.0 * gap).max(1.0));
        let left = if is_right { from.0 } else { gap.min(from.0).max((from.1 - least).min(from.0 + by)) };
        let right = if is_right { (screen.w - gap).max(from.1).min((from.0 + least).max(from.1 + by)) } else { from.1 };
        ((left + right) / 2.0, right - left)
    }

    /// The box around them. Pressed against a side it touches that side, and gets narrower with every bit that it is moved on.
    pub fn box_at(&self, middle: Point, screen: Size) -> Size {
        if !self.is_pressed && !self.is_wide { return self.size }
        let free = 2.0 * (middle.x.min(screen.w - middle.x) - SubtitleSpread::gap(screen));
        size(self.size.w.max(self.room.min(free)), self.size.h)
    }

    /// The same with a little room on all sides, but never off the screen.
    pub fn frame(&self, middle: Point, screen: Size) -> Rect {
        let size = self.box_at(middle, screen);
        rect(middle.x - size.w / 2.0, middle.y - size.h / 2.0, size.w, size.h).inset(-14.0, -6.0).intersection(screen.rect().inset(8.0, 8.0))
    }

    /// Where the middle of each word is, from the middle of all.
    pub fn offsets(&self, words: &[Size], space: f64) -> Vec<Point> {
        let mut all = vec![Point::ZERO; words.len()];
        let high = self.size.h / self.lines.len().max(1) as f64;
        let widths: Vec<f64> = words.iter().map(|word| word.w * self.small).collect();
        for (row, line) in self.lines.iter().enumerate() {
            let mut x = -width(line, &widths, space * self.small) / 2.0;
            for &word in line {
                all[word] = point(x + widths[word] / 2.0, (row as f64 + 0.5) * high - self.size.h / 2.0);
                x += widths[word] + space * self.small;
            }
        }
        all
    }
}

fn width(line: &[usize], widths: &[f64], space: f64) -> f64 { line.iter().map(|word| widths[*word]).sum::<f64>() + space * line.len().saturating_sub(1) as f64 }

fn broken(widths: &[f64], breaks: &[usize], space: f64, room: f64) -> Vec<Vec<usize>> {
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut wide = 0.0;
    for (word, own) in widths.iter().enumerate() {
        match lines.last_mut() {
            Some(line) if !breaks.contains(&word) && wide + space + own <= room => {
                line.push(word);
                wide += space + own;
            }
            _ => {
                lines.push(vec![word]);
                wide = *own;
            }
        }
    }
    lines
}

/// As few lines as there can be, and those as even as they get.
fn balanced(widths: &[f64], space: f64, room: f64) -> Vec<Vec<usize>> {
    let mut best = broken(widths, &[], space, room);
    let (mut least, mut most) = (0.0, room);
    for _ in 0..12 {
        let half = (least + most) / 2.0;
        let lines = broken(widths, &[], space, half);
        if lines.len() == best.len() && lines.iter().all(|line| width(line, widths, space) <= half) { (best, most) = (lines, half) } else { least = half }
    }
    best
}

/// Where a line stands on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SubtitleSpot {
    /// As `SubtitlePlace` keeps it.
    Share { x: f64, y: f64 },
    /// Under a finger.
    Middle(Point),
    /// While nobody has put them anywhere.
    Foot { x: f64, y: f64 },
}

/// What the line of `SubtitleSample` takes at one spot, and where its words are.
#[derive(Clone, Debug, PartialEq)]
pub struct SubtitleBlock {
    pub fit: SubtitleSpread,
    pub middle: Point,
    /// What is drawn around them. It has a little room on all sides, but never leaves the screen.
    pub frame: Rect,
    /// Where the middle of each word is, from the middle of all.
    pub offsets: Vec<Point>,
    /// The one that all of them share, for a style with a box.
    pub shared: Size,
}

impl SubtitleBlock {
    /// How long the words take to their new places, and how much they bounce. Only what is inside glides. All of it stays under the finger.
    pub const GLIDES: (f64, f64) = (0.34, 0.32);

    /// - `words`: how large each of them is, all of them known.
    /// - `breaks`, `space`: from `SubtitleWords`.
    /// - `letters`: from `SubtitleSample::letters`.
    /// - `wide`: how wide they may be, as a part of the screen's width.
    pub fn of(words: &[Size], text: &SubtitleWords, letters: f64, wide: Option<f64>, spot: SubtitleSpot, screen: Size) -> SubtitleBlock {
        let space = letters * text.space;
        let wanted = match spot {
            SubtitleSpot::Share { x, .. } => x * screen.w,
            SubtitleSpot::Middle(point) => point.x,
            SubtitleSpot::Foot { x, .. } => x,
        };
        let fit = SubtitleSpread::of(words, Breaking { breaks: &text.breaks, space, wide: wide.map(|wide| wide * screen.w) }, wanted, screen);
        let middle = match spot {
            SubtitleSpot::Share { x, y } => fit.middle(x, y, screen),
            SubtitleSpot::Middle(point) => fit.middle_near(point, screen),
            SubtitleSpot::Foot { x, y } => fit.middle_near(point(x, y - fit.size.h / 2.0), screen),
        };
        let (frame, offsets) = (fit.frame(middle, screen), fit.offsets(words, space));
        let shared = size(fit.size.w + letters * 0.6 * fit.small, fit.size.h + letters * 0.2 * fit.small);
        SubtitleBlock { fit, middle, frame, offsets, shared }
    }
}

/// The parts of a text that can go to another line. Chinese and Japanese can break after any letter.
#[derive(Clone, Debug, PartialEq)]
pub struct SubtitleWords {
    pub all: Vec<String>,
    /// The words that begin a line.
    pub breaks: Vec<usize>,
    /// How wide the space between them is, as a part of the letters' size.
    pub space: f64,
}

impl SubtitleWords {
    pub fn new(text: &str) -> SubtitleWords {
        let has_spaces = text.contains(' ');
        let mut words = SubtitleWords { all: Vec::new(), breaks: Vec::new(), space: if has_spaces { 0.27 } else { 0.0 } };
        for line in text.split('\n').filter(|line| !line.is_empty()) {
            if !words.all.is_empty() { words.breaks.push(words.all.len()) }
            if has_spaces {
                words.all.extend(line.split(' ').filter(|word| !word.is_empty()).map(str::to_owned));
                continue;
            }
            for (place, letter) in line.chars().enumerate() {
                // No line begins with a full stop.
                let stays = is_combining_mark(letter) || !letter.is_alphanumeric() && !letter.is_whitespace();
                match words.all.last_mut() {
                    Some(word) if place > 0 && stays => word.push(letter),
                    _ => words.all.push(letter.to_string()),
                }
            }
        }
        words
    }

    /// Of the line that is shown for choosing a style.
    pub fn sample() -> SubtitleWords { SubtitleWords::new(&SubtitleSample::usual()) }
}
