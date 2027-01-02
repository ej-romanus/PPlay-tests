//! From one rate to another by any factor, which may change at any time and then glides there. With a factor of exactly one every sample comes out as it went
//! in, so it can be put between two samples of anything, and taken out again, without anybody hearing it.

use std::f64::consts::PI;

const TAPS: usize = 64;                             // at factors up to 1
const PHASES: usize = 512;
/// A hundred decibels down. What is between 20 and 22 kHz may be mirrored to just above, where nobody hears it.
const BETA: f64 = 10.0;
/// So much of the past stays, for a filter that is longer than the last one.
const KEPT: usize = 512;

/// The filter between two samples, for so many places between them, and one more that closes the circle.
struct Table { taps: usize, phases: usize, numbers: Vec<f32>, serves: f64 }
impl Table {
    fn new(factor: f64) -> Table {
        let factor = factor.clamp(1.0, 16.0);
        // Near one it has to be one, or a whole step between two samples would change them.
        let stretch = if factor < 1.02 { 1.0 } else { factor };
        let (taps, phases) = (((TAPS as f64 * stretch) as usize).next_multiple_of(16), (PHASES as f64 / stretch).ceil() as usize);
        let (half, norm) = (taps as f64 / 2.0, bessel(BETA));
        let mut numbers = vec![0f32; (phases + 1) * taps];
        for (p, row) in numbers.chunks_exact_mut(taps).enumerate() {
            let mut row64 = [0f64; 16 * TAPS + 16];
            let mut sum = 0.0;
            for (i, v) in row64[..taps].iter_mut().enumerate() {
                let x = i as f64 - (half - 1.0) - p as f64 / phases as f64;
                let w = (1.0 - (x / half).powi(2)).max(0.0);
                let s = if x.abs() < 1e-9 { 1.0 } else if stretch == 1.0 && x.fract() == 0.0 { 0.0 } else { (PI * x / stretch).sin() / (PI * x / stretch) };
                *v = s * bessel(BETA * w.sqrt()) / norm;
                sum += *v;
            }
            for (to, v) in row.iter_mut().zip(&row64) { *to = (v / sum) as f32 }
        }
        Table { taps, phases, numbers, serves: stretch }
    }
}
fn bessel(x: f64) -> f64 {
    let (mut sum, mut part, mut k) = (1.0, 1.0, 1.0);
    while part > sum * 1e-12 { part *= (x / (2.0 * k)).powi(2); sum += part; k += 1.0 }
    sum
}

pub struct Resampler {
    rate: f64,                                      // frames that come out in a second
    table: Table,
    lines: Vec<Vec<f32>>,                           // one for each channel
    whole: usize, part: f64,                        // where the next one to come out lies in them
    factor: f64, aim: f64, slope: f64,              // frames in for each one out
}
impl Resampler {
    pub fn new(wide: usize, factor: f64, rate_out: u32) -> Resampler {
        let table = Table::new(factor);
        // Silence before, so that the first to come out stands at the first that went in.
        Resampler { rate: rate_out as f64, lines: vec![vec![0.0; KEPT]; wide], whole: KEPT, part: 0.0, factor, aim: factor, slope: 0.0, table }
    }
    /// Takes over at a factor of one where this was the last that went by.
    pub fn after(past: &[f32], wide: usize, rate_out: u32) -> Resampler {
        let mut made = Resampler::new(wide, 1.0, rate_out);
        let frames = (past.len() / wide.max(1)).min(KEPT);
        for (i, frame) in past[past.len() - frames * wide..].chunks_exact(wide.max(1)).enumerate() {
            for (line, v) in made.lines.iter_mut().zip(frame) {
                line[KEPT - frames + i] = *v
            }
        }
        made
    }
    /// Glides to another factor in so many seconds.
    pub fn set(&mut self, factor: f64, within: f64) {
        if factor == self.aim { return }
        let most = factor.max(self.factor);
        if Table::new_serves(most) != self.table.serves { self.table = Table::new(most) }
        self.aim = factor;
        self.slope = (factor - self.factor).abs() / (within * self.rate).max(1.0);
    }
    pub fn factor(&self) -> f64 { self.factor }
    /// How many of the frames that went in haven't had their turn yet.
    pub fn pending(&self) -> f64 { self.lines.first().map_or(0, |line| line.len()) as f64 - self.whole as f64 - self.part }
    /// It changes nothing now, and can be left out after [`Resampler::finish`].
    pub fn is_idle(&self) -> bool { self.factor == 1.0 && self.aim == 1.0 && self.part == 0.0 }
    /// The last ones, which waited for more to come.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        let end = self.lines.first().map_or(0, |line| line.len());
        for i in self.whole..end { for line in &self.lines { out.push(line[i]) } }
        self.whole = end;
    }
    pub fn run(&mut self, x: &[f32], out: &mut Vec<f32>) {
        let wide = self.lines.len();
        if wide == 0 { return }
        for (k, line) in self.lines.iter_mut().enumerate() { line.extend(x.iter().skip(k).step_by(wide)) }
        let end = self.lines[0].len();
        let mut now = [0f32; 16 * TAPS + 16];
        loop {
            let (taps, phases) = (self.table.taps, self.table.phases as f64);
            let before = taps / 2 - 1;
            if self.whole + taps / 2 >= end { break }
            if self.is_idle() {
                // All that there is at once.
                for i in self.whole..end - taps / 2 { for line in &self.lines { out.push(line[i]) } }
                self.whole = end - taps / 2;
                break;
            }
            let place = self.part * phases;
            let (row, between) = (place as usize, (place - place.floor()) as f32);
            let (a, b) = self.table.numbers[row * taps..][..2 * taps].split_at(taps);
            let now = &mut now[..taps];
            for ((to, a), b) in now.iter_mut().zip(a).zip(b) { *to = a + (b - a) * between }
            for line in &self.lines { out.push(dot(&line[self.whole - before..][..taps], now)) }
            self.step();
        }
        let kept = KEPT + self.table.taps;
        if self.whole > 4 * KEPT + kept {
            let gone = self.whole - kept;
            for line in &mut self.lines { line.drain(..gone); }
            self.whole -= gone;
        }
    }
    #[inline(always)]
    fn step(&mut self) {
        if self.factor != self.aim {
            self.factor += (self.aim - self.factor).clamp(-self.slope, self.slope);
            if (self.factor - self.aim).abs() < 1e-12 { self.factor = self.aim }
            // On the way down the filter was that of the faster one, which leaves out more.
            if self.factor == self.aim && Table::new_serves(self.aim) != self.table.serves { self.table = Table::new(self.aim) }
        }
        let mut next = self.part + self.factor;
        // On the way out it slides to the next whole sample, by no more than a ten thousandth: a sixth of a cent.
        if self.factor == 1.0 && self.part != 0.0 { next = if 1.0 - self.part < 1e-4 { 2.0 } else { next + 1e-4 } }
        let whole = next.floor();
        self.whole += whole as usize;
        self.part = next - whole;
    }
}
impl Table { fn new_serves(factor: f64) -> f64 { let factor = factor.clamp(1.0, 16.0); if factor < 1.02 { 1.0 } else { factor } } }

#[inline(always)]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0f32; 16];
    for (a, b) in a.chunks_exact(16).zip(b.chunks_exact(16)) { for i in 0..16 { sums[i] += a[i] * b[i] } }
    sums.iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: f64, f: f64, frames: usize) -> Vec<f32> { (0..frames).map(|i| (0.5 * (2.0 * PI * f * i as f64 / rate).sin()) as f32).collect() }
    /// How far below the tone everything else is, in decibels. The tone is taken out by its best fit.
    fn beside(x: &[f32], rate: f64, f: f64) -> f64 {
        let (mut sa, mut ca, mut all) = (0.0, 0.0, 0.0);
        let w = 2.0 * PI * f / rate;
        for (i, v) in x.iter().enumerate() { let (s, c) = (w * i as f64).sin_cos(); sa += *v as f64 * s; ca += *v as f64 * c }
        let (a, b) = (2.0 * sa / x.len() as f64, 2.0 * ca / x.len() as f64);
        for (i, v) in x.iter().enumerate() { let (s, c) = (w * i as f64).sin_cos(); all += (*v as f64 - a * s - b * c).powi(2) }
        10.0 * (all / x.len() as f64 / ((a * a + b * b) / 2.0)).log10()
    }

    #[test]
    fn a_factor_of_one_changes_nothing() {
        let x = tone(48000.0, 1234.5, 20000);
        let mut r = Resampler::new(2, 1.0, 48000);
        let mut out = vec![];
        for part in x.chunks(998) { r.run(part, &mut out) }
        assert!(r.is_idle());
        r.finish(&mut out);
        assert_eq!(out, x);
    }
    #[test]
    fn tones_stay_clean_from_any_rate_to_any_other() {
        for (from, to) in [(44100, 48000), (48000, 44100), (96000, 48000), (48000, 192000), (32000, 48000), (192000, 44100)] {
            for f in [100.0, 997.0, 7000.0, 14000.0] {
                let mut r = Resampler::new(1, from as f64 / to as f64, to);
                let mut out = vec![];
                for part in tone(from as f64, f, from as usize).chunks(1000) { r.run(part, &mut out) }
                let seconds = out.len() as f64 / to as f64 + r.pending() / from as f64;
                assert!((seconds - 1.0).abs() < 2.0 / to as f64, "{from} {to}: {seconds}");
                // The whole number of turns nearest to half a second in the middle.
                let count = ((f / 2.0).floor() / f * to as f64).round() as usize;
                let clean = beside(&out[to as usize / 5..][..count], to as f64, f);
                assert!(clean < -90.0, "{from} {to} {f}: {clean}");
            }
        }
    }
    #[test]
    fn nobody_hears_it_come_and_go() {
        // A lock to the display while a tone plays. The steps between samples stay those of the tone.
        let x = tone(48000.0, 1000.0, 48000 * 4);
        let mut r = Resampler::new(1, 1.0, 48000);
        let mut out = vec![];
        for (i, part) in x.chunks(480).enumerate() {
            if i == 100 { r.set(1.00125, 0.25) }
            if i == 250 { r.set(1.0, 0.25) }
            r.run(part, &mut out);
        }
        assert!(r.is_idle());
        r.finish(&mut out);
        let w = 2.0 * PI * 1000.0 / 48000.0;
        // A tone follows x[n+1] = 2cos(w)x[n] - x[n-1]. A click doesn't.
        let worst = out.windows(3).map(|v| (v[2] as f64 - 2.0 * w.cos() * v[1] as f64 + v[0] as f64).abs()).fold(0.0, f64::max);
        assert!(worst < 3e-5, "{worst}");
        let less = x.len() - out.len();
        // For a second and a half, one in eight hundred.
        assert!((80..100).contains(&less), "{less}");
    }
}
