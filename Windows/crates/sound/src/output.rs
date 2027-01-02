//! What plays the sound. On Windows that is a device (`windows/`). Everywhere there is one that only counts.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pplay_reel::{Fault, Place, Seconds, held};

use crate::bursts::Bits;

/// What a device is wanted for. Another wish may need another way out: see [`Output::suits`].
#[derive(Clone, Debug, PartialEq)]
pub struct OutputWish {
    /// As the film has it.
    pub rate: u32, pub places: Arc<[Place]>,
    /// The film's own bits for a receiver, instead of sound.
    pub bits: Option<Bits>,
    /// Windows may spread stereo around the viewer, if it does that: [`crate::shape::Look::spatial`].
    pub spreads: bool,
}

/// What it comes out of. Each keeps its own settings: `SoundOutput` in the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Kind { #[default] Speakers, Bluetooth, Wired, Screen }

/// Which way it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Way { /// Nowhere: nobody hears it, and the film goes on.
    #[default] Counted, /// With all other programs' sound, mixed for the speakers that Windows knows of.
    Shared, /// To Windows' spatial sound, with what is overhead.
    Spatial, /// The film's own bits, to a receiver.
    Bits }

/// What the device takes.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Format {
    pub rate: u32, pub places: Arc<[Place]>,
    /// How much it has to have to begin with, and how much it holds, both in seconds.
    pub least: Seconds, pub most: Seconds,
    pub way: Way, pub kind: Kind,
    /// As Windows calls it. For the viewer, never for a log.
    pub name: String,
}

/// One thread has it, the one that fills it. Nothing of it waits longer than a fade takes, except `open`.
pub trait Output: Send {
    /// Opens what is best for that wish at this moment, and forgets whatever it was before. It is silent until [`Output::start`].
    fn open(&mut self, wish: &OutputWish) -> Result<Format, Fault>;
    /// Whether that wish can go on with what is open.
    fn suits(&mut self, wish: &OutputWish) -> bool;
    fn start(&mut self) -> Result<(), Fault>;
    /// Gets silent within a few milliseconds and stops. What is written stays for when it goes on.
    fn pause(&mut self) -> Result<(), Fault>;
    /// The same, but forgets what is written, and counts from 0 again.
    fn clear(&mut self) -> Result<(), Fault>;
    /// Gives the device back.
    fn close(&mut self);
    /// Whole frames, one place after the other. Never more than `most` allows.
    fn write(&mut self, samples: &[f32]) -> Result<(), Fault>;
    /// Frames that are written and haven't gone to the device yet.
    fn queued(&mut self) -> Result<usize, Fault>;
    /// How many frames were heard since the last [`Output::clear`], and when that was so.
    fn heard(&mut self) -> Result<(f64, Instant), Fault>;
    /// From 0 to 1, at once, with no click.
    fn set_volume(&mut self, volume: f32);
    /// Another device, or another format of it, is there. Whoever fills it asks after every wake.
    fn has_changed(&mut self) -> bool { false }
    /// `ring` may be called from any thread when something is new with the devices.
    fn watch(&mut self, ring: Arc<dyn Fn() + Send + Sync>) { _ = ring }
}

/// Plays nothing, but takes as long for it as a device. For films when there is no device, for tests, and for Linux.
pub struct Counting { inner: Arc<Mutex<Played>>, format: Format }

/// What a [`Counting`] did, and what it shall do wrong.
pub struct Played {
    /// Where time stands. `None` goes by the real one.
    pub now: Option<Instant>,
    /// Whether to keep what was heard, in `heard`.
    pub keeps: bool,
    /// What came out of it, as loud as it was, without the time in which it stood still.
    pub heard: Vec<f32>,
    /// What the next ones to open do. The last one stays.
    pub opens: VecDeque<Result<(u32, Arc<[Place]>), Fault>>,
    /// The device is gone.
    pub is_lost: bool,
    pub has_changed: bool,
    /// So much later than it goes to the device it is heard.
    pub latency: Seconds,
    /// How much faster the device's own clock is.
    pub drift: f64,
    pub opened: u32, pub started: u32, pub ran_dry: u32, pub clears: u32,
    queue: VecDeque<f32>,
    wide: usize, rate: f64, runs_since: Option<Instant>, given: u64, before: u64, volume: f32, gain: f32,
}
impl Default for Played {
    fn default() -> Played {
        Played {
            now: None,
            keeps: false,
            heard: vec![],
            opens: VecDeque::new(),
            is_lost: false,
            has_changed: false,
            latency: 0.0,
            drift: 0.0,
            opened: 0,
            started: 0,
            ran_dry: 0,
            clears: 0,
            queue: VecDeque::new(),
            wide: 2,
            rate: 48000.0,
            runs_since: None,
            given: 0,
            before: 0,
            volume: 1.0,
            gain: 0.0,
        }
    }
}
impl Played {
    /// With a time that only goes on when somebody says so.
    pub fn at(now: Instant, keeps: bool) -> Played { Played { now: Some(now), keeps, ..Played::default() } }
    fn time(&self) -> Instant { self.now.unwrap_or_else(Instant::now) }
    pub fn is_running(&self) -> bool { self.runs_since.is_some() }
    /// Plays what is due.
    pub(crate) fn go_on(&mut self) {
        let Some(since) = self.runs_since else { return };
        let now = self.time();
        let due = self.before + (now.saturating_duration_since(since).as_secs_f64() * self.rate * (1.0 + self.drift)) as u64;
        let there = (self.queue.len() / self.wide) as u64;
        let count = due.saturating_sub(self.given).min(there);
        self.play(count as usize, self.volume);
        // It stands still when nothing is left, and goes on from there.
        if self.given < due { if there > 0 || count > 0 { self.ran_dry += 1 } self.before = self.given; self.runs_since = Some(now) }
    }
    fn play(&mut self, count: usize, aim: f32) {
        let step = (1.0 / (0.005 * self.rate)) as f32;
        if self.keeps {
            for _ in 0..count {
                self.gain += (aim - self.gain).clamp(-step, step);
                for _ in 0..self.wide { if let Some(v) = self.queue.pop_front() { self.heard.push(v * self.gain) } }
            }
        } else { self.gain = aim; self.queue.drain(..(count * self.wide).min(self.queue.len())); }
        self.given += count as u64;
    }
    fn stop(&mut self) {
        self.go_on();
        if self.runs_since.take().is_some() { let fade = (self.rate * 0.005) as usize; self.play(fade.min(self.queue.len() / self.wide), 0.0); self.gain = 0.0 }
        self.before = self.given;
    }
}
impl Counting {
    pub fn new() -> Counting { Counting::with(Arc::default()) }
    pub fn with(inner: Arc<Mutex<Played>>) -> Counting { Counting { inner, format: Format::default() } }
    pub fn played(&self) -> Arc<Mutex<Played>> { self.inner.clone() }
    fn inner<R>(&self, work: impl FnOnce(&mut Played) -> R) -> Result<R, Fault> {
        let mut played = held(&self.inner);
        if played.is_lost { return Err(Fault::Lost) }
        Ok(work(&mut played))
    }
}
impl Default for Counting { fn default() -> Counting { Counting::new() } }
impl Output for Counting {
    fn open(&mut self, wish: &OutputWish) -> Result<Format, Fault> {
        let mut played = held(&self.inner);
        played.opened += 1;
        played.runs_since = None;
        let next = if played.opens.len() > 1 { played.opens.pop_front() } else { played.opens.front().cloned() };
        let (rate, places) = next.unwrap_or_else(|| Ok((wish.rate.clamp(8000, 384_000), wish.places.clone())))?;
        (played.is_lost, played.has_changed, played.wide, played.rate) = (false, false, places.len().max(1), rate as f64);
        played.queue.clear();
        (played.given, played.before, played.gain) = (0, 0, 0.0);
        self.format = Format { rate, places, least: 0.06, most: 0.25, way: Way::Counted, kind: Kind::Speakers, name: String::new() };
        Ok(self.format.clone())
    }
    fn suits(&mut self, wish: &OutputWish) -> bool {
        wish.bits.is_none() || wish.rate == self.format.rate && wish.places == self.format.places
    }
    fn start(&mut self) -> Result<(), Fault> {
        self.inner(|played| {
            if played.runs_since.is_none() {
                played.runs_since = Some(played.time());
                played.started += 1
            }
        })
    }
    fn pause(&mut self) -> Result<(), Fault> {
        self.inner(|played| played.stop())
    }
    fn clear(&mut self) -> Result<(), Fault> {
        self.inner(|played| {
            played.stop();
            played.queue.clear();
            (played.given, played.before) = (0, 0);
            played.clears += 1
        })
    }
    fn close(&mut self) {
        let mut played = held(&self.inner);
        played.stop();
        played.queue.clear()
    }
    fn write(&mut self, samples: &[f32]) -> Result<(), Fault> {
        self.inner(|played| {
            played.go_on();
            played.queue.extend(samples)
        })
    }
    fn queued(&mut self) -> Result<usize, Fault> {
        self.inner(|played| {
            played.go_on();
            played.queue.len() / played.wide
        })
    }
    fn heard(&mut self) -> Result<(f64, Instant), Fault> {
        self.inner(|played| { played.go_on(); ((played.given as f64 - played.latency * played.rate).max(0.0), played.time()) })
    }
    fn set_volume(&mut self, volume: f32) { _ = self.inner(|played| { played.go_on(); played.volume = volume }) }
    fn has_changed(&mut self) -> bool { held(&self.inner).has_changed }
}
impl Counting {
    /// Lets so much time pass, for tests.
    pub fn pass(inner: &Mutex<Played>, time: Duration) -> Instant {
        let mut played = held(inner);
        let now = played.time() + time;
        played.now = Some(now);
        now
    }
}
