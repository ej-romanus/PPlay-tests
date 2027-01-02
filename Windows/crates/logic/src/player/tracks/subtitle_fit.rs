//! Finds out how much too soon or too late a subtitle file is.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use pplay_base::{Signal, TaskSlot, blocking, clock, net, sleep};

use super::line_net::LineNet;
use super::{Heard, Speech, SubtitlePlaces, SubtitleTiming};
use crate::core::Url;

/// Finds out how much too soon or too late a subtitle file is, from when lines begin in the film's own subtitles, or from
/// when people talk. The film's own may be in another language, because people pause at the same places in all of them.
pub struct SubtitleFit;

/// What is known of the film so far.
#[derive(Clone, Debug, Default)]
pub struct FitClues {
    /// When lines of its own subtitles begin, in any order.
    pub lines: Vec<f64>,
    /// What was heard of it.
    pub heard: Arc<Heard>,
    /// Where the film is.
    pub now: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitAnswer {
    pub timing: SubtitleTiming,
    /// From the sound it is a little less exact, and has to be found twice.
    pub is_heard: bool,
    /// How likely it is right.
    pub likely: f64,
}

impl FitAnswer {
    /// Closer than this isn't worth a change.
    pub fn tolerance(&self) -> f64 { if self.is_heard { 0.2 } else { 0.15 } }
}

/// How many seconds apart two lines may begin and still be the same one.
const CLOSE: f64 = 0.2;
/// Fewer lines in common can be chance.
const FEWEST: usize = 10;

impl SubtitleFit {
    /// Less than this is no answer from the sound.
    pub const LIKELY_ENOUGH: f64 = 0.95;
    /// One that nobody asked for has to be surer.
    pub const SURE: f64 = 0.99;
    /// The sound of so many seconds before now counts, and all that is known of what comes.
    pub const MEMORY: f64 = 600.0;
    /// The furthest a file is looked for, in seconds. Some are made for a version with other titles before the film.
    pub const FURTHEST: f64 = 90.0;

    /// When people talk around now, if there is enough of it.
    pub fn speech(clues: &FitClues) -> Option<Speech> {
        if clues.heard.voices.is_empty() { return None }
        Speech::new(&clues.heard, (clues.now - Self::MEMORY).max(0.0)..clues.now + Self::MEMORY, LineNet::shared())
    }

    /// Some versions of a film have parts that others don't, so what is near counts first. More of the film makes it more exact.
    pub fn answer(file: &[Range<f64>], clues: &FitClues, speech: Option<&Speech>) -> Option<FitAnswer> {
        let (film, starts) = (Self::in_order(clues.lines.clone()), Self::in_order(file.iter().map(|line| line.start).collect()));
        let close: Vec<f64> = film.iter().copied().filter(|line| (line - clues.now).abs() < 600.0).collect();
        if let Some(near) = Self::timing(&starts, &close) {
            let whole = Self::timing(&starts, &film).filter(|whole| whole.distance(near, clues.now) < 0.15);
            return Some(FitAnswer { timing: whole.unwrap_or(near), is_heard: false, likely: 1.0 })
        }
        let fit = speech?.fit(file, clues.now).filter(|fit| fit.likely >= Self::LIKELY_ENOUGH)?;
        Some(FitAnswer { timing: fit.timing, is_heard: true, likely: fit.likely })
    }

    /// Puts each line where somebody begins to speak, a little before now and as far ahead as the sound is known.
    pub fn places(file: &[Range<f64>], timing: SubtitleTiming, now: f64, speech: &Speech) -> SubtitlePlaces {
        SubtitlePlaces::new(file, timing, (now - 60.0).max(0.0)..now + Self::MEMORY, |moment| speech.beginning(moment))
    }

    /// The same as `delay`, for files that were made for another frame rate too.
    pub fn timing(file: &[f64], film: &[f64]) -> Option<SubtitleTiming> {
        let (rates, near) = (SubtitleTiming::RATES, SubtitleTiming::NEAR_RATES);
        // Those of a group are so close that all of them can fit for a while. Then the lines say which is the most exact.
        for group in [&[rates[0], near[0], near[1]][..], &[rates[1], rates[3]], &[rates[2], rates[4]]] {
            let found: Vec<(f64, f64, f64)> = group.iter().filter_map(|rate| {
                let file = if *rate == 1.0 { Cow::Borrowed(file) } else { Cow::Owned(file.iter().map(|line| line * rate).collect()) };
                place(&file, film).map(|(delay, spread)| (*rate, delay, spread))
            }).collect();
            let Some(first) = found.first() else { continue };
            let best = found.iter().fold(first, |best, each| if each.2 < best.2 { each } else { best });
            let right = if best.2 < first.2 - 0.01 { best } else { first };
            return Some(SubtitleTiming { delay: right.1, rate: right.0 })
        }
        None
    }

    /// How much later the file has to be shown, or `None` as long as that isn't sure.
    /// - `file`: when the file's lines begin, in order.
    /// - `film`: the same for what is known of the film's own, in order. A part of them is enough.
    pub fn delay(file: &[f64], film: &[f64]) -> Option<f64> { place(file, film).map(|(delay, _)| delay) }

    /// When the lines of an SRT, VTT, ASS or SSA file are shown, in order.
    pub fn lines(data: &[u8]) -> Vec<Range<f64>> {
        let text = plain(data);
        let mut lines = arrows(&text);
        if lines.is_empty() { lines = dialogue(&text) }
        lines.sort_by(|one, other| one.start.total_cmp(&other.start));
        lines
    }

    /// Lines that begin together, such as two people at once, count as one.
    pub fn in_order(mut starts: Vec<f64>) -> Vec<f64> {
        starts.sort_unstable_by(f64::total_cmp);
        starts.dedup_by(|next, last| *next - *last <= 0.05);
        starts
    }
}

/// How much later the file has to be shown, with how far from it half of the lines are.
fn place(file: &[f64], film: &[f64]) -> Option<(f64, f64)> {
    let (first, last) = (*film.first()?, *film.last()?);
    if film.len() < FEWEST { return None }
    let near: Vec<f64> = file.iter().copied().filter(|line| *line > first - SubtitleFit::FURTHEST && *line < last + SubtitleFit::FURTHEST).collect();
    if near.len() < FEWEST { return None }

    // Every pair of lines says one delay. The right one is said again and again.
    let (mut said, mut begin): (Vec<f64>, usize) = (Vec::new(), 0);
    for own in film {
        // Both are in order, so only what is near has to be looked at.
        while begin < near.len() && own - near[begin] >= SubtitleFit::FURTHEST { begin += 1 }
        said.extend(near[begin..].iter().map(|line| own - line).take_while(|delay| *delay > -SubtitleFit::FURTHEST));
    }
    said.sort_unstable_by(f64::total_cmp);
    let (mut crowds, mut from): (Vec<(usize, f64)>, usize) = (Vec::with_capacity(said.len()), 0);
    for place in 0..said.len() {
        while said[place] - said[from] > CLOSE { from += 1 }
        crowds.push((place - from + 1, (said[place] + said[from]) / 2.0));
    }
    crowds.sort_by_key(|crowd| std::cmp::Reverse(crowd.0));

    let (mut tried, mut best, mut place, mut second): (Vec<f64>, Vec<f64>, f64, usize) = (Vec::new(), Vec::new(), 0.0, 0);
    for (_, delay) in crowds {
        if tried.iter().any(|other| (other - delay).abs() < 0.1) { continue }
        tried.push(delay);
        if tried.len() > 40 { break }
        let found = matches(&near, film, delay);
        let is_elsewhere = (delay - place).abs() > 0.6;
        if found.len() > best.len() {
            if is_elsewhere { second = second.max(best.len()) }
            (best, place) = (found, delay);
        } else if is_elsewhere {
            second = second.max(found.len());
        }
    }
    if best.len() < FEWEST { return None }
    let middle = |list: &mut [f64]| { let half = list.len() / 2; *list.select_nth_unstable_by(half, f64::total_cmp).1 };
    let delay = middle(&mut best);
    let inside = near.iter().filter(|line| **line + delay >= first - CLOSE && **line + delay <= last + CLOSE).count();
    // Most of the lines have to fit, and nowhere else nearly as many.
    if (best.len() as f64) < 0.55 * film.len().min(inside) as f64 || (best.len() as f64) < 1.5 * second as f64 { return None }
    for each in &mut best { *each = (*each - delay).abs() }
    Some((delay, middle(&mut best)))
}

/// The exact delay for each line that has one of the film's own beside it. None counts twice.
fn matches(file: &[f64], film: &[f64], delay: f64) -> Vec<f64> {
    let (mut found, mut next) = (Vec::new(), 0);
    for line in file {
        let place = line + delay;
        while next < film.len() && film[next] < place - CLOSE { next += 1 }
        let Some(own) = film.get(next) else { break };
        if (own - place).abs() <= CLOSE {
            found.push(own - line);
            next += 1;
        }
    }
    found
}

/// A letter for each byte. Only the numbers matter, and those are the same in every alphabet.
fn plain(data: &[u8]) -> Cow<'_, [u8]> {
    let is_big = match data {
        [0xFF, 0xFE, ..] => false,
        [0xFE, 0xFF, ..] => true,
        _ => match wide(data) { Some(is_big) => is_big, None => return Cow::Borrowed(data) },
    };
    Cow::Owned(data.chunks_exact(2).map(|two| {
        let letter = if is_big { u16::from_be_bytes([two[0], two[1]]) } else { u16::from_le_bytes([two[0], two[1]]) };
        u8::try_from(letter).unwrap_or(0xFF)
    }).collect())
}

/// Some programs write UTF-16 without the mark at its beginning. Its digits and spaces are half zeros, as the player's reading of files knows too.
/// True if the big half comes first.
fn wide(data: &[u8]) -> Option<bool> {
    let start = &data[..data.len().min(4096)];
    if start.len() < 16 { return None }
    let mut zeros = [0, 0];
    for (place, byte) in start.iter().enumerate() { if *byte == 0 { zeros[place & 1] += 1 } }
    if zeros[0] > start.len() / 8 && zeros[0] > 4 * zeros[1] { return Some(true) }
    (zeros[1] > start.len() / 8 && zeros[1] > 4 * zeros[0]).then_some(false)
}

/// "00:01:02,500 --> 00:01:04,000", as SRT and VTT have them. The hours can be missing.
fn arrows(text: &[u8]) -> Vec<Range<f64>> {
    let (mut lines, mut taken) = (Vec::new(), 0);
    for arrow in memchr::memmem::find_iter(text, b"-->") {
        if arrow < taken { continue }
        let Some(begins) = time_before(&text[taken..arrow]) else { continue };
        let after = arrow + 3 + blanks(&text[arrow + 3..]);
        let Some((ends, length)) = time(&text[after..]) else { continue };
        taken = after + length;
        add(&mut lines, begins, ends);
    }
    lines
}

/// "Dialogue: 0,0:01:02.50,0:01:04.00,…", as ASS and SSA have them.
fn dialogue(text: &[u8]) -> Vec<Range<f64>> {
    let mut lines = Vec::new();
    for line in text.split(|letter| matches!(letter, b'\n' | b'\r')) {
        let times = || {
            let rest = line.strip_prefix(b"Dialogue:")?;
            let rest = &rest[memchr::memchr(b',', rest)? + 1..];
            let rest = &rest[blanks(rest)..];
            let (begins, length) = time(rest)?;
            let rest = &rest[length + blanks(&rest[length..])..];
            let rest = rest.strip_prefix(b",")?;
            Some((begins, time(&rest[blanks(rest)..])?.0))
        };
        if let Some((begins, ends)) = times() { add(&mut lines, begins, ends) }
    }
    lines
}

/// A damaged file can say anything, and no film is longer than 100 hours.
fn add(lines: &mut Vec<Range<f64>>, begins: f64, ends: f64) { if begins.max(ends) < 360_000.0 { lines.push(begins..begins.max(ends)) } }

fn blanks(text: &[u8]) -> usize { text.iter().take_while(|letter| matches!(letter, b' ' | b'\t')).count() }
fn digits(text: &[u8]) -> usize { text.iter().take_while(|letter| letter.is_ascii_digit()).count() }
fn digits_before(text: &[u8]) -> usize { text.iter().rev().take_while(|letter| letter.is_ascii_digit()).count() }

fn number(digits: &[u8]) -> f64 { digits.iter().fold(0.0, |sum, digit| sum * 10.0 + f64::from(digit - b'0')) }

/// Hours, minutes, seconds and what comes after the point.
fn seconds(hours: &[u8], minutes: &[u8], seconds: &[u8], rest: &[u8]) -> f64 {
    (number(hours) * 60.0 + number(minutes)) * 60.0 + number(seconds) + number(rest) / 10f64.powi(rest.len() as i32)
}

/// The time that a text begins with, and how many letters it takes.
fn time(text: &[u8]) -> Option<(f64, usize)> {
    // Without the hours: two numbers and what comes after the point.
    let short = |from: usize| -> Option<[Range<usize>; 3]> {
        let minutes = from..from + digits(&text[from..]).min(3);
        let second = minutes.end + 1;
        if !(1..=2).contains(&minutes.len()) || text.get(minutes.end) != Some(&b':') { return None }
        let whole = second..second + digits(&text[second..]).min(3);
        if !(1..=2).contains(&whole.len()) || !matches!(text.get(whole.end), Some(b'.' | b',' | b':')) { return None }
        let rest = whole.end + 1..whole.end + 1 + digits(&text[whole.end + 1..]).min(3);
        if rest.is_empty() { None } else { Some([minutes, whole, rest]) }
    };
    let first = digits(text);
    let (hours, [minutes, whole, rest]) = match (first > 0 && text.get(first) == Some(&b':')).then(|| short(first + 1)).flatten() {
        Some(found) => (0..first, found),
        None => (0..0, short(0)?),
    };
    Some((seconds(&text[hours], &text[minutes], &text[whole], &text[rest.clone()]), rest.end))
}

/// The time that a text ends with, apart from blanks.
fn time_before(text: &[u8]) -> Option<f64> {
    let mut end = text.len() - text.iter().rev().take_while(|letter| matches!(letter, b' ' | b'\t')).count();
    let mut take = |most: usize, marks: &[u8]| -> Option<&[u8]> {
        let count = digits_before(&text[..end]);
        if !(1..=most).contains(&count) || !marks.contains(text[..end - count].last()?) { return None }
        let found = &text[end - count..end];
        end -= count + 1;
        Some(found)
    };
    let rest = take(3, b".,:")?;
    let whole = take(2, b":")?;
    let many = digits_before(&text[..end]);
    if many == 0 { return None }
    let minutes = &text[end - many.min(2)..end];
    let hours = text[..end - many].strip_suffix(b":").filter(|_| many <= 2).map_or(&[][..], |before| &before[before.len() - digits_before(before)..]);
    Some(seconds(hours, minutes, whole, rest))
}

/// Moves a subtitle file to where it belongs in the film. Used on the window's thread.
#[derive(Default)]
pub struct SubtitleFitter {
    pub state: Signal<FitState>,
    /// How it moved the shown file, unless the viewer has changed that since.
    moved: Cell<Option<SubtitleTiming>>,
    shown: RefCell<Option<Url>>,
    work: TaskSlot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FitState {
    #[default] Off,
    Looking,
    /// It is where it belongs now.
    Fits,
    /// Too little was alike.
    Unsure,
    Unreadable,
}

/// How it goes about it.
#[derive(Clone, Copy, Debug)]
pub struct FitPlan {
    /// Someone waits for an answer, and hears after this many seconds that there is none.
    pub patience: Option<f64>,
    /// Goes on for as long as the file is shown. A film can turn out to be another version later on.
    pub stays: bool,
    /// How many seconds pass between two looks.
    pub pause: f64,
    /// The same once the file fits.
    pub rest: f64,
    /// How many seconds more of the film's sound have to say the same.
    pub proof: f64,
}

impl Default for FitPlan {
    fn default() -> Self { FitPlan { patience: None, stays: true, pause: 3.0, rest: 5.0, proof: 10.0 } }
}

/// What the fitter asks of the player and tells it.
pub trait FitsSubtitles {
    /// What is known of the film. Hearing and reading it takes the player a moment.
    fn learn(&self) -> impl Future<Output = FitClues>;
    /// The timing that the file has now.
    fn current(&self) -> SubtitleTiming;
    /// Where each line belongs once the file as a whole fits, and again when more was heard.
    fn placed(&self, _places: SubtitlePlaces) {}
    /// Each timing that is another, and the answer for someone who asked, with `None` if none was found.
    fn done(&self, answer: Option<FitAnswer>);
}

/// How much was there at the last look.
#[derive(Clone, Copy, Default)]
struct Known { lines: usize, heard: f64 }

impl SubtitleFitter {
    pub fn new() -> Rc<SubtitleFitter> { Rc::default() }

    pub fn moved(&self) -> Option<SubtitleTiming> { self.moved.get() }

    /// Whether other subtitles are shown than before.
    pub fn shows(&self, file: Option<&Url>) -> bool {
        if file == self.shown.borrow().as_ref() { return false }
        self.stop();
        *self.shown.borrow_mut() = file.cloned();
        true
    }

    pub fn stop(&self) {
        self.work.cancel();
        self.state.set(FitState::Off);
        self.moved.set(None);
    }

    /// The viewer moved them by hand, which counts more.
    pub fn leave_alone(&self) { self.stop() }

    pub fn look(self: &Rc<Self>, file: Url, plan: FitPlan, player: impl FitsSubtitles + 'static) {
        self.state.set(FitState::Looking);
        self.moved.set(None);
        let this = Rc::downgrade(self);
        self.work.start(async move {
            let lines = read(file).await;
            if lines.is_empty() {
                if let Some(this) = this.upgrade() { this.state.set(FitState::Unreadable) }
                return player.done(None)
            }
            let (mut known, mut first): (Known, Option<(FitAnswer, f64)>) = Default::default();
            let mut end = plan.patience.map(|patience| clock::now() + Duration::from_secs_f64(patience));
            loop {
                let clues = player.learn().await;
                let (before, file, now) = (known, lines.clone(), clues.now);
                let (answer, speech, seen) = blocking(move || weigh(&clues, &file, before)).await;
                let Some(this) = this.upgrade() else { return };
                known = seen;
                if let Some(answer) = answer {
                    let apart = |first: &(FitAnswer, f64)| first.0.timing.distance(answer.timing, now);
                    // Someone who asked sees what comes of it. Otherwise chance must not move anything.
                    let is_sure = !answer.is_heard || end.is_some() || answer.likely >= SubtitleFit::SURE
                        && first.as_ref().is_some_and(|first| seen.heard >= first.1 + plan.proof && apart(first) < 0.4);
                    if is_sure {
                        let (was_asked, is_off) = (end.is_some(), player.current().distance(answer.timing, now) > answer.tolerance());
                        (first, end) = (None, None);
                        this.state.set(FitState::Fits);
                        if is_off { this.moved.set(Some(answer.timing)) }
                        if is_off || was_asked { player.done(Some(answer)) }
                    } else if first.as_ref().is_none_or(|first| apart(first) >= 0.4) {
                        first = Some((answer, seen.heard));
                    }
                }
                if this.state.peek() == FitState::Fits {
                    if let Some(speech) = speech {
                        let (timing, file) = (player.current(), lines.clone());
                        let places = blocking(move || SubtitleFit::places(&file, timing, now, &speech)).await;
                        // The viewer may have moved them meanwhile.
                        if player.current() == timing { player.placed(places) }
                    }
                    if !plan.stays { return }
                }
                if end.is_some_and(|end| clock::now() >= end) {
                    end = None;
                    this.state.set(FitState::Unsure);
                    player.done(None);
                    if !plan.stays { return }
                }
                let pause = if this.state.peek() == FitState::Looking { plan.pause } else { plan.rest };
                drop(this);
                sleep(Duration::from_secs_f64(pause)).await;
            }
        });
    }
}

/// Looks again only when there is more to see.
fn weigh(clues: &FitClues, file: &[Range<f64>], before: Known) -> (Option<FitAnswer>, Option<Speech>, Known) {
    let heard = clues.heard.seconds();
    // After a change of player it starts anew.
    if clues.lines.len() == before.lines && (heard - before.heard).abs() < 5.0 { return (None, None, before) }
    let speech = SubtitleFit::speech(clues);
    (SubtitleFit::answer(file, clues, speech.as_ref()), speech, Known { lines: clues.lines.len(), heard })
}

async fn read(file: Url) -> Arc<[Range<f64>]> {
    if let Ok(path) = file.to_file_path() && file.scheme() == "file" {
        return blocking(move || std::fs::read(path).map(|data| SubtitleFit::lines(&data)).unwrap_or_default().into()).await
    }
    match net::fetch(net::Ask::get(file).cache(net::Cache::Ignore)).await {
        Ok(answer) => blocking(move || SubtitleFit::lines(&answer.body).into()).await,
        Err(_) => Arc::default(),
    }
}
