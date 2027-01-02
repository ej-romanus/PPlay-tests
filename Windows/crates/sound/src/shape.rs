//! What the sound options do. With every option off nothing here runs and the sound is left as it is. A port of `Engine/Apple/SoundShape.h`.

use std::f64::consts::PI;
use std::sync::OnceLock;

use pplay_reel::Place as Speaker;

/// Which part a speaker has in all this. There is no more to it than these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place { Left, Right, Centre, Low, LeftBack, RightBack, Back, Other }

impl From<Speaker> for Place {
    fn from(place: Speaker) -> Place {
        match place {
            Speaker::Left | Speaker::LeftOfCentre => Place::Left,
            Speaker::Right | Speaker::RightOfCentre => Place::Right,
            Speaker::Centre => Place::Centre,
            Speaker::Low => Place::Low,
            Speaker::BackLeft | Speaker::SideLeft => Place::LeftBack,
            Speaker::BackRight | Speaker::SideRight => Place::RightBack,
            Speaker::BackCentre => Place::Back,
            _ => Place::Other,
        }
    }
}

/// The order FLAC and most decoders keep.
pub fn places(channels: usize) -> Vec<Place> {
    use Place::*;
    match channels {
        1 => vec![Centre],
        2 => vec![Left, Right],
        3 => vec![Left, Right, Centre],
        4 => vec![Left, Right, LeftBack, RightBack],
        5 => vec![Left, Right, Centre, LeftBack, RightBack],
        6 => vec![Left, Right, Centre, Low, LeftBack, RightBack],
        7 => vec![Left, Right, Centre, Low, Back, LeftBack, RightBack],
        8 => vec![Left, Right, Centre, Low, LeftBack, RightBack, LeftBack, RightBack],
        _ => vec![Other; channels],
    }
}

/// What the viewer wants done to the sound.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Clearer speech.
    pub voices: bool,
    /// Loud parts softer, quiet ones louder.
    pub night: bool,
    /// Every film about as loud.
    pub level: bool,
    pub bass: bool,
    /// Surround mixed down here, with its bass and clearer voices, instead of going to all the speakers there are.
    pub stereo: bool,
    /// Windows may spread stereo around somebody who wears headphones. Nothing here looks at it, but what chooses the way out does.
    pub spatial: bool,
    /// Above 1 for more than full volume.
    pub boost: f32,
}
impl Default for Look { fn default() -> Look { Look { voices: false, night: false, level: false, bass: false, stereo: false, spatial: true, boost: 1.0 } } }
impl Look {
    /// Whether anything is done to the samples at all.
    pub fn any(&self) -> bool {
        self.voices || self.night || self.level || self.bass || self.stereo || self.boost > 1.001
    }
    pub fn same_but(&self, o: &Look) -> bool {
        self.voices == o.voices && self.night == o.night && self.level == o.level && self.bass == o.bass && self.stereo == o.stereo
    }
}
impl PartialEq for Look { fn eq(&self, o: &Look) -> bool { self.same_but(o) && (self.boost - o.boost).abs() < 0.001 } }

#[derive(Clone, Copy, Debug)]
pub struct Filter { b0: f64, b1: f64, b2: f64, a1: f64, a2: f64 }
#[derive(Clone, Copy, Debug, Default)]
pub struct State { x: f64, y: f64 }
impl Filter {
    #[inline(always)]
    pub fn run(&self, s: &mut State, input: f64) -> f64 {
        let out = self.b0 * input + s.x;
        s.x = self.b1 * input - self.a1 * out + s.y;
        s.y = self.b2 * input - self.a2 * out;
        out
    }
    fn made(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Filter { Filter { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 } }
    // Robert Bristow-Johnson's formulas.
    pub fn peak(rate: f64, f: f64, q: f64, db: f64) -> Filter {
        let (amount, w) = (10f64.powf(db / 40.0), 2.0 * PI * f.min(rate * 0.45) / rate);
        let (a, c) = (w.sin() / (2.0 * q), w.cos());
        Filter::made(1.0 + a * amount, -2.0 * c, 1.0 - a * amount, 1.0 + a / amount, -2.0 * c, 1.0 - a / amount)
    }
    pub fn low_shelf(rate: f64, f: f64, db: f64) -> Filter {
        let (a, w) = (10f64.powf(db / 40.0), 2.0 * PI * f / rate);
        let (c, s) = (w.cos(), w.sin() * (2.0 * a).sqrt());
        Filter::made(
            a * ((a + 1.0) - (a - 1.0) * c + s),
            2.0 * a * ((a - 1.0) - (a + 1.0) * c),
            a * ((a + 1.0) - (a - 1.0) * c - s),
            (a + 1.0) + (a - 1.0) * c + s,
            -2.0 * ((a - 1.0) + (a + 1.0) * c),
            (a + 1.0) + (a - 1.0) * c - s,
        )
    }
    pub fn high_pass(rate: f64, f: f64) -> Filter {
        let w = 2.0 * PI * f / rate;
        let (a, c) = (w.sin() / 2f64.sqrt(), w.cos());
        Filter::made((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + a, -2.0 * c, 1.0 - a)
    }
    pub fn low_pass(rate: f64, f: f64) -> Filter {
        let w = 2.0 * PI * f.min(rate * 0.45) / rate;
        let (a, c) = (w.sin() / 2f64.sqrt(), w.cos());
        Filter::made((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + a, -2.0 * c, 1.0 - a)
    }
    // The two that ITU-R BS.1770 puts in front of a loudness meter, for any rate.
    #[allow(clippy::excessive_precision)]
    pub fn head(rate: f64) -> Filter {
        let (k, q, vh) = ((PI * 1681.974450955533 / rate).tan(), 0.7071752369554196, 10f64.powf(3.999843853973347 / 20.0));
        let (vb, a0) = (vh.powf(0.4996667741545416), 1.0 + k / q + k * k);
        Filter {
            b0: (vh + vb * k / q + k * k) / a0,
            b1: 2.0 * (k * k - vh) / a0,
            b2: (vh - vb * k / q + k * k) / a0,
            a1: 2.0 * (k * k - 1.0) / a0,
            a2: (1.0 - k / q + k * k) / a0,
        }
    }
    #[allow(clippy::excessive_precision)]
    pub fn rumble(rate: f64) -> Filter {
        let (k, q) = ((PI * 38.13547087602444 / rate).tan(), 0.5003270373238773);
        let a0 = 1.0 + k / q + k * k;
        Filter { b0: 1.0, b1: -2.0, b2: 1.0, a1: 2.0 * (k * k - 1.0) / a0, a2: (1.0 - k / q + k * k) / a0 }
    }
}

const BINS: usize = 800;                            // tenths, from -70

/// How loud a film has been so far, by EBU R128: 0.4 second blocks, without the silent and the quiet ones.
#[derive(Clone)]
pub struct Meter {
    bins: Box<[u32; BINS]>,
    parts: [f64; 4],                                // the last four tenths of a second
    filled: usize,
    pub blocks: u32,
}
impl Default for Meter { fn default() -> Meter { Meter { bins: Box::new([0; BINS]), parts: [0.0; 4], filled: 0, blocks: 0 } } }
impl Meter {
    pub fn loud(power: f64) -> f64 { if power > 1e-12 { -0.691 + 10.0 * power.log10() } else { -120.0 } }
    /// - `power`: the mean over a tenth of a second.
    pub fn add(&mut self, power: f64) {
        self.parts[self.filled & 3] = power;
        self.filled += 1;
        if self.filled < 4 { return }
        let l = Meter::loud(self.parts.iter().sum::<f64>() / 4.0);
        if l <= -70.0 { return }
        self.bins[(((l + 70.0) * 10.0) as usize).min(BINS - 1)] += 1;
        self.blocks += 1;
    }
    pub fn whole(&self) -> f64 {
        let mean = |from: f64| {
            let (mut sum, mut n) = (0.0, 0u64);
            for (i, &count) in self.bins.iter().enumerate().skip(from.max(0.0) as usize) {
                if count > 0 { sum += count as f64 * 10f64.powf((i as f64 + 0.5) / 100.0); n += count as u64 }
            }
            if n > 0 { 10.0 * (sum / n as f64).log10() - 70.0 } else { -120.0 }
        };
        let all = mean(0.0);
        if all <= -120.0 { all } else { mean((all - 10.0 + 70.0) * 10.0) }
    }
}

const TAPS: usize = 32;                             // for the peaks between samples
const BEFORE: usize = TAPS / 2 - 1;
const BETWEEN: usize = 7;
const TARGET: f64 = -20.0;                          // LUFS
const CEILING: f64 = 0.8913;                        // one decibel below full

fn between() -> &'static [[f32; TAPS]; BETWEEN] {
    static TABLE: OnceLock<[[f32; TAPS]; BETWEEN]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [[0f32; TAPS]; BETWEEN];
        for (p, row) in t.iter_mut().enumerate() {
            let mut total = 0f64;
            for (k, v) in row.iter_mut().enumerate() {
                let x = (p as f64 + 1.0) / (BETWEEN as f64 + 1.0) - (k as f64 - BEFORE as f64);
                let w = 0.5 + 0.5 * (PI * x / (TAPS as f64 / 2.0 + 0.5)).cos();
                *v = if x.abs() < 1e-9 { 1.0 } else { ((PI * x).sin() / (PI * x) * w) as f32 };
                total += *v as f64;
            }
            for v in row.iter_mut() { *v = (*v as f64 / total) as f32 }
        }
        t
    })
}

/// Holds the peaks below one decibel under full, those between two samples too, and sees them coming. What is quieter goes through as it came.
#[derive(Clone)]
pub struct Limiter {
    wide: usize,
    span: usize,                                    // frames it looks ahead
    line: Vec<f32>,                                 // delayed frames
    head: usize,
    size: usize,                                    // of the line, in frames
    near: Vec<u32>,                                 // for each channel, how many more frames the peaks between its samples have to be looked at
    eased: Vec<f64>,                                // what each moment allows, after release
    lows: std::collections::VecDeque<(i64, f64)>,   // ascending, for the lowest in the window
    sum: f64, last: f64, release: f64,
    now: i64,
}
impl Limiter {
    pub fn new(rate: u32, wide: usize) -> Limiter {
        let rate = rate.max(8000);
        let span = rate as usize / 200;
        Limiter {
            wide, span, line: vec![0.0; (span + TAPS) * wide], head: 0, size: span + TAPS, near: vec![0; wide], eased: vec![1.0; span],
            lows: std::collections::VecDeque::with_capacity(span + 8), sum: span as f64, last: 1.0, release: 1.0 - (-1.0 / (0.12 * rate as f64)).exp(), now: 0,
        }
    }
    /// Frames that what comes out is behind what goes in.
    pub fn behind(rate: u32) -> usize { rate.max(8000) as usize / 200 + BEFORE }
    /// One moment in, and out again as many frames later as it takes to see a peak coming.
    /// - `holds`: whether peaks count. Otherwise it is only late.
    #[inline]
    pub fn run(&mut self, frame: &[f64], holds: bool, to: &mut [f32]) {
        let (wide, size) = (self.wide, self.size);
        for (slot, v) in self.line[self.head * wide..][..wide].iter_mut().zip(frame) { *slot = *v as f32 }
        let mut allowed = 1.0;
        if holds {
            let mut most = 0f32;
            for (k, near) in self.near.iter_mut().enumerate() {
                let middle = if self.head >= TAPS - 1 - BEFORE { self.head - (TAPS - 1 - BEFORE) } else { self.head + size - (TAPS - 1 - BEFORE) };
                most = most.max(self.line[middle * wide + k].abs());
                // Nothing between small samples comes near the ceiling.
                if self.line[self.head * wide + k].abs() > 0.4 { *near = TAPS as u32 }
                if *near == 0 { continue }
                *near -= 1;
                let mut seen = [0f32; TAPS];
                let mut i = if self.head >= TAPS - 1 { self.head - (TAPS - 1) } else { self.head + size - (TAPS - 1) };
                for v in &mut seen { *v = self.line[i * wide + k]; i += 1; if i == size { i = 0 } }
                for f in between() { most = most.max(dot(&seen, f).abs()) }
            }
            if most as f64 > CEILING { allowed = CEILING / most as f64 }
        } else { self.near.fill(TAPS as u32) }
        // The lowest of the last few moments, eased back slowly, then averaged so that it never jumps.
        let (now, span) = (self.now, self.span as i64);
        while self.lows.back().is_some_and(|low| low.1 >= allowed) { self.lows.pop_back(); }
        self.lows.push_back((now, allowed));
        while self.lows.front().is_some_and(|low| low.0 < now - span) { self.lows.pop_front(); }
        let low = self.lows.front().map_or(1.0, |low| low.1);
        self.last = low.min(self.last + (1.0 - self.last) * self.release);
        if self.last > 0.999999 { self.last = low.min(1.0) }
        let at = (now % span) as usize;
        self.sum += self.last - self.eased[at];
        self.eased[at] = self.last;
        if at == 0 { self.sum = self.eased.iter().sum() }
        let hold = self.sum / span as f64;
        let behind = self.span + BEFORE;
        let from = &self.line[if self.head >= behind { self.head - behind } else { self.head + size - behind } * wide..][..wide];
        if hold >= 0.9999999 { to[..wide].copy_from_slice(from) } else { for (to, v) in to.iter_mut().zip(from) { *to = (*v as f64 * hold) as f32 } }
        self.head = if self.head + 1 == size { 0 } else { self.head + 1 };
        self.now += 1;
    }
}
#[inline(always)]
fn dot(a: &[f32; TAPS], b: &[f32; TAPS]) -> f32 {
    let mut sums = [0f32; 8];
    for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) { for i in 0..8 { sums[i] += a[i] * b[i] } }
    sums.iter().sum()
}

/// More channels than this don't come.
pub const MOST: usize = 32;

/// Copies of it carry on from the same moment.
#[derive(Clone)]
pub struct Shaper {
    at: Vec<Place>,
    rate: u32, mixed: usize,
    // Loudness
    head: Filter, rumble: Filter,
    weighted: Vec<[State; 2]>,
    weight: Vec<f64>,
    meter: Meter,
    tenth: f64, tenth_count: u32,
    level_now: f64,                                 // decibels
    heard: f64,                                     // power, followed for the night mode
    night_now: f64,
    // Speech and bass
    speech: Filter, shelf: Filter, clean: Filter,
    tone: Vec<[State; 3]>,
    middle: State,
    boost_now: f64, gain: f64, aim: f64,
    tick: u32,
    limiter: Limiter,
    pub look: Look,
}
impl Shaper {
    pub fn new(look: Look, sample_rate: u32, at: &[Place]) -> Shaper {
        let rate = sample_rate.max(8000);
        let (f, mixed) = (rate as f64, if look.stereo && at.len() > 2 { 2 } else { at.len() });
        Shaper {
            at: at.to_vec(),
            rate,
            mixed,
            head: Filter::head(f),
            rumble: Filter::rumble(f),
            weighted: vec![[State::default(); 2]; at.len()],
            weight: at
                .iter()
                .map(|p| match p {
                    Place::Low => 0.0,
                    Place::LeftBack | Place::RightBack | Place::Back => 1.41,
                    _ => 1.0,
                })
                .collect(),
            meter: Meter::default(),
            tenth: 0.0,
            tenth_count: 0,
            level_now: 0.0,
            heard: 0.0,
            night_now: 0.0,
            speech: Filter::peak(f, 2600.0, 0.8, 3.5),
            shelf: Filter::low_shelf(f, 95.0, 5.0),
            clean: Filter::high_pass(f, 75.0),
            tone: vec![[State::default(); 3]; at.len()],
            middle: State::default(),
            boost_now: look.boost as f64,
            gain: 1.0,
            aim: 1.0,
            tick: 0,
            limiter: Limiter::new(rate, mixed),
            look,
        }
    }
    pub fn channels(&self) -> usize { self.mixed }
    /// Frames that what comes out is behind what goes in. The same for every look at one rate.
    pub fn behind(sample_rate: u32) -> usize { Limiter::behind(sample_rate) }
    pub fn loudness(&self) -> f64 { self.meter.whole() }
    pub fn levelling(&self) -> f64 { self.level_now }
    pub fn set_boost(&mut self, to: f32) { self.look.boost = to }
    /// What was learned about the film, for a fresh start elsewhere in it.
    pub fn learn(&mut self, o: &Shaper) {
        if !self.look.level || !o.look.level { return }
        self.meter = o.meter.clone();
        self.level_now = o.level_now;
        self.gain = 10f64.powf(self.level_now / 20.0);
        self.aim = self.gain;
    }
    // Slow decisions, a few hundred times a second.
    fn decide(&mut self) {
        if self.look.level {
            let wanted = if self.meter.blocks > 0 { (TARGET - self.meter.whole()).clamp(-12.0, 9.0) * (self.meter.blocks as f64 / 60.0).min(1.0) } else { 0.0 };
            let step = (if self.meter.blocks < 300 { 1.5 } else { 0.4 }) * 32.0 / self.rate as f64;
            self.level_now += (wanted - self.level_now).clamp(-step, step);
        }
        if self.look.night {
            // Three to one above -30, and quiet speech up to 7 dB louder. What is nearly silent stays that way.
            let l = Meter::loud(self.heard) + self.level_now;
            let over = l + 30.0;
            let softened = if over <= -5.0 { 0.0 } else if over < 5.0 { (over + 5.0) * (over + 5.0) / 20.0 } else { over };
            self.night_now = 7.0 * ((l + 65.0) / 15.0).clamp(0.0, 1.0) - softened * 2.0 / 3.0;
        }
        self.aim = 10f64.powf((self.level_now + self.night_now) / 20.0);
    }
    /// Adds as many frames to `out` as there are in `x`.
    pub fn run(&mut self, x: &[f32], out: &mut Vec<f32>) {
        let (touched, wide, start) = (self.look.any(), self.at.len(), out.len());
        if wide == 0 { return }
        let rate = self.rate as f64;
        out.resize(start + x.len() / wide * self.mixed, 0.0);
        let mut c = [0f64; MOST];
        let (attack, fall, smooth) = (1.0 - (-1.0 / (0.008 * rate)).exp(), 1.0 - (-1.0 / (0.35 * rate)).exp(), 1.0 - (-1.0 / (0.006 * rate)).exp());
        let find = |place| self.at.iter().rposition(|p| *p == place);
        let (centre, left, right) = (find(Place::Centre), find(Place::Left), find(Place::Right));
        for (x, to) in x.chunks_exact(wide).zip(out[start..].chunks_exact_mut(self.mixed)) {
            for (c, x) in c.iter_mut().zip(x) { *c = *x as f64 }
            if touched {
                if self.look.level || self.look.night {
                    let mut power = 0.0;
                    for k in 0..wide {
                        if self.weight[k] <= 0.0 { continue }
                        let s = &mut self.weighted[k];
                        let v = self.head.run(&mut s[0], c[k]);
                        let v = self.rumble.run(&mut s[1], v);
                        power += self.weight[k] * v * v;
                    }
                    self.heard += (power - self.heard) * if power > self.heard { attack } else { fall };
                    self.tenth += power;
                    self.tenth_count += 1;
                    if self.tenth_count >= self.rate / 10 { self.meter.add(self.tenth / self.tenth_count as f64); self.tenth = 0.0; self.tenth_count = 0 }
                }
                if self.tick & 31 == 0 { self.decide() }
                self.tick = self.tick.wrapping_add(1);
                self.gain += (self.aim - self.gain) * smooth;
                self.boost_now += (self.look.boost as f64 - self.boost_now) * smooth;
                if self.look.voices { self.speak(&mut c, centre, left, right) }
                if self.look.bass {
                    for k in 0..wide {
                        match self.at[k] {
                            Place::Left | Place::Right => c[k] = self.shelf.run(&mut self.tone[k][1], c[k]),
                            _ if wide == 1 => c[k] = self.shelf.run(&mut self.tone[k][1], c[k]),
                            Place::Low => c[k] *= 1.5,
                            _ => {}
                        }
                    }
                }
                if self.mixed != wide { self.mix(&mut c) }
                let g = self.gain * self.boost_now;
                for c in &mut c[..self.mixed] { *c *= g }
            }
            self.limiter.run(&c[..self.mixed], touched, to);
        }
    }
    #[inline(always)]
    fn speak(&mut self, c: &mut [f64; MOST], centre: Option<usize>, left: Option<usize>, right: Option<usize>) {
        if let Some(centre) = centre {
            // Films keep speech in the centre.
            let wide = self.at.len();
            let s = &mut self.tone[centre];
            let cleaned = self.clean.run(&mut s[2], c[centre]);
            c[centre] = self.speech.run(&mut s[0], cleaned) * if wide > 1 { 1.33 } else { 1.0 };
            for k in 0..wide { if k != centre && self.at[k] != Place::Low { c[k] *= 0.84 } }
        } else if let (Some(left), Some(right)) = (left, right) {
            // In stereo it is what both sides have in common.
            let (both, apart) = ((c[left] + c[right]) / 2.0, (c[left] - c[right]) / 2.0 * 0.8);
            let said = self.speech.run(&mut self.middle, both) * 1.19;
            c[left] = said + apart;
            c[right] = said - apart;
        }
    }
    // Keeps the bass channel, which most players drop, and as loud as before. The limiter takes care of the peaks.
    #[inline(always)]
    fn mix(&self, c: &mut [f64; MOST]) {
        let (mut l, mut r) = (0.0, 0.0);
        for (place, &v) in self.at.iter().zip(c.iter()) {
            match place {
                Place::Left => l += v,
                Place::Right => r += v,
                Place::LeftBack => l += v * 0.7071,
                Place::RightBack => r += v * 0.7071,
                Place::Back => { l += v * 0.5; r += v * 0.5 }
                _ => { l += v * 0.7071; r += v * 0.7071 }
            }
        }
        c[0] = l;
        c[1] = r;
    }
}

/// Sound that is on its way to the speakers. Options come and go without a click or a lost sample.
pub struct Live {
    rate: u32,
    at: Vec<Place>,
    constant: bool,
    current: Option<Shaper>, before: Option<Shaper>,
    faded: usize,
    skip: usize,
    past: Vec<f32>,                                 // the last twentieth of a second, as it came
    old: Vec<f32>,
}
impl Live {
    /// - `constant`: as many frames have to come out as went in, so it always runs, a little late.
    pub fn new(sample_rate: u32, at: &[Place], constant: bool) -> Live {
        let mut live = Live { rate: sample_rate, at: at.to_vec(), constant, current: None, before: None, faded: 0, skip: 0, past: vec![], old: vec![] };
        live.reset();
        live
    }
    pub fn fits(&self, sample_rate: u32, at: &[Place]) -> bool { self.rate == sample_rate && self.at == at }
    fn most(&self) -> usize { (self.rate as usize / 20).max(Shaper::behind(self.rate)) * self.at.len() }
    fn fresh(&self, look: Look) -> Shaper {
        let mut s = Shaper::new(look, self.rate, &self.at);
        if let Some(current) = &self.current { s.learn(current) }
        s.run(&self.past, &mut vec![]);
        s
    }
    fn remember(&mut self, x: &[f32]) {
        let most = self.most();
        if x.len() >= most { self.past.clear(); self.past.extend_from_slice(&x[x.len() - most..]); return }
        let over = (self.past.len() + x.len()).saturating_sub(most);
        self.past.drain(..over);
        self.past.extend_from_slice(x);
    }
    /// What was learned about the film goes on with another one of these.
    pub fn learn(&mut self, o: &Live) {
        let Some(theirs) = &o.current else { return };
        let mut known = Shaper::new(theirs.look, self.rate, &self.at);
        known.learn(theirs);
        self.current = Some(known);
    }
    /// After a jump.
    pub fn reset(&mut self) {
        let mut known = self.current.take().map(|current| { let mut known = Shaper::new(current.look, self.rate, &self.at); known.learn(&current); known });
        self.before = None;
        self.faded = 0;
        self.skip = 0;
        self.past.clear();
        self.past.resize(self.most(), 0.0);
        if self.constant && known.is_none() { known = Some(Shaper::new(Look::default(), self.rate, &self.at)) }
        self.current = known;
    }
    pub fn channels(&self) -> usize { self.current.as_ref().map_or(self.at.len(), |current| current.channels()) }
    /// `None` when it can go on as it came. Else `out` holds what to play, which begins this many frames after `x` did.
    pub fn feed(&mut self, x: &[f32], wanted: Look, out: &mut Vec<f32>) -> Option<isize> {
        out.clear();
        let mut wanted = wanted;
        if self.constant { wanted.stereo = false }
        // There is nothing to mix down.
        if self.at.len() <= 2 { wanted.stereo = false }
        let (wide, behind) = (self.at.len().max(1), Shaper::behind(self.rate));
        let frames = x.len() / wide;
        match self.current.take() {
            None if !wanted.any() => { self.remember(x); return None }
            None => {
                let current = self.fresh(wanted);
                self.skip = behind;
                if current.channels() == self.at.len() { self.before = Some(self.fresh(Look::default())); self.faded = 0 }
                self.current = Some(current);
            }
            Some(mut current) if current.look != wanted => {
                if wanted.any() && current.look.same_but(&wanted) { current.set_boost(wanted.boost); self.current = Some(current) }
                else if self.before.is_none() {
                    self.current = Some(current);
                    let next = self.fresh(wanted);
                    if next.channels() == self.channels() { self.before = self.current.take(); self.faded = 0 }
                    self.current = Some(next);
                } else { self.current = Some(current) }     // once this change is through
            }
            current => self.current = current,
        }
        let Some(current) = &mut self.current else { return None };
        let mut begins = -(behind as isize);
        current.run(x, out);
        let (mixed, quiet) = (current.channels(), !current.look.any());
        if let Some(before) = &mut self.before {
            self.old.clear();
            before.run(x, &mut self.old);
            let over = self.rate as usize / 30;
            // The first ones are dropped below. What is heard begins with the old, or there would be a small step.
            for (new, old) in out.chunks_exact_mut(mixed).zip(self.old.chunks_exact(mixed)).skip(self.skip) {
                if self.faded >= over { break }
                let a = self.faded as f32 / over as f32;
                for (new, old) in new.iter_mut().zip(old) { *new = old * (1.0 - a) + *new * a }
                self.faded += 1;
            }
            if self.faded >= over { self.before = None }
        }
        self.remember(x);
        if self.skip > 0 {
            let gone = self.skip.min(frames);
            out.drain(..gone * mixed);
            self.skip -= gone;
            begins += gone as isize;
        }
        if !self.constant && self.before.is_none() && quiet {
            // What is still on its way through comes straight from the source.
            let left = (behind - self.skip) * self.at.len();
            out.extend_from_slice(&self.past[self.past.len() - left..]);
            self.current = None;
            self.skip = 0;
        }
        Some(begins)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48000;
    fn tone(f: f64, loud: f64, seconds: f64, wide: usize) -> Vec<f32> {
        (0..(seconds * RATE as f64) as usize).flat_map(|i| std::iter::repeat_n(((2.0 * PI * f * i as f64 / RATE as f64).sin() * loud) as f32, wide)).collect()
    }
    fn run(look: Look, at: &[Place], x: &[f32]) -> Vec<f32> {
        let (mut shaper, mut out) = (Shaper::new(look, RATE, at), vec![]);
        for part in x.chunks(at.len() * 1000) { shaper.run(part, &mut out) }
        out
    }
    fn loud(x: &[f32]) -> f64 { 10.0 * (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).log10() }
    fn end(x: &[f32]) -> &[f32] { &x[x.len() * 3 / 4..] }

    #[test]
    fn the_meter_says_what_the_standard_says() {
        // EBU Tech 3341: a tone of 1000 Hz at -23 dB in both is -23 LUFS.
        let mut shaper = Shaper::new(Look { level: true, ..Look::default() }, RATE, &[Place::Left, Place::Right]);
        shaper.run(&tone(1000.0, 10f64.powf(-23.0 / 20.0), 20.0, 2), &mut vec![]);
        assert!((shaper.loudness() + 23.0).abs() < 0.1, "{}", shaper.loudness());
    }
    #[test]
    fn films_get_about_as_loud_as_each_other() {
        let ends: Vec<f64> = [-30.0, -20.0, -12.0]
            .iter()
            .map(|db| loud(end(&run(Look { level: true, ..Look::default() }, &[Place::Left, Place::Right], &tone(1000.0, 10f64.powf(db / 20.0), 90.0, 2)))))
            .collect();
        // By 9 dB up and 12 down at most.
        assert!((ends[1] - ends[2]).abs() < 0.3 && ends[1] - ends[0] < 1.3, "{ends:?}");
    }
    #[test]
    fn nights_are_closer_together() {
        let look = Look { night: true, ..Look::default() };
        let at = [Place::Left, Place::Right];
        let (soft, hard) = (loud(end(&run(look, &at, &tone(1000.0, 0.01, 4.0, 2)))), loud(end(&run(look, &at, &tone(1000.0, 0.5, 4.0, 2)))));
        // They were 34 dB apart.
        assert!(hard - soft < 20.0 && hard > soft, "{soft} {hard}");
    }
    #[test]
    fn voices_come_forward() {
        let at = places(6);
        let x = tone(2000.0, 0.1, 2.0, 6);
        let out = run(Look { voices: true, ..Look::default() }, &at, &x);
        let of = |k: usize| loud(&end(&out).iter().skip(k).step_by(6).copied().collect::<Vec<_>>());
        assert!(of(2) - of(0) > 5.0, "{} {}", of(2), of(0));
        // In stereo it is what both sides have in common.
        let out = run(Look { voices: true, ..Look::default() }, &[Place::Left, Place::Right], &tone(2000.0, 0.1, 2.0, 2));
        assert!(loud(end(&out)) > loud(&tone(2000.0, 0.1, 1.0, 2)) + 3.0);
    }
    #[test]
    fn surround_fits_into_two_with_its_bass() {
        let mut x = vec![0f32; 48000 * 6];
        for (i, v) in tone(50.0, 0.3, 1.0, 1).iter().enumerate() { x[i * 6 + 3] = *v }
        let out = run(Look { stereo: true, ..Look::default() }, &places(6), &x);
        assert_eq!(out.len(), 96000);
        assert!((loud(end(&out)) - loud(&tone(50.0, 0.3 * 0.7071, 1.0, 1))).abs() < 0.2);
    }
    #[test]
    fn nothing_goes_over_the_ceiling_and_soft_sound_stays_as_it_is() {
        let look = Look { boost: 2.0, ..Look::default() };
        for f in [100.0, 997.0, 11999.0] {
            let most = run(look, &[Place::Left, Place::Right], &tone(f, 0.99, 1.0, 2)).iter().fold(0f32, |most, v| most.max(v.abs()));
            assert!((0.8..=0.8915).contains(&most), "{f} {most}")
        }
        let (x, out) = (tone(997.0, 0.2, 1.0, 1), run(look, &[Place::Centre], &tone(997.0, 0.2, 1.0, 1)));
        let late = Shaper::behind(RATE);
        for i in 2000..40000 { assert!((out[i + late] - 2.0 * x[i]).abs() < 1e-4) }
    }
    #[test]
    fn options_come_and_go_without_a_lost_sample() {
        let (at, x) = ([Place::Left, Place::Right], tone(440.0, 0.3, 4.0, 2));
        let (mut live, mut all, mut made) = (Live::new(RATE, &at, false), vec![], vec![]);
        for (i, part) in x.chunks(2000).enumerate() {
            let look = match i {
                0..40 => Look::default(),
                40..80 => Look { bass: true, ..Look::default() },
                80..120 => Look { boost: 1.5, ..Look::default() },
                _ => Look::default(),
            };
            if live.feed(part, look, &mut made).is_some() { all.extend_from_slice(&made) } else { all.extend_from_slice(part) }
        }
        assert_eq!(all.len(), x.len());
        assert_eq!(all[all.len() - 10000..], x[x.len() - 10000..]);
    }
}
