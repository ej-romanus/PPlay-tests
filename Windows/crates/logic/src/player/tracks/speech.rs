//! When people talk in a part of a film, and which places for lines go with that.

use std::ops::Range;

use super::SubtitleFit;
use super::line_net::{LineNet, Many};

/// Where the lines of a subtitle file belong in the film.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubtitleTiming {
    /// How much later they are shown, in seconds.
    pub delay: f64,
    /// How much longer than in the file everything takes. A file made for another frame rate drifts away from the film without it.
    pub rate: f64,
}

impl Default for SubtitleTiming {
    fn default() -> Self { SubtitleTiming { delay: 0.0, rate: 1.0 } }
}

impl SubtitleTiming {
    /// From one of the usual frame rates to another: cinema, its NTSC version, and PAL.
    pub const RATES: [f64; 5] = [1.0, 25.0 / 23.976, 23.976 / 25.0, 25.0 / 24.0, 24.0 / 25.0];
    /// These two are so close that only a longer part of the film can tell.
    pub const NEAR_RATES: [f64; 2] = [24.0 / 23.976, 23.976 / 24.0];

    pub fn place(self, moment: f64) -> f64 { moment * self.rate + self.delay }
    /// What the file says about a moment of the film.
    pub fn moment(self, place: f64) -> f64 { (place - self.delay) / self.rate }

    /// How far apart the two are at a moment of the film.
    pub fn distance(self, other: SubtitleTiming, moment: f64) -> f64 { (self.place(other.moment(moment)) - moment).abs() }
}

/// What a player has heard of a film, 50 times a second from its start, and NaN where nobody listened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// How loud voices were, in decibels.
    pub levels: Vec<f32>,
    /// How likely a neural network thinks it that somebody spoke, from 0 to 1.
    pub voices: Vec<f32>,
}

impl Heard {
    /// How many seconds there are of it.
    pub fn seconds(&self) -> f64 { self.levels.iter().zip(&self.voices).filter(|(level, voice)| !level.is_nan() && !voice.is_nan()).count() as f64 / 50.0 }
}

/// When people talk in a part of a film, and which places for lines go with that. Who talks, and in which language, makes no
/// difference.
pub struct Speech {
    /// The first moment of the part.
    first: isize,
    count: isize,
    /// How likely it is that someone speaks, and NaN where nobody listened.
    voice: Vec<f32>,
    /// How much speaks for a line that is there from one place to another: the difference of these two.
    shown: Vec<f32>,
    /// The same for beginning and for ending somewhere.
    begins: Vec<f32>,
    ends: Vec<f32>,
    doubt: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub timing: SubtitleTiming,
    /// How sure that is, from 0 to 1, with the chance that the file belongs to another film.
    pub likely: f64,
}

/// Moments a second.
const PACE: f64 = 25.0;
/// No line stays longer, in moments.
const LONGEST: isize = 20 * 25;
/// The furthest a file is looked for, in moments.
const REACH: isize = (SubtitleFit::FURTHEST * PACE) as isize;
/// So much lies before and after the part in each of the lists, so that no line falls out of them.
const MARGIN: isize = 2 * REACH + LONGEST + 10;

/// How likely each of the usual rates is before anything was heard.
const USUAL: [f64; 5] = [0.9, 0.03, 0.03, 0.02, 0.02];
/// How likely the film goes on elsewhere in the file after a line, because one of them has a part that the other lacks.
const JUMPS: f32 = 2e-5;
/// How likely the two drift apart by a moment.
const DRIFTS: f32 = 0.01;

impl Speech {
    /// `None` when there is too little to say anything.
    pub fn new(heard: &Heard, part: Range<f64>, net: Option<&LineNet>) -> Option<Speech> {
        let all = (heard.levels.len().min(heard.voices.len()) / 2) as isize;
        let first = all.min(((part.start * PACE) as isize).max(0));
        let count = all.min(((part.end * PACE) as isize).max(0)) - first;
        let net = net.filter(|_| count >= 100)?;
        let inside = 2 * first as usize..2 * (first + count) as usize;
        let (levels, voices) = (&heard.levels[inside.clone()], &heard.voices[inside]);
        let mut loud: Vec<f32> = levels.iter().copied().filter(|level| !level.is_nan()).collect();
        if loud.len() < 200 { return None }
        let half = loud.len() / 2;
        let middle = *loud.select_nth_unstable_by(half, f32::total_cmp).1;
        let rhythm = rhythm(levels);
        let (mut told, mut voice, mut known) = (vec![0.0f32; count as usize * LineNet::TOLD], vec![f32::NAN; count as usize], 0);
        for (place, told) in told.chunks_exact_mut(LineNet::TOLD).enumerate() {
            let both = |list: &[f32]| (list[2 * place] + list[2 * place + 1]) / 2.0;
            let (level, likely, pace) = (both(levels), both(voices), both(&rhythm));
            if level.is_nan() || likely.is_nan() || pace.is_nan() { continue }
            let some = likely.clamp(0.003, 0.997);
            told[0] = likely;
            told[1] = (some / (1.0 - some)).ln() / 4.0;
            told[2] = pace / 3.0;
            told[3] = ((level - middle) / 15.0).clamp(-3.0, 3.0);
            voice[place] = likely;
            known += 1;
        }
        if known < 100 { return None }
        let worth = net.worth(told);
        let whole = (count + 2 * MARGIN) as usize;
        let (mut shown, mut begins, mut ends, mut sum) = (Vec::with_capacity(whole + 1), vec![0.0f32; whole], vec![0.0f32; whole], 0.0f32);
        shown.push(0.0);
        // A line begins at a moment, give or take a tenth of a second.
        let near: [f32; 13] = std::array::from_fn(|place| (-0.125 * (place as f64 - 6.0).powi(2)).exp() as f32);
        for place in 0..whole {
            let at = place as isize - MARGIN;
            if at >= 0 && at < count && !voice[at as usize].is_nan() {
                let three = &worth[3 * at as usize..3 * at as usize + 3];
                sum += three[0];
                for (edge, worth) in [(&mut begins, three[1]), (&mut ends, three[2])] {
                    for (value, near) in edge[place - 6..place + 7].iter_mut().zip(&near) { *value += worth * near }
                }
            }
            shown.push(sum);
        }
        Some(Speech { first, count, voice, shown, begins, ends, doubt: net.doubt(f64::from(known) / PACE) })
    }

    /// Follows the lines of a file through the part, for every place that they could have.
    /// - `lines`: when they are shown, as their file says, in order.
    /// - `now`: the moment of the film that counts.
    pub fn fit(&self, lines: &[Range<f64>], now: f64) -> Option<Fit> {
        struct Found { rate: f64, height: f64, likely: Vec<f32> }
        let places = (2 * REACH + 1) as usize;
        let mut found: Vec<Found> = Vec::with_capacity(SubtitleTiming::RATES.len());
        let (mut worth, mut before) = (vec![0.0f32; places], Vec::with_capacity(places));
        for (rate, usual) in SubtitleTiming::RATES.into_iter().zip(USUAL) {
            let (mut likely, mut height, mut last, mut seen) = (vec![1.0f32; places], (usual / places as f64).ln(), isize::MIN, (-1, -1));
            for line in lines {
                let from = (line.start * rate * PACE).round() as isize - self.first;
                let to = (from + LONGEST).min((line.end * rate * PACE).round() as isize - self.first);
                if !(to > from && to + REACH > 0 && from - REACH < self.count && (from, to) != seen) { continue }
                seen = (from, to);
                // Where two lines are there together, that counts once.
                let fresh = to.min(from.max(last));
                last = last.max(to);
                let part = |list| part(list, places);
                let (until, since) = (part((&self.shown, to)), part((&self.shown, fresh)));
                let (begins, ends) = (part((&self.begins, from)), part((&self.ends, to)));
                for place in 0..places { worth[place] = until[place] - since[place] + begins[place] + ends[place] }
                let sum = Many::sum(&likely);
                Many::spread(&mut likely, &mut before, 1.0 - JUMPS - 2.0 * DRIFTS, JUMPS * sum / places as f32, DRIFTS);
                let most = Many::most(&worth);
                Many::raise(&mut likely, &worth, most);
                let top = Many::most(&likely);
                // Also when it is no number.
                if top.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) { return None }
                Many::scale(&mut likely, 1.0 / top);
                height += f64::from(most) + f64::from(top).ln();
            }
            found.push(Found { rate, height, likely });
        }
        let chance = self.doubt - (places as f64).ln() + 0.3f64.ln();
        let highest = found.iter().fold(chance, |highest, each| highest.max(each.height));
        let all = found.iter().fold((chance - highest).exp(), |sum, each| sum + (each.height - highest).exp() * f64::from(Many::sum(&each.likely)));
        // The first of those that are alike.
        let best = found.iter().reduce(|best, each| if each.height > best.height { each } else { best })?;
        let most = Many::most(&best.likely);
        let top = best.likely.iter().position(|likely| *likely == most)?;
        // Between two moments, where most of it lies.
        let (mut weight, mut sum) = (0.0, 0.0);
        for place in top.saturating_sub(5)..=(places - 1).min(top + 5) {
            weight += f64::from(best.likely[place]);
            sum += f64::from(best.likely[place]) * place as f64;
        }
        let timing = SubtitleTiming { delay: (sum / weight - REACH as f64) / PACE, rate: best.rate };
        // Some rates are so close that both can be right for a while. What counts is where the film is now.
        let moment = timing.moment(now);
        let same = found.iter().fold(0.0, |sum, each| {
            let middle = (now - moment * each.rate) * PACE + REACH as f64;
            let (from, to) = (((middle - 10.0).round() as isize).max(0), (places as isize - 1).min((middle + 10.0).round() as isize));
            if from > to { return sum }
            sum + (each.height - highest).exp() * f64::from(each.likely[from as usize..=to as usize].iter().sum::<f32>())
        });
        Some(Fit { timing, likely: (same / all).min(1.0) })
    }

    /// Where somebody begins to speak, closest to a moment of the film. `None` when nobody does within a second of it.
    pub fn beginning(&self, near: f64) -> Option<f64> {
        let (middle, reach) = ((near * PACE).round() as isize - self.first, PACE as isize);
        let mut best: Option<(f32, isize)> = None;
        for place in (middle - reach).max(6)..(self.count - 13).min(middle + reach + 1) {
            // Someone speaks for the next half of a second, and nobody did in the quarter before.
            let at = place as usize;
            let clear = self.voice[at..at + 13].iter().sum::<f32>() / 13.0 - self.voice[at - 6..at].iter().sum::<f32>() / 6.0;
            let worth = clear - 0.6 * (place - middle).abs() as f32 / reach as f32;
            if clear > 0.6 && best.is_none_or(|(most, _)| worth > most) { best = Some((worth, place)) }
        }
        best.map(|(_, place)| (self.first + place) as f64 / PACE)
    }
}

/// What a list has for a line at that moment, for every place that the file could have.
fn part((list, moment): (&[f32], isize), places: usize) -> &[f32] {
    let start = (MARGIN - REACH + moment) as usize;
    &list[start..start + places]
}

/// How much the loudness changes at the pace of syllables, in decibels, over about a second. NaN where nobody listened.
fn rhythm(levels: &[f32]) -> Vec<f32> {
    let (mut each, mut from) = (vec![f32::NAN; levels.len()], 0);
    while from < levels.len() {
        if levels[from].is_nan() { from += 1; continue }
        // A moment can be missing where two parts of the film join.
        let (mut end, mut gap) = (from, 0);
        while end + gap < levels.len() && gap <= 5 {
            if levels[end + gap].is_nan() { gap += 1 } else { end += gap + 1; gap = 0 }
        }
        if end - from >= 150 {
            let mut line: Vec<f64> = levels[from..end].iter().copied().map(f64::from).collect();
            for place in 1..line.len() { if line[place].is_nan() { line[place] = line[place - 1] } }
            let (quick, slow) = (smooth(&line, 3), smooth(&line, 25));
            let changes: Vec<f64> = quick.iter().zip(&slow).map(|(quick, slow)| (quick - slow) * (quick - slow)).collect();
            // A bang isn't more of a word than a word.
            for (to, change) in each[from..end].iter_mut().zip(smooth(&changes, 51)) { *to = change.max(0.0).sqrt().min(6.0) as f32 }
        }
        from = end;
    }
    each
}

/// The average over an odd number of moments around each one.
fn smooth(line: &[f64], width: usize) -> Vec<f64> {
    let (mut sums, mut sum) = (Vec::with_capacity(line.len() + 1), 0.0);
    sums.push(0.0);
    sums.extend(line.iter().map(|value| { sum += value; sum }));
    (0..line.len()).map(|place| {
        let (from, to) = (place.saturating_sub(width / 2), line.len().min(place + width / 2 + 1));
        (sums[to] - sums[from]) / (to - from) as f64
    }).collect()
}

/// Where a file's lines were put one by one: pairs of a moment of the film and the moment of the file that is shown then, both
/// in order. Between two of them everything goes evenly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubtitlePlaces { pairs: Vec<PlacePair> }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacePair { pub film: f64, pub file: f64 }

impl SubtitlePlaces {
    /// - `lines`: when they are shown, as their file says, in order.
    /// - `timing`: where they belong as a whole.
    /// - `part`: the part of the film where it is known who speaks when.
    pub fn new(lines: &[Range<f64>], timing: SubtitleTiming, part: Range<f64>, beginning: impl Fn(f64) -> Option<f64>) -> SubtitlePlaces {
        let (mut each, mut together): (Vec<Range<f64>>, usize) = (Vec::new(), 0);
        for line in lines.iter().filter(|line| part.contains(&timing.place(line.start))) {
            match each.last_mut() {
                // Two people at once, or a sign beside them.
                Some(last) if line.start < last.end - 0.05 => {
                    together += 1;
                    last.end = last.end.max(line.end);
                }
                _ => each.push(line.clone()),
            }
        }
        let mut places = SubtitlePlaces::default();
        // Where many lie over each other, most are signs, which belong to the picture.
        if together as f64 > 0.25 * (each.len() + together) as f64 { return places }
        for (place, line) in each.iter().enumerate() {
            let (usual, end, after) = (timing.place(line.start), timing.place(line.end), each.get(place + 1));
            let next = after.map_or(f64::INFINITY, |after| timing.place(after.start));
            let mut film = beginning(usual).unwrap_or(usual);
            if let Some(last) = places.pairs.last() { film = film.max(last.film + ((line.start - last.file) * timing.rate * 0.5).clamp(0.01, 0.3)) }
            // It mustn't take the place of the next one, which can come sooner too.
            film = film.min(usual.max(next - 0.5));
            if places.pairs.last().is_some_and(|last| film <= last.film) { continue }
            let step = film - usual;
            // Nothing moves before or after a line on its own.
            let rest = (2.0 * step.abs()).max(0.5);
            if step != 0.0 && places.pairs.last().is_none_or(|last| film - last.film > 2.0 * rest) {
                let from = usual.min(film) - rest;
                if places.pairs.last().is_none_or(|last| from > last.film && timing.moment(from) > last.file) { places.add(from, timing.moment(from)) }
            }
            places.add(film, line.start);
            let stays = (end + step).min(next - 0.6);
            if stays > film + 0.3 && line.end < after.map_or(f64::INFINITY, |after| after.start - 0.02) { places.add(stays, line.end) }
            if next - end.max(stays) > 2.0 * rest {
                let from = end.max(stays) + rest;
                places.add(from, timing.moment(from));
            }
        }
        places
    }

    /// As the player's drawing takes them, in order. None when the file as a whole counts.
    pub fn pairs(&self) -> &[PlacePair] { &self.pairs }

    fn add(&mut self, film: f64, file: f64) {
        if self.pairs.last().is_some_and(|last| film <= last.film || file <= last.file) { return }
        self.pairs.push(PlacePair { film, file });
    }
}
