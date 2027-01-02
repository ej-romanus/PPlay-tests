//! All that happens to the sound between the decoder and the device, in this order: what the sound options do, the film's speakers to those that are there,
//! other speeds, and the device's rate. What changes nothing isn't run at all. It knows how much of the film is still inside, so that the clock is right.

use std::sync::Arc;

use pplay_reel::{Place, Seconds};

use crate::mix::Mix;
use crate::resample::Resampler;
use crate::shape::{self, Live, Look};
use crate::stretch::{FASTEST, SLOWEST, Stretch};

/// Makes two pieces that have nothing to do with each other join without a click: the step between them melts away over a few milliseconds.
pub struct Seam { wide: usize, over: usize, left: usize, last: Vec<f32>, step: Vec<f32>, is_due: bool }
impl Seam {
    pub fn new(wide: usize, rate: u32) -> Seam {
        Seam { wide, over: (rate as usize / 125).max(1), left: 0, last: vec![0.0; wide], step: vec![0.0; wide], is_due: false }
    }
    /// What comes next doesn't follow what was last.
    pub fn mark(&mut self) { self.is_due = true }
    /// It begins out of silence.
    pub fn reset(&mut self) { self.last.fill(0.0); self.left = 0; self.is_due = true }
    /// Whether [`Seam::run`] would change anything.
    pub fn is_idle(&self) -> bool { !self.is_due && self.left == 0 }
    pub fn run(&mut self, x: &mut [f32]) {
        if self.wide == 0 || x.len() < self.wide { return }
        if self.is_due {
            for ((step, last), first) in self.step.iter_mut().zip(&self.last).zip(&*x) { *step = last - first }
            (self.is_due, self.left) = (false, self.over);
        }
        if self.left > 0 {
            for frame in x.chunks_exact_mut(self.wide).take(self.left) {
                let part = self.left as f32 / self.over as f32;
                let part = part * part * (3.0 - 2.0 * part);
                for (v, step) in frame.iter_mut().zip(&self.step) { *v += step * part }
                self.left -= 1;
            }
        }
        self.note(x);
    }
    /// Only looks at how it ends.
    pub fn note(&mut self, x: &[f32]) { if x.len() >= self.wide { self.last.copy_from_slice(&x[x.len() - self.wide..]) } }
    /// A few milliseconds that lead from what was last to silence.
    pub fn tail(&mut self, out: &mut Vec<f32>) {
        if self.last.iter().all(|v| *v == 0.0) { return }
        let start = out.len();
        out.resize(start + self.over * self.wide, 0.0);
        self.mark();
        self.run(&mut out[start..]);
    }
}

/// How it is to sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner { pub look: Look, pub speed: f64, /// Voices stay as high as they are at other speeds. Otherwise it is a tape that runs faster.
    pub keeps_voices: bool, /// See [`crate::Clock::lock_to`].
    pub lock: f64 }
impl Default for Manner { fn default() -> Manner { Manner { look: Look::default(), speed: 1.0, keeps_voices: true, lock: 1.0 } } }

pub struct Line {
    rate: u32, places: Arc<[Place]>, out_rate: u32, out_places: Arc<[Place]>,
    live: Live, mix: Mix, mixed: usize,
    stretch: Stretch, resampler: Option<Resampler>, factor: f64,
    /// Frames inside the first two.
    in_live: isize, in_mix: usize,
    /// In the film's own places before everything, and in the device's after the mix.
    front: Seam, seam: Seam,
    x: Vec<f32>, a: Vec<f32>, b: Vec<f32>, c: Vec<f32>, flat: Vec<f32>,
}
impl Line {
    pub fn new(rate: u32, places: &Arc<[Place]>, out_rate: u32, out_places: &Arc<[Place]>) -> Line {
        let (rate, out_rate) = (rate.clamp(1000, 768_000), out_rate.clamp(1000, 768_000));
        let at: Vec<shape::Place> = places.iter().map(|&place| place.into()).collect();
        let factor = rate as f64 / out_rate as f64;
        Line {
            rate,
            places: places.clone(),
            out_rate,
            out_places: out_places.clone(),
            live: Live::new(rate, &at, false),
            mix: Mix::new(places, out_places, rate),
            mixed: places.len(),
            stretch: Stretch::new(out_places.len(), rate),
            resampler: (factor != 1.0).then(|| Resampler::new(out_places.len(), factor, out_rate)),
            factor,
            in_live: 0,
            in_mix: 0,
            front: Seam::new(places.len(), rate),
            seam: Seam::new(out_places.len(), rate),
            x: vec![],
            a: vec![],
            b: vec![],
            c: vec![],
            flat: vec![],
        }
    }
    pub fn fits(&self, rate: u32, places: &[Place]) -> bool { self.rate == rate.clamp(1000, 768_000) && *self.places == *places }
    /// What was learned about the film's loudness goes on here.
    pub fn learn(&mut self, before: &Line) { self.live.learn(&before.live) }
    /// After a jump.
    pub fn reset(&mut self) {
        self.live.reset();
        self.set_mix(self.live.channels());
        self.stretch.reset();
        if let Some(resampler) = &mut self.resampler { *resampler = Resampler::new(self.out_places.len(), resampler.factor(), self.out_rate) }
        (self.in_live, self.in_mix) = (0, 0);
        (self.front, self.seam) = (Seam::new(self.places.len(), self.rate), Seam::new(self.out_places.len(), self.rate));
    }
    /// What comes next doesn't follow what was last.
    pub fn break_here(&mut self) { self.front.mark() }
    fn set_mix(&mut self, channels: usize) {
        self.mixed = channels;
        self.mix = if channels == self.places.len() {
            Mix::new(&self.places, &self.out_places, self.rate)
        } else {
            Mix::new(&[Place::Left, Place::Right], &self.out_places, self.rate)
        };
    }
    /// The film that went in and hasn't come out yet.
    pub fn pending(&self) -> Seconds {
        let after = self.resampler.as_ref().map_or(0.0, |resampler| resampler.pending()) * self.stretch.speed();
        (self.in_live as f64 + self.in_mix as f64 + self.stretch.pending() + after) / self.rate as f64
    }
    fn set(&mut self, manner: &Manner) {
        let speed = manner.speed.clamp(SLOWEST, FASTEST);
        let (stretch, tape) = if manner.keeps_voices { (speed, 1.0) } else { (1.0, speed) };
        self.stretch.set(stretch);
        let factor = self.factor * tape * manner.lock;
        match &mut self.resampler {
            None if factor == 1.0 => {}
            None => {
                let mut made = Resampler::after(self.stretch.past(), self.out_places.len(), self.out_rate);
                made.set(factor, glide(1.0, factor));
                self.resampler = Some(made)
            }
            Some(resampler) => {
                let now = resampler.factor();
                resampler.set(factor, glide(now, factor))
            }
        }
    }
    /// Adds what comes out of `x` to `out`, in the device's own rate and places.
    pub fn run(&mut self, x: &[f32], manner: &Manner, out: &mut Vec<f32>) {
        let wide = self.places.len();
        if wide == 0 || self.out_places.is_empty() { return }
        self.set(manner);
        let frames = x.len() / wide;
        let mut joined = std::mem::take(&mut self.x);
        let x = if self.front.is_idle() {
            self.front.note(x);
            x
        } else {
            joined.clear();
            joined.extend_from_slice(x);
            self.front.run(&mut joined);
            &joined[..]
        };
        let (mut a, mut b, mut c) = (std::mem::take(&mut self.a), std::mem::take(&mut self.b), std::mem::take(&mut self.c));
        let shaped: &[f32] = if self.live.feed(x, manner.look, &mut a).is_some() { &a } else { x };
        let channels = self.live.channels();
        self.in_live += frames as isize - (shaped.len() / channels.max(1)) as isize;
        b.clear();
        if channels != self.mixed {
            // Other parts of the sound are mixed now. What was inside comes out first.
            self.flush_mix(&mut b);
            self.seam.run(&mut b);
            self.set_mix(channels);
            self.seam.mark();
        }
        let mixed: &[f32] = if self.mix.is_same() && b.is_empty() && self.seam.is_idle() { self.seam.note(shaped); shaped } else {
            let late = self.mix.behind(self.rate);
            let start = b.len();
            self.mix.run(shaped, &mut b);
            let fresh = (shaped.len() / channels.max(1)).min(late - self.in_mix.min(late));
            if fresh > 0 { b.drain(start..start + fresh * self.out_places.len()); self.in_mix += fresh }
            self.seam.run(&mut b[start..]);
            &b
        };
        match &mut self.resampler {
            None => self.stretch.run(mixed, out),
            Some(resampler) => {
                c.clear();
                self.stretch.run(mixed, &mut c);
                resampler.run(&c, out);
                if resampler.is_idle() && self.factor == 1.0 { resampler.finish(out); self.resampler = None }
            }
        }
        (self.x, self.a, self.b, self.c) = (joined, a, b, c);
    }
    fn flush_mix(&mut self, out: &mut Vec<f32>) {
        if self.in_mix == 0 { return }
        self.flat.clear();
        self.flat.resize(self.in_mix * self.mixed, 0.0);
        self.mix.run(&self.flat, out);
        self.in_mix = 0;
    }
    /// What is still inside, when nothing more comes or something else follows.
    pub fn finish(&mut self, manner: &Manner, out: &mut Vec<f32>) {
        if self.places.is_empty() || self.out_places.is_empty() { return }
        // Silence pushes it out of the options, and may end a little late.
        if self.in_live > 0 { let quiet = vec![0.0; self.in_live as usize * self.places.len()]; self.run(&quiet, manner, out); self.in_live = 0 }
        let (mut b, mut c) = (vec![], vec![]);
        self.flush_mix(&mut b);
        self.stretch.run(&b, &mut c);
        self.stretch.finish(&mut c);
        match &mut self.resampler {
            None => out.append(&mut c),
            Some(resampler) => {
                resampler.run(&c, out);
                let rest = resampler.pending().max(0.0) as usize;
                // Its filter wants to see something behind the last one.
                resampler.run(&vec![0.0; 2048 * self.out_places.len()], &mut b);
                let frames = ((rest as f64 / resampler.factor()).ceil() as usize * self.out_places.len()).min(b.len());
                out.extend_from_slice(&b[..frames]);
            }
        }
        self.reset();
    }
}
/// A lock glides over a quarter of a second, a tape changes its speed at once, as far as that goes without a click.
fn glide(from: f64, to: f64) -> f64 { if (to / from - 1.0).abs() < 0.01 { 0.25 } else { 0.03 } }

#[cfg(test)]
mod tests {
    use super::*;
    use Place::*;

    fn stereo() -> Arc<[Place]> {
        [Left, Right].into()
    }
    fn five() -> Arc<[Place]> {
        [Left, Right, Centre, Low, SideLeft, SideRight].into()
    }
    fn tone(frames: usize, wide: usize, from: usize) -> Vec<f32> {
        (from..from + frames).flat_map(|i| std::iter::repeat_n((i as f32 * 0.0262).sin() * 0.3, wide)).collect()
    }

    #[test]
    fn nothing_changes_what_needs_no_change() {
        let mut line = Line::new(48000, &five(), 48000, &five());
        let (x, mut out) = (tone(5000, 6, 0), vec![]);
        for part in x.chunks(6 * 480) { line.run(part, &Manner::default(), &mut out); assert_eq!(line.pending(), 0.0) }
        assert_eq!(out, x);
    }
    #[test]
    fn whatever_changes_it_never_clicks_and_loses_nothing() {
        // Everything that a viewer can switch, one after the other, while a tone plays from every speaker.
        let look = Look::default();
        let list = [
            Manner::default(),
            Manner { look: Look { voices: true, ..look }, ..Manner::default() },
            Manner { look: Look { stereo: true, ..look }, ..Manner::default() },
            Manner { speed: 1.5, ..Manner::default() },
            Manner { look: Look { stereo: true, ..look }, speed: 2.0, ..Manner::default() },
            Manner::default(),
            Manner { lock: 1.00125, ..Manner::default() },
            Manner { speed: 2.0, keeps_voices: false, ..Manner::default() },
            Manner { look: Look { bass: true, boost: 2.0, ..look }, ..Manner::default() },
            Manner { speed: 0.5, keeps_voices: false, ..Manner::default() },
            Manner::default(),
            Manner::default(),
        ];
        for (rate, places) in [(48000, stereo()), (48000, five()), (44100, stereo()), (96000, five())] {
            let mut line = Line::new(rate, &five(), 48000, &places);
            let (mut out, mut film, mut from, mut shown, mut ends) = (vec![], 0.0, 0, 0.0, vec![]);
            for manner in &list {
                for _ in 0..30 {
                    let start = out.len();
                    line.run(&tone(1024, 6, from), manner, &mut out);
                    from += 1024;
                    // What came out took as much of the film as the line says.
                    let now = from as f64 / rate as f64 - line.pending();
                    film += (out.len() - start) as f64 / places.len() as f64 / 48000.0 * manner.speed * manner.lock;
                    shown = now;
                    assert!(line.pending() > -0.03 && line.pending() < 0.12 * manner.speed.max(1.0), "{} {manner:?}", line.pending());
                }
                ends.push(out.len() / places.len());
            }
            assert!((film - shown).abs() < 0.1, "{film} {shown}");
            assert!(line.pending() < 0.02, "{}", line.pending());
            // No step larger than a loud tone at twice the height makes, with both sides of five on top of each other.
            let heard: Vec<f32> = out.chunks_exact(places.len()).map(|frame| frame[0]).collect();
            let (at, most) =
                heard.windows(2).map(|two| (two[1] - two[0]).abs()).enumerate().fold((0, 0.0), |most, now| if now.1 > most.1 { now } else { most });
            assert!(
                most < 0.065 * 48000.0f32.max(rate as f32) / 48000.0,
                "{rate} {}: {most} at {at} of {}, {:?} {ends:?}",
                places.len(),
                heard.len(),
                &heard[at - 4..at + 6]
            );
        }
    }
    #[test]
    fn the_end_comes_out_too() {
        for manner in [
            Manner::default(),
            Manner { speed: 1.5, ..Manner::default() },
            Manner { look: Look { night: true, ..Look::default() }, lock: 1.001, ..Manner::default() },
        ] {
            for rate in [48000, 44100] {
                let (mut line, mut out) = (Line::new(rate, &five(), 48000, &stereo()), vec![]);
                for i in 0..40 { line.run(&tone(1000, 6, i * 1000), &manner, &mut out) }
                line.finish(&manner, &mut out);
                let seconds = out.len() as f64 / 2.0 / 48000.0 * manner.speed;
                assert!((seconds - 40000.0 / rate as f64).abs() < 0.03, "{rate} {manner:?}: {seconds}");
                assert_eq!(line.pending(), 0.0);
            }
        }
    }
    #[test]
    fn two_things_join_without_a_step() {
        let mut seam = Seam::new(1, 48000);
        seam.note(&[0.5]);
        seam.mark();
        let mut x = vec![-0.5; 1000];
        seam.run(&mut x);
        assert!((x[0] - 0.5).abs() < 1e-6 && x[999] == -0.5 && x.windows(2).all(|two| (two[1] - two[0]).abs() < 0.005));
        let mut out = vec![];
        seam.tail(&mut out);
        assert!((out[0] + 0.5).abs() < 1e-2 && out.last().unwrap().abs() < 1e-3);
    }
    #[test]
    fn no_option_makes_a_step_by_itself() {
        let (look, usual) = (Look::default(), Manner::default());
        let cases = [
            Manner { speed: 2.0, keeps_voices: false, ..usual },
            Manner { speed: 0.5, keeps_voices: false, ..usual },
            Manner { look: Look { bass: true, ..look }, ..usual },
            Manner { look: Look { boost: 2.0, ..look }, ..usual },
            Manner { look: Look { stereo: true, ..look }, ..usual },
            Manner { look: Look { voices: true, ..look }, ..usual },
            Manner { speed: 1.5, ..usual },
        ];
        for (rate, places) in [(48000, five()), (44100, five()), (48000, stereo())] {
            for manner in &cases {
                let (mut line, mut out, mut from) = (Line::new(rate, &places, 48000, &stereo()), vec![], 0);
                for manner in [&usual, manner, &usual] { for _ in 0..30 { line.run(&tone(1024, places.len(), from), manner, &mut out); from += 1024 } }
                let heard: Vec<f32> = out.chunks_exact(2).map(|frame| frame[0]).collect();
                // What a smooth curve doesn't have. Another mix is another sound, which fades over from where the old one was.
                let most = heard[300..].windows(4).map(|v| (v[3] - 3.0 * v[2] + 3.0 * v[1] - v[0]).abs()).fold(0.0, f32::max);
                assert!(most < if manner.look.stereo { 0.04 } else { 0.0005 }, "{rate} {} {manner:?}: {most}", places.len());
            }
        }
    }
}
