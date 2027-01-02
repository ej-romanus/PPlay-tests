//! Other speeds with voices as high as they are. The sound goes on as it came for as long as it can, and now and then it steps to a place that sounds the same
//! right there, a turn or a few of the voice's vibration further on or back, and fades over (WSOLA). All speakers step together, so that nothing moves in the
//! room. A beat, a door or a consonant is neither played twice nor left out if there is another place to step. Like Apple's `timeDomain`, which the Mac app
//! uses.
//!
//! At normal speed every sample comes out as it went in, without any delay, and going there and back is a matter of steps as well: nothing clicks.

pub const SLOWEST: f64 = 0.25;
pub const FASTEST: f64 = 4.0;
/// How sure a beat has to be: so much more in the high parts than just before.
const ONSET: f32 = 5.0;

pub struct Stretch {
    wide: usize, rate: f64,
    speed: f64,
    /// As it came, one place after the other, from a little before what is played now.
    line: Vec<f32>,
    /// All places together: what the looking for a likeness goes by. Four samples each are one in `thin`.
    mono: Vec<f32>, thin: Vec<f32>,
    /// Where something begins, in frames of the line, and what that is found with.
    onsets: Vec<usize>, calm: f32, looked: usize,
    /// Where it plays, and where it should, in frames of the line. They are never further apart than `reach`, or a little more for a beat.
    at: usize, aim: f64,
    hop: usize, fade: usize, reach: usize,
    /// For fading in and out.
    weights: [Vec<f32>; 2],
    /// Steps so far, for tests and the log.
    pub steps: u64,
}
impl Stretch {
    pub fn new(wide: usize, rate: u32) -> Stretch {
        let per = rate.max(8000) as f64;
        let fade = ((per * 0.010) as usize).next_multiple_of(8);
        let weights = std::array::from_fn(|k| (0..fade).map(|i| {
            let a = 0.5 - 0.5 * (std::f64::consts::PI * (i as f64 + 0.5) / fade as f64).cos();
            (if k == 0 { a } else { 1.0 - a }) as f32
        }).collect());
        Stretch { wide, rate: per, speed: 1.0, line: vec![], mono: vec![], thin: vec![], onsets: vec![], calm: 0.0, looked: 0, at: 0, aim: 0.0,
                  hop: ((per * 0.020) as usize).next_multiple_of(8), fade, reach: (per * 0.015) as usize, weights, steps: 0 }
    }
    /// At once, and without a click.
    pub fn set(&mut self, speed: f64) { self.speed = if speed.is_finite() { speed.clamp(SLOWEST, FASTEST) } else { 1.0 } }
    pub fn speed(&self) -> f64 { self.speed }
    /// Film that went in and hasn't come out yet, in frames. It goes by where the sound should be, so that a clock made of it runs evenly.
    pub fn pending(&self) -> f64 { self.line.len() as f64 / self.wide.max(1) as f64 - self.aim }
    pub fn is_idle(&self) -> bool { self.speed == 1.0 && self.aim == self.at as f64 }
    /// The last that came out, a few hundredths of a second of it. Empty after a jump.
    pub fn past(&self) -> &[f32] { &self.line[..self.at * self.wide] }
    /// After a jump.
    pub fn reset(&mut self) {
        self.line.clear(); self.mono.clear(); self.thin.clear(); self.onsets.clear();
        (self.calm, self.looked, self.at, self.aim) = (0.0, 0, 0, 0.0);
    }
    /// Adds what comes out to `out`.
    pub fn run(&mut self, x: &[f32], out: &mut Vec<f32>) {
        if self.wide == 0 { return }
        self.line.extend_from_slice(x);
        self.go(out, false);
        self.forget();
    }
    /// The rest, when nothing more comes.
    pub fn finish(&mut self, out: &mut Vec<f32>) { self.go(out, true); self.reset() }

    fn frames(&self) -> usize { self.line.len() / self.wide }
    fn go(&mut self, out: &mut Vec<f32>, is_last: bool) {
        loop {
            let end = self.frames();
            if self.is_idle() {
                out.extend_from_slice(&self.line[self.at * self.wide..]);
                (self.at, self.aim) = (end, end as f64);
                return;
            }
            if self.at + self.hop > end {
                if is_last { out.extend_from_slice(&self.line[self.at.min(end) * self.wide..]); self.at = end; self.aim = end as f64 }
                return;
            }
            // Where it should be after this piece, if it simply goes on.
            let behind = self.aim - self.at as f64;
            let next = behind + (self.speed - 1.0) * self.hop as f64;
            if self.speed == 1.0 {
                // Back at normal speed it stays where it is, and the clock comes to it, by a hundredth.
                let most = (self.hop as f64 * 0.01).max(1.0);
                self.copy(self.hop, out);
                self.aim += self.hop as f64 - behind.clamp(-most, most);
                if (self.aim - self.at as f64).abs() < 1e-6 { self.aim = self.at as f64 }
                continue;
            }
            let middle = self.aim;
            if next.abs() <= self.reach as f64 { self.copy(self.hop, out); self.aim += self.speed * self.hop as f64; continue }
            // It has to step. What it needs for that may not be there yet.
            let need = (middle.max(self.at as f64) as usize) + self.reach + self.hop + self.fade + 8;
            if need > end {
                if !is_last { return }
                let to = (middle as usize).min(end);
                if to + self.hop > end {
                    self.at = to;
                    self.aim = to as f64;
                    out.extend_from_slice(&self.line[to * self.wide..]);
                    self.at = end;
                    self.aim = end as f64;
                    return;
                }
            }
            self.look(end);
            // A beat that is just being played isn't faded into something else, and one that every step would play twice or leave out is let go by, if that can
            // wait.
            let can_wait = next.abs() <= 3.3 * self.reach as f64;
            let waits = |one: &mut Stretch, out: &mut Vec<f32>| { one.copy(one.hop, out); one.aim += one.speed * one.hop as f64 };
            if can_wait && self.begins_in(self.at, self.at + self.fade) { waits(self, out); continue }
            let (to, alike, costs) = self.best(middle, end);
            if can_wait && costs > 0.5 { waits(self, out); continue }
            self.step(to, alike, out);
            self.aim += self.speed * self.hop as f64;
            self.steps += 1;
        }
    }
    fn copy(&mut self, count: usize, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.line[self.at * self.wide..][..count * self.wide]);
        self.at += count;
    }
    /// Fades from where it is to `to`, and plays the rest of the piece from there.
    fn step(&mut self, to: usize, alike: f32, out: &mut Vec<f32>) {
        let wide = self.wide;
        let (from, new) = (&self.line[self.at * wide..][..self.fade * wide], &self.line[to * wide..][..self.fade * wide]);
        let [rise, fall] = &self.weights;
        // Two things that aren't alike are softer together than each of them. That would be a flutter in rain or a crowd.
        let alike = alike.clamp(0.0, 1.0);
        for (((old, new), a), b) in from.chunks_exact(wide).zip(new.chunks_exact(wide)).zip(rise).zip(fall) {
            let even = 1.0 / (a * a + b * b + 2.0 * a * b * alike).sqrt();
            out.extend(old.iter().zip(new).map(|(old, new)| (old * b + new * a) * even));
        }
        out.extend_from_slice(&self.line[(to + self.fade) * wide..][..(self.hop - self.fade) * wide]);
        self.at = to + self.hop;
    }
    fn piece(&self) -> usize { self.rate as usize / 375 }
    fn begins_in(&self, from: usize, to: usize) -> bool { self.onsets.iter().any(|&at| at + self.piece() >= from && at < to) }

    /// Goes through what is new: all places together, and where something begins.
    fn look(&mut self, end: usize) {
        let from = self.mono.len();
        self.mono.extend(self.line[from * self.wide..end * self.wide].chunks_exact(self.wide).map(|frame| frame.iter().sum::<f32>()));
        let from = self.thin.len() * 4;
        self.thin.extend(self.mono[from..].chunks_exact(4).map(|four| four.iter().sum::<f32>()));
        // In pieces of about three thousandths of a second. The difference from one sample to the next is mostly what is high.
        let piece = self.piece();
        while self.looked + piece < end {
            let loud = self.mono[self.looked..][..piece + 1].windows(2).map(|two| (two[1] - two[0]) * (two[1] - two[0])).sum::<f32>() / piece as f32;
            if loud > ONSET * self.calm && loud > 1e-6 && self.looked > 0 { self.onsets.push(self.looked) }
            // It follows up at once, or one beat would be many.
            self.calm = if loud > self.calm { loud } else { self.calm + (loud - self.calm) * 0.15 };
            self.looked += piece;
        }
    }
    /// The place near `middle` where the sound goes on most like it would from here, how much so, and what it costs.
    fn best(&self, middle: f64, end: usize) -> (usize, f32, f32) {
        let count = self.fade * 3 / 2;
        let least = (middle - self.reach as f64).max(0.0) as usize;
        let most = ((middle + self.reach as f64).max(0.0) as usize).min(end.saturating_sub(self.hop + self.fade));
        if least >= most || self.at + count > end { return (most, 0.0, 0.0) }
        // First with one in four, then around the best ones with all.
        let (few, start) = (count / 4, self.at / 4);
        let here = &self.thin[start.min(self.thin.len() - few)..][..few];
        let mine = dot(here, here);
        let most_thin = (most / 4).min(self.thin.len() - few);
        let (first, mut rough) = (least / 4, [(f32::MIN, 0usize); 3]);
        let mut theirs = self.thin.get(first..first + few).map_or(0.0, |part| dot(part, part));
        for place in first..=most_thin {
            let there = &self.thin[place..][..few];
            let score = likeness(dot(here, there), mine, theirs) - self.costs(place * 4);
            if score > rough[2].0 {
                // Two beside each other are one.
                if let Some(near) = rough.iter_mut().find(|(s, p)| *s > f32::MIN && p.abs_diff(place) < 6) { if score > near.0 { *near = (score, place) } }
                else { rough[2] = (score, place) }
                rough.sort_by(|a, b| b.0.total_cmp(&a.0));
            }
            if let Some(next) = self.thin.get(place + few) { theirs = (theirs + next * next - there[0] * there[0]).max(0.0) }
        }
        let here = &self.mono[self.at..][..count];
        let mine = dot(here, here);
        let (mut best, mut alike, mut found) = (f32::MIN, 0.0, least);
        for &(score, place) in &rough {
            if score == f32::MIN { continue }
            for place in (place * 4).saturating_sub(5).max(least)..=(place * 4 + 5).min(most).min(end - count) {
                let there = &self.mono[place..][..count];
                let like = likeness(dot(here, there), mine, dot(there, there));
                let score = like - self.costs(place);
                if score > best { (best, alike, found) = (score, like, place) }
            }
        }
        (found, alike, self.costs(found))
    }
    /// What speaks against a place: a beat that would be faded into, played again or left out. Far ones a tiny bit, so that silence is as even as it was.
    fn costs(&self, place: usize) -> f32 {
        let off = (place as f64 - self.aim).abs() / self.reach as f64;
        let mut costs = 0.02 * off as f32;
        // It begins somewhere in a piece of `look`.
        let piece = self.piece();
        for &at in &self.onsets {
            if at + piece >= place && at < place + self.fade { costs += 0.7 }
            else if place < self.at && at + piece >= place && at < self.at || place > self.at && at + piece >= self.at && at < place { costs += 0.6 }
        }
        costs
    }
    /// Lets go of what nobody can step back to any more.
    fn forget(&mut self) {
        let before = (self.at.min(self.aim.max(0.0) as usize)).saturating_sub(self.reach + self.hop + self.fade) / 4 * 4;
        // Now and then, in large pieces, which costs less.
        if before < self.rate as usize / 8 { return }
        self.line.drain(..before * self.wide);
        // At normal speed nobody looked.
        self.mono.drain(..before.min(self.mono.len()));
        self.thin.drain(..(before / 4).min(self.thin.len()));
        self.onsets.retain(|at| *at >= before);
        for at in &mut self.onsets { *at -= before }
        self.looked = self.looked.saturating_sub(before);
        self.at -= before;
        self.aim -= before as f64;
    }
}
fn likeness(both: f32, a: f32, b: f32) -> f32 { let power = (a * b).sqrt(); if power < 1e-7 { 1.0 } else { both / power } }

#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0f32; 16];
    let (x, y) = (a.chunks_exact(16), b.chunks_exact(16));
    let rest: f32 = x.remainder().iter().zip(y.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in x.zip(y) { for i in 0..16 { sums[i] += a[i] * b[i] } }
    sums.iter().sum::<f32>() + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const RATE: f64 = 48000.0;
    fn run(x: &[f32], wide: usize, speed: f64) -> Vec<f32> {
        let (mut stretch, mut out) = (Stretch::new(wide, RATE as u32), vec![]);
        stretch.set(speed);
        for part in x.chunks(1024 * wide) { stretch.run(part, &mut out) }
        stretch.finish(&mut out);
        out
    }
    /// A voice that says "ah": turns of the throat through three hollows, and a little up and down as people do.
    fn voice(seconds: f64, pitch: f64) -> Vec<f32> {
        let mut turn = 0.0;
        (0..(seconds * RATE) as usize).map(|i| {
            let t = i as f64 / RATE;
            turn += pitch * (1.0 + 0.04 * (2.0 * PI * 3.0 * t).sin()) / RATE;
            (1..40).map(|k| {
                let f = k as f64 * pitch;
                let hollow: f64 = [(700.0, 1.0), (1200.0, 0.6), (2600.0, 0.3)].iter().map(|(at, loud)| loud / (1.0 + ((f - at) / 120.0).powi(2))).sum();
                hollow * (2.0 * PI * turn * k as f64).sin()
            }).sum::<f64>() as f32 * 0.2
        }).collect()
    }
    fn noise(frames: usize) -> Vec<f32> {
        let mut seed = 7u32;
        (0..frames).map(|_| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 8) as f32 / (1 << 24) as f32 * 0.4 - 0.2 }).collect()
    }
    /// How strong a tone is in there.
    fn strong(x: &[f32], f: f64) -> f64 {
        let (mut a, mut b) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * PI * i as f64 / x.len() as f64).cos();
            let (s, c) = (2.0 * PI * f * i as f64 / RATE).sin_cos();
            a += *v as f64 * w * s; b += *v as f64 * w * c;
        }
        (a * a + b * b).sqrt() * 4.0 / x.len() as f64
    }
    fn power(x: &[f32]) -> f64 { x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64 }
    const SPEEDS: [f64; 10] = [0.25, 0.5, 0.75, 0.9, 1.1, 1.25, 1.5, 2.0, 3.0, 4.0];

    #[test]
    fn normal_speed_changes_nothing_and_waits_for_nothing() {
        let x = noise(9999 * 2);
        let (mut stretch, mut out) = (Stretch::new(2, 48000), vec![]);
        for part in x.chunks(1000) { stretch.run(part, &mut out); assert_eq!(stretch.pending(), 0.0) }
        assert_eq!(out, x);
    }
    #[test]
    fn it_lasts_as_long_as_it_should() {
        let x = voice(6.0, 120.0);
        for speed in SPEEDS {
            let out = run(&x, 1, speed);
            let off = out.len() as f64 / RATE - 6.0 / speed;
            assert!(off.abs() < 0.03 / speed + 0.03, "{speed}: {off}");
        }
    }
    #[test]
    fn tones_stay_as_high_as_they_are_and_clean() {
        let mut worst = f64::MIN;
        for speed in SPEEDS {
            for f in [110.0, 440.0, 997.0, 3000.0] {
                let x: Vec<f32> = (0..96000).map(|i| (0.5 * (2.0 * PI * f * i as f64 / RATE).sin()) as f32).collect();
                let out = run(&x, 1, speed);
                // A step is a whole number of samples, which over seconds is a three thousandth of the height. Over a fifth of a second it is nothing.
                let middle = &out[out.len() / 4..][..9600];
                let main = strong(middle, f);
                assert!((main / 0.5 - 1.0).abs() < 0.06, "{speed} {f}: {main}");
                let beside = 10.0 * ((power(middle) - main * main / 2.0).max(1e-9) / power(middle)).log10();
                worst = worst.max(beside);
                assert!(beside < -20.0, "{speed} {f}: {beside}");
            }
        }
        println!("the worst of all tones has {worst:.1} dB beside it");
    }
    #[test]
    fn a_voice_keeps_its_height_its_hollows_and_its_loudness() {
        for pitch in [90.0, 130.0, 220.0] {
            let x = voice(4.0, pitch);
            let bands = |x: &[f32]| -> Vec<f64> {
                // In thirds of an octave, over short pieces, because a voice moves.
                (0..14)
                    .map(|k| {
                        let f = 200.0 * 2f64.powf(k as f64 / 3.0);
                        let of = [0.94, 0.97, 1.0, 1.03, 1.06];
                        let pieces: Vec<&[f32]> = x[12000..x.len() - 12000].chunks_exact(960).take(400).collect();
                        10.0 * (pieces.iter().map(|piece| of.iter().map(|o| strong(piece, f * o).powi(2)).sum::<f64>()).sum::<f64>() / pieces.len() as f64
                            + 1e-7)
                            .log10()
                    })
                    .collect()
            };
            let before = bands(&x);
            for speed in [0.5, 0.8, 1.25, 1.5, 2.0, 3.0] {
                let out = run(&x, 1, speed);
                let off = before.iter().zip(bands(&out)).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                assert!(off < 1.5, "{pitch} {speed}: {off}");
                let louder = 10.0 * (power(&out) / power(&x)).log10();
                assert!(louder.abs() < 0.4, "{pitch} {speed}: {louder}");
            }
        }
    }
    #[test]
    fn every_beat_is_heard_once() {
        // Beats of a drum over soft noise, a third of a second apart.
        let mut x = noise((6.0 * RATE) as usize);
        for v in &mut x {
            *v *= 0.05
        }
        for beat in 1..17 {
            for i in 0..3000 {
                x[beat * 16000 + i] += (0.8 * (-(i as f64) / 500.0).exp() * (2.0 * PI * 190.0 * i as f64 / RATE + 1.0).cos()) as f32
            }
        }
        for speed in [0.5, 0.7, 0.9, 1.1, 1.3, 1.5, 2.0] {
            let out = run(&x, 1, speed);
            let (mut beats, mut last) = (vec![], 0usize);
            for i in 0..out.len() / 48 - 1 {
                let high = out[i * 48..][..49].windows(2).map(|two| (two[1] - two[0]).abs()).fold(0.0, f32::max);
                if high > 0.25 { if i > last + 8 || beats.is_empty() { beats.push(i * 48) } last = i }
            }
            assert_eq!(beats.len(), 16, "{speed}: {beats:?}");
            for (k, at) in beats.iter().enumerate() {
                let off = *at as f64 / RATE * speed - (k + 1) as f64 / 3.0;
                assert!(off.abs() < 0.05, "{speed}: beat {k} is {off} off");
            }
        }
    }
    #[test]
    fn rain_stays_as_loud_and_doesnt_flutter() {
        let x = noise(4 * 48000);
        for speed in SPEEDS {
            let out = run(&x, 1, speed);
            let most = out[4800..out.len() - 4800].chunks_exact(480).map(|piece| (10.0 * (power(piece) / power(&x)).log10()).abs()).fold(0.0, f64::max);
            assert!(most < 1.6, "{speed}: {most}");
        }
    }
    #[test]
    fn nothing_clicks_when_the_speed_changes() {
        let x: Vec<f32> = (0..48000 * 8).map(|i| (0.5 * (2.0 * PI * 200.0 * i as f64 / RATE).sin()) as f32).collect();
        let (mut stretch, mut out) = (Stretch::new(1, 48000), vec![]);
        for (i, part) in x.chunks(700).enumerate() {
            if i % 20 == 0 { stretch.set([1.0, 1.5, 1.0, 0.5, 2.0, 1.0, 0.25, 4.0, 1.05][i / 20 % 9]) }
            stretch.run(part, &mut out);
        }
        let step = 0.5 * 2.0 * PI * 200.0 / RATE;
        let most = out.windows(2).map(|two| (two[1] - two[0]).abs() as f64).fold(0.0, f64::max);
        assert!(most < step * 1.2, "{most} {step}");
    }
    #[test]
    fn it_comes_back_to_where_the_film_is() {
        let x = voice(8.0, 110.0);
        let (mut stretch, mut out) = (Stretch::new(1, 48000), vec![]);
        for (i, part) in x.chunks(480).enumerate() {
            if i == 100 { stretch.set(1.5) }
            if i == 300 { stretch.set(1.0) }
            stretch.run(part, &mut out);
        }
        assert!(stretch.is_idle() && stretch.pending() == 0.0);
        // The very same samples again, and not those of a little before.
        assert_eq!(out[out.len() - 48000..], x[x.len() - 48000..]);
    }
    #[test]
    fn nothing_moves_in_the_room() {
        let one = voice(3.0, 140.0);
        let x: Vec<f32> = one.iter().flat_map(|v| [*v, *v * 0.5, -*v]).collect();
        let out = run(&x, 3, 1.5);
        assert!(out.chunks_exact(3).all(|v| (v[1] - v[0] * 0.5).abs() < 1e-5 && (v[2] + v[0]).abs() < 1e-5));
    }
    #[test]
    fn silence_short_films_and_odd_numbers_are_fine() {
        for speed in SPEEDS {
            for frames in [0, 1, 7, 500, 1500, 3000] { assert!(run(&vec![0.1; frames * 2], 2, speed).iter().all(|v| v.is_finite())) }
            assert!(run(&vec![0.0; 48000], 1, speed).iter().all(|v| *v == 0.0));
        }
        let mut stretch = Stretch::new(2, 48000);
        stretch.set(f64::NAN);
        assert_eq!(stretch.speed(), 1.0);
    }
}
