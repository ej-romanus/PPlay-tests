//! Whether somebody speaks, told by a small neural network: Silero VAD 6.3, by the Silero Team, under the MIT License. It takes 32 thousandths of a second at
//! a time and remembers what was before. Its 240,000 numbers come from `App/Player/Tracks/Speech.bin`, which `scripts/models/speech.py` makes from the
//! original. Working it out takes a few thousandths of the time that the sound lasts. A port of `Engine/Apple/SpeechNet.h`.

use std::f64::consts::PI;

pub const RATE: u32 = 16000;
pub const CHUNK: usize = 512;
const BEFORE: usize = 64;
const SIZE: usize = 256;
const STEP: usize = 128;
const BANDS: usize = SIZE / 2 + 1;
const FRAMES: usize = 4;
const STATE: usize = 128;

/// A layer that looks at three moments of the one before. The numbers for one input lie side by side, because each input is added to all outputs at once,
/// which the compiler does several at a time.
struct Layer { into: usize, out: usize, step: usize, weights: Vec<f32>, bias: Vec<f32> }

pub struct SpeechNet {
    layers: [Layer; 4],
    into: Vec<f32>, back: Vec<f32>, gates: Vec<f32>, last: Vec<f32>,    // the memory, and what is made of it
    last_bias: f32,
    waves: Vec<f32>,                                                    // the sound's bands: cosine and sine of each, under a window
}

/// What it remembers of a track.
#[derive(Clone)]
pub struct State { h: [f32; STATE], c: [f32; STATE], before: [f32; BEFORE] }
impl Default for State { fn default() -> State { State { h: [0.0; STATE], c: [0.0; STATE], before: [0.0; BEFORE] } } }

fn half(h: u16) -> f32 {
    let (e, m) = ((h >> 10 & 31) as i32, (h & 1023) as f32);
    let v = if e != 0 { (1024.0 + m) * 2f32.powi(e - 25) } else { m * 2f32.powi(-24) };
    if h & 0x8000 != 0 { -v } else { v }
}
#[inline(always)]
fn add(to: &mut [f32], of: &[f32], times: f32) { for (to, of) in to.iter_mut().zip(of) { *to += of * times } }
fn squash(v: f32) -> f32 { 1.0 / (1.0 + (-v).exp()) }

impl SpeechNet {
    /// Nothing for anything but the file that belongs to this.
    pub fn made(data: &[u8]) -> Option<SpeechNet> {
        let shapes = [(BANDS, 128, 1), (128, 64, 2), (64, 64, 2), (64, 128, 1)];
        let count = shapes.iter().map(|(into, out, _)| 3 * into * out + out).sum::<usize>() + 2 * 4 * STATE * STATE + 4 * STATE + STATE + 1;
        if data.len() != 4 + 2 * count || !data.starts_with(b"SPN1") { return None }
        let mut numbers = data[4..].chunks_exact(2).map(|two| half(u16::from_le_bytes([two[0], two[1]])));
        let mut take = |many: usize| numbers.by_ref().take(many).collect::<Vec<f32>>();
        let layers = shapes.map(|(into, out, step)| Layer { into, out, step, weights: take(3 * into * out), bias: take(out) });
        let (into, back, gates, last) = (take(4 * STATE * STATE), take(4 * STATE * STATE), take(4 * STATE), take(STATE));
        let last_bias = take(1)[0];
        let mut waves = vec![0f32; 2 * BANDS * SIZE];
        for t in 0..SIZE {
            for k in 0..BANDS {
                let (window, turn) = (0.5 - 0.5 * (2.0 * PI * t as f64 / SIZE as f64).cos(), 2.0 * PI * ((k * t) % SIZE) as f64 / SIZE as f64);
                waves[t * 2 * BANDS + k] = (window * turn.cos()) as f32;
                waves[t * 2 * BANDS + BANDS + k] = (window * turn.sin()) as f32;
            }
        }
        Some(SpeechNet { layers, into, back, gates, last, last_bias, waves })
    }

    /// How likely it is, from 0 to 1, that somebody speaks at the end of these 512 samples.
    pub fn hear(&self, samples: &[f32; CHUNK], s: &mut State) -> f32 {
        const END: usize = BEFORE + CHUNK;
        let mut x = [0f32; END + BEFORE];
        x[..BEFORE].copy_from_slice(&s.before);
        for (x, v) in x[BEFORE..END].iter_mut().zip(samples) { *x = if v.is_finite() { *v } else { 0.0 } }
        for i in 0..BEFORE { x[END + i] = x[END - 2 - i] }
        s.before.copy_from_slice(&x[CHUNK..CHUNK + BEFORE]);
        let (mut from, mut to) = ([0f32; FRAMES * BANDS], [0f32; FRAMES * 128]);
        for f in 0..FRAMES {
            let mut parts = [0f32; 2 * BANDS];
            for t in 0..SIZE { add(&mut parts, &self.waves[t * 2 * BANDS..][..2 * BANDS], x[f * STEP + t]) }
            for k in 0..BANDS { from[f * BANDS + k] = (parts[k] * parts[k] + parts[BANDS + k] * parts[BANDS + k]).sqrt() }
        }
        let mut frames = FRAMES;
        for l in &self.layers {
            let made = (frames - 1) / l.step + 1;
            for f in 0..made {
                let out = &mut to[f * l.out..][..l.out];
                out.copy_from_slice(&l.bias);
                for k in 0..3 {
                    let Some(at) = (f * l.step + k).checked_sub(1).filter(|at| *at < frames) else { continue };
                    for i in 0..l.into {
                        let v = from[at * l.into + i];
                        if v != 0.0 { add(out, &l.weights[(k * l.into + i) * l.out..][..l.out], v) }
                    }
                }
                for v in out { *v = v.max(0.0) }
            }
            frames = made;
            from[..frames * l.out].copy_from_slice(&to[..frames * l.out]);
        }
        let mut g = [0f32; 4 * STATE];
        g.copy_from_slice(&self.gates);
        for i in 0..STATE {
            add(&mut g, &self.into[i * 4 * STATE..][..4 * STATE], from[i]);
            add(&mut g, &self.back[i * 4 * STATE..][..4 * STATE], s.h[i]);
        }
        let mut sum = self.last_bias;
        for i in 0..STATE {
            s.c[i] = squash(g[STATE + i]) * s.c[i] + squash(g[i]) * g[2 * STATE + i].tanh();
            s.h[i] = squash(g[3 * STATE + i]) * s.c[i].tanh();
            sum += s.h[i].max(0.0) * self.last[i];
        }
        squash(sum)
    }
}

/// Brings one channel of any rate to 16,000 samples a second, a few at a time. What is above 8 kHz goes.
pub struct Thinner {
    up: usize,
    down: usize,
    taps: usize,
    table: Vec<f32>, /* for each place between two samples */
    held: Vec<f32>,
    place: usize, /* of the next one, in parts of a sample, from held[0] */
}
impl Thinner {
    pub fn new(rate: u32) -> Thinner {
        let (mut a, mut b) = (rate.max(1), RATE);
        while b != 0 { (a, b) = (b, a % b) }
        let (up, down) = ((RATE / a) as usize, (rate.max(1) / a) as usize);
        let cut = (up as f64 / down as f64).min(1.0) * 0.94;
        let reach = 12.0 / cut;
        let taps = 2 * reach.ceil() as usize;
        let mut table = vec![0f32; up * taps];
        for (p, row) in table.chunks_exact_mut(taps).enumerate() {
            let mut sum = 0.0;
            for (i, to) in row.iter_mut().enumerate() {
                let x = i as f64 - (taps / 2) as f64 + 1.0 - p as f64 / up as f64;
                let w = if x.abs() < reach { 0.5 + 0.5 * (PI * x / reach).cos() } else { 0.0 };
                let v = w * if x.abs() < 1e-9 { cut } else { (PI * cut * x).sin() / (PI * x) };
                *to = v as f32;
                sum += v;
            }
            for v in row { *v /= sum as f32 }
        }
        let mut thin = Thinner { up, down, taps, table, held: vec![], place: 0 };
        thin.reset();
        thin
    }
    /// Silence before, so that the first to come out stands at the first that went in.
    pub fn reset(&mut self) { self.held.clear(); self.held.resize(self.taps / 2 - 1, 0.0); self.place = 0 }
    /// How many samples of those that went in haven't had their turn yet.
    pub fn inside(&self) -> i64 { self.held.len() as i64 - (self.taps / 2 - 1) as i64 - (self.place / self.up) as i64 }
    pub fn add(&mut self, samples: &[f32], mut give: impl FnMut(f32)) {
        self.held.extend_from_slice(samples);
        while self.place / self.up + self.taps <= self.held.len() {
            let (x, t) = (&self.held[self.place / self.up..][..self.taps], &self.table[self.place % self.up * self.taps..][..self.taps]);
            give(x.iter().zip(t).map(|(x, t)| x * t).sum());
            self.place += self.down;
        }
        let done = self.held.len().min(self.place / self.up);
        self.held.drain(..done);
        self.place -= done * self.up;
    }
}
