//! Listens for voices, so that subtitles can be put where people talk. It keeps how loud their part of the sound was, fifty times a second, and what a neural
//! network says to each moment: whether somebody speaks. What comes of it is in the app's `speech.rs`. A port of `Engine/Apple/SoundEar.h`.

use std::sync::{Mutex, OnceLock};

use pplay_reel::{Block, Seconds, held};

use crate::shape::{self, Filter, Place};
use crate::speech_net::{CHUNK, RATE, SpeechNet, State, Thinner};

/// Moments a second.
pub const PACE: i64 = 50;
/// No film is longer.
const MOST: i64 = 12 * 3600 * PACE;

/// For each moment of the film how loud it was in decibels, and how likely it is that somebody spoke, from 0 to 1. Both are NaN where nothing was heard yet.
/// Safe from any thread.
#[derive(Default)]
pub struct Memory(Mutex<(Vec<f32>, Vec<f32>)>);
impl Memory {
    pub fn new() -> Memory { Memory::default() }
    fn put(to: &mut Vec<f32>, from: i64, end: i64, value: f32) {
        let (from, end) = (from.max(0), end.min(MOST));
        if from >= end { return }
        if end as usize > to.len() { to.resize(end as usize, f32::NAN) }
        to[from as usize..end as usize].fill(value);
    }
    pub(crate) fn hears(&self, moment: i64, level: f32) { Memory::put(&mut held(&self.0).0, moment, moment + 1, level) }
    pub(crate) fn speaks(&self, from: i64, end: i64, likely: f32) { Memory::put(&mut held(&self.0).1, from, end, likely) }
    /// Decibels, fifty for each second of the film.
    pub fn levels(&self) -> Vec<f32> { held(&self.0).0.clone() }
    /// The same moments: how likely the network thinks it that somebody spoke. Empty without the network.
    pub fn voices(&self) -> Vec<f32> { held(&self.0).1.clone() }
}

/// The network, from the app's own files. Without it only the loudness is known.
fn the_net() -> Option<&'static SpeechNet> {
    static NET: OnceLock<Option<SpeechNet>> = OnceLock::new();
    NET.get_or_init(|| pplay_base::places::resource("Speech.bin").and_then(|data| SpeechNet::made(&data))).as_ref()
}

/// Hands the network one channel in the pieces that it wants, and keeps what it says.
struct Listener {
    net: &'static SpeechNet,
    state: State,
    thin: Thinner,
    chunk: [f32; CHUNK],
    full: usize,
    starts: f64, next: f64,                         // where in the film the chunk begins, and where the next sound should
    rate: f64,
    one: Vec<f32>,
}
impl Listener {
    fn new(rate: u32) -> Option<Listener> {
        Some(Listener {
            net: the_net()?,
            state: State::default(),
            thin: Thinner::new(rate),
            chunk: [0.0; CHUNK],
            full: 0,
            starts: 0.0,
            next: -1e9,
            rate: rate as f64,
            one: vec![],
        })
    }
    fn forget(&mut self, at: f64) { self.state = State::default(); self.thin.reset(); self.full = 0; self.starts = at; self.next = at }
    fn done(&mut self, at: f64, lasts: f64, memory: &Memory) {
        if self.one.is_empty() { return }
        if (at - self.next).abs() > 0.05 { self.forget(at) }
        // How much of the film passes in one of the network's samples. It may play faster than it was made.
        let step = lasts * self.rate / self.one.len() as f64 / RATE as f64;
        let (net, state, chunk, full, starts) = (self.net, &mut self.state, &mut self.chunk, &mut self.full, &mut self.starts);
        self.thin.add(&self.one, |v| {
            chunk[*full] = v;
            *full += 1;
            if *full < CHUNK { return }
            let ends = *starts + CHUNK as f64 * step;
            memory.speaks((*starts * PACE as f64 - 0.5).ceil() as i64, (ends * PACE as f64 - 0.5).ceil() as i64, net.hear(chunk, state));
            *starts = ends;
            *full = 0;
        });
        self.next = at + lasts;
        // Said anew each time, so that small differences don't add up.
        self.starts = self.next - self.thin.inside() as f64 * lasts / self.one.len() as f64 - self.full as f64 * step;
    }
}

/// One sound track as it goes by. It may jump.
pub struct Ear {
    rate: u32,
    places: Vec<Place>,
    parts: Vec<f64>,                                // of each channel
    low: Filter, high: Filter,
    lows: shape::State, highs: shape::State,
    sum: f64, count: i64, moment: i64,
    listener: Option<Listener>,
}
impl Ear {
    pub fn new(rate: u32, places: &[Place]) -> Ear {
        let (centre, front) = (places.contains(&Place::Centre), places.iter().any(|p| matches!(p, Place::Left | Place::Right)));
        // Voices are in the middle. Some films have them left and right too, or only there.
        let parts = places
            .iter()
            .map(|p| match p {
                Place::Centre => 1.0,
                Place::Left | Place::Right => {
                    if centre {
                        0.35
                    } else {
                        0.5
                    }
                }
                _ => {
                    if centre || front {
                        0.0
                    } else {
                        1.0 / places.len() as f64
                    }
                }
            })
            .collect();
        Ear {
            rate,
            places: places.to_vec(),
            parts,
            low: Filter::low_pass(rate as f64, 2500.0),
            high: Filter::high_pass(rate as f64, 500.0),
            lows: Default::default(),
            highs: Default::default(),
            sum: 0.0,
            count: 0,
            moment: -1,
            listener: Listener::new(rate),
        }
    }
    /// For the track that this is a piece of.
    pub fn of(block: &Block) -> Ear {
        Ear::new(block.rate, &block.places.iter().map(|&p| p.into()).collect::<Vec<Place>>())
    }
    pub fn fits(&self, block: &Block) -> bool {
        self.rate == block.rate && self.places.len() == block.places.len() && self.places.iter().zip(block.places.iter()).all(|(a, b)| *a == (*b).into())
    }
    /// Hears a piece of the film where it belongs, as long before it is played as the caller likes.
    pub fn take(&mut self, block: &Block, memory: &Memory) { self.hear(&block.samples, block.at, block.length(), memory) }
    /// - `at`: where the first sample is in the film, in seconds.
    /// - `lasts`: how much of the film all of them are.
    pub fn hear(&mut self, samples: &[f32], at: Seconds, lasts: Seconds, memory: &Memory) {
        let wide = self.parts.len().max(1);
        let frames = samples.len() / wide;
        if frames == 0 || lasts.is_nan() || lasts <= 0.0 || !at.is_finite() { return }
        let (step, begin) = (lasts * PACE as f64 / frames as f64, at * PACE as f64);
        let enough = (0.8 / step) as i64;
        if let Some(listener) = &mut self.listener { listener.one.clear(); listener.one.reserve(frames) }
        for (i, frame) in samples.chunks_exact(wide).enumerate() {
            let now = (begin + i as f64 * step).floor() as i64;
            if now != self.moment {
                if self.count > enough { memory.hears(self.moment, (10.0 * (self.sum / self.count as f64 + 1e-8).log10()) as f32) }
                self.moment = now;
                self.sum = 0.0;
                self.count = 0;
            }
            let voice: f64 = self.parts.iter().zip(frame).map(|(part, v)| if *part != 0.0 { part * *v as f64 } else { 0.0 }).sum();
            let heard = self.high.run(&mut self.highs, voice);
            let heard = self.low.run(&mut self.lows, heard);
            self.sum += heard * heard;
            self.count += 1;
            if let Some(listener) = &mut self.listener { listener.one.push((voice * 0.7) as f32) }
        }
        if let Some(listener) = &mut self.listener { listener.done(at, lasts, memory) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// A film of the Swift app's tests as a decoder gives it. `None` where there is no FFmpeg.
    fn film(name: &str, rate: u32) -> Option<Vec<f32>> {
        let path = format!("{}/../../../Tests/Films/{name}", env!("CARGO_MANIFEST_DIR"));
        let out = std::process::Command::new("/usr/bin/ffmpeg")
            .args(["-v", "error", "-i", &path, "-ac", "2", "-ar", &rate.to_string(), "-f", "f32le", "-"])
            .env_remove("LD_LIBRARY_PATH")
            .output()
            .ok()?;
        Some(out.stdout.as_chunks::<4>().0.iter().map(|v| f32::from_le_bytes(*v)).collect()).filter(|x: &Vec<f32>| !x.is_empty())
    }
    fn heard(x: &[f32], rate: u32) -> Memory {
        let (memory, mut ear) = (Memory::new(), Ear::new(rate, &[Place::Left, Place::Right]));
        for (i, part) in x.chunks(2048).enumerate() { ear.hear(part, i as f64 * 1024.0 / rate as f64, part.len() as f64 / 2.0 / rate as f64, &memory) }
        memory
    }
    fn most(x: &[f32], from: f64, to: f64) -> f32 {
        x[(from * 50.0) as usize..(to * 50.0) as usize].iter().filter(|v| !v.is_nan()).fold(f32::MIN, |a, b| a.max(*b))
    }

    #[test]
    fn the_network_knows_a_voice() {
        for rate in [48000, 44100] {
            let Some(x) = film("voice.mkv", rate) else { return };
            let memory = heard(&x, rate);
            let (levels, voices) = (memory.levels(), memory.voices());
            // The network answers 31 times a second, so the last moments can still wait for it.
            assert!((0..=3).contains(&(levels.len() as i64 - voices.len() as i64)), "{} {}", levels.len(), voices.len());
            let parts = [most(&voices, 0.5, 3.0), most(&voices, 5.2, 8.0), most(&voices, 3.5, 4.5), most(&voices, 8.5, 9.5)];
            assert!(parts[0] < 0.4 && parts[1] < 0.4 && parts[2] > 0.9 && parts[3] > 0.9, "{rate}: {parts:?}");
        }
    }
    #[test]
    fn a_rumble_is_no_voice() {
        // Someone talks from 3 to 5, from 8 to 10 and from 30 to 32 seconds, over a rumble.
        let Some(x) = film("talk.mkv", 48000) else { return };
        let levels = heard(&x, 48000).levels();
        for (from, to) in [(3.2, 4.8), (8.2, 9.8), (30.2, 31.8)] { assert!(most(&levels, from, to) > most(&levels, 5.5, 7.5) + 15.0, "{from}") }
    }
    /// `whatGoesToTheOutput`, without the output: a second of a tone at double speed is two of the film.
    #[test]
    fn it_is_where_it_belongs_in_the_film() {
        let (memory, mut ear) = (Memory::new(), Ear::new(48000, &[Place::Left, Place::Right]));
        for i in 0..50 {
            let x: Vec<f32> = (0..960).flat_map(|n| [(TAU * 1000.0 * (i * 960 + n) as f32 / 48000.0).sin() * 0.5; 2]).collect();
            ear.hear(&x, 100.0 + i as f64 * 0.04, 0.04, &memory);
        }
        let levels = memory.levels();
        assert!((levels.len() as i64 - 5100).abs() <= 1, "{}", levels.len());
        assert!(levels[..4999].iter().all(|v| v.is_nan()) && levels[5005..5095].iter().all(|v| *v > -25.0));
        // Nonsense is left alone.
        ear.hear(&[0.1; 20], f64::NAN, 0.1, &memory);
        ear.hear(&[0.1; 20], -5.0, 0.1, &memory);
        ear.hear(&[], 0.0, 0.0, &memory);
        assert!(memory.levels().len() - levels.len() <= 1);
    }
}
