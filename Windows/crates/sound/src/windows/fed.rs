//! The two ways out where the device says when it wants something, a hundred or twenty times a second: spatial sound and a receiver. A thread of its own gives
//! it what lies in the [`Ring`], or silence if there is nothing. That thread never allocates, locks or logs, and no other program goes before it.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::time::Instant;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{AUDCLNT_E_DEVICE_INVALIDATED, IAudioClock};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject};
use windows::core::{Error, HRESULT, Result, w};

use super::{counter_now, join_apartment, moment, prefer_this_thread};
use crate::output::{Format, Way};
use crate::ring::{Pair, Ring};

/// An event of Windows', closed when nobody has it any more.
pub(super) struct Event(HANDLE);
// SAFETY: any thread may set an event and wait for it.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Event {
    pub fn new() -> Result<Event> { Ok(Event(unsafe { CreateEventW(None, false, false, None)? })) }
    pub fn handle(&self) -> HANDLE { self.0 }
    fn set(&self) { _ = unsafe { SetEvent(self.0) }; }
    fn wait(&self, milliseconds: u32) -> bool { unsafe { WaitForSingleObject(self.0, milliseconds) == WAIT_OBJECT_0 } }
}
impl Drop for Event { fn drop(&mut self) { _ = unsafe { CloseHandle(self.0) }; } }

/// One way out, as its thread sees it.
pub(super) trait Drive: Send {
    /// Returns how many frames of silence it had to give first.
    fn start(&mut self) -> Result<usize>;
    fn stop(&mut self) -> Result<()>;
    /// The device wants the next piece. Returns how many frames it took, sound and silence together.
    fn turn(&mut self, source: &mut Source) -> Result<usize>;
    /// Whether it goes on with silence while it is paused, and for how many turns, after which the device is given back.
    fn turns_in_pause(&self) -> Option<u32> { None }
    fn clock(&self) -> Option<(&IAudioClock, f64)>;
    /// The device says when it wants something with this.
    fn event(&self) -> HANDLE;
}

/// What both threads see.
struct Desk {
    ring: Ring, wide: usize, rate: f64,
    order: AtomicU32, called: Event, done: Event, volume: AtomicU32,
    /// Frames of the ring that were heard since the last time it was cleared, and when that was.
    place: Pair, fault: AtomicI32,
}
const PLAY: u32 = 1;
const PAUSE: u32 = 2;
const CLEAR: u32 = 3;
const QUIT: u32 = 4;

/// Where a turn gets its sound from.
pub(super) struct Source { desk: Arc<Desk>, gain: f32, aim: f32, step: f32, /// Frames that the last turn took from the ring.
    took: usize }
impl Source {
    /// The next `frames` at most, each with how loud it is. Returns how many there were. What is missing is silence.
    #[inline(always)]
    pub fn frames(&mut self, frames: usize, mut put: impl FnMut(usize, &[f32], f32)) -> usize {
        if self.gain == 0.0 && self.aim == 0.0 { return 0 }
        let wide = self.desk.wide;
        let volume = f32::from_bits(self.desk.volume.load(Ordering::Relaxed));
        let (a, b) = self.desk.ring.next(frames * wide);
        let mut count = 0;
        for frame in a.chunks_exact(wide).chain(b.chunks_exact(wide)) {
            let aim = self.aim * volume;
            self.gain += (aim - self.gain).clamp(-self.step, self.step);
            put(count, frame, self.gain);
            count += 1;
            if self.gain == 0.0 && self.aim == 0.0 { break }
        }
        self.took = count;
        count
    }
    /// The same for a receiver's bits: as they are, or not at all.
    pub fn bits(&mut self, frames: usize, mut put: impl FnMut(usize, &[f32])) -> (usize, bool) {
        if self.aim == 0.0 { self.gain = 0.0; return (0, false) }
        let wide = self.desk.wide;
        let (a, b) = self.desk.ring.next(frames * wide);
        for (i, frame) in a.chunks_exact(wide).chain(b.chunks_exact(wide)).enumerate() { put(i, frame) }
        self.took = (a.len() + b.len()) / wide;
        (self.took, f32::from_bits(self.desk.volume.load(Ordering::Relaxed)) > 0.0)
    }
}

pub(super) struct Fed { desk: Arc<Desk>, format: Format }
impl Fed {
    pub fn new(drive: impl Drive + 'static, mut format: Format) -> Result<Fed> {
        let wide = format.places.len();
        let frames = ((format.most + 0.05) * format.rate as f64) as usize;
        let desk = Arc::new(Desk {
            ring: Ring::new(frames, wide),
            wide,
            rate: format.rate as f64,
            order: AtomicU32::new(0),
            called: Event::new()?,
            done: Event::new()?,
            volume: AtomicU32::new(1f32.to_bits()),
            place: Pair::default(),
            fault: AtomicI32::new(0),
        });
        format.most = format.most.max(format.least);
        let theirs = desk.clone();
        std::thread::Builder::new()
            .name("sound device".into())
            .spawn(move || work(drive, theirs))
            .map_err(|_| Error::from(HRESULT(windows::Win32::Foundation::E_OUTOFMEMORY.0)))?;
        Ok(Fed { desk, format })
    }
    pub fn format(&self) -> Format { self.format.clone() }
    pub fn way(&self) -> Way { self.format.way }
    fn check(&self) -> Result<()> { match self.desk.fault.load(Ordering::Acquire) { 0 => Ok(()), code => Err(HRESULT(code).into()) } }
    fn order(&self, what: u32) -> Result<()> {
        self.check()?;
        self.desk.done.wait(0);
        self.desk.order.store(what, Ordering::Release);
        self.desk.called.set();
        // It is done after the fade, which takes two turns of the device at most.
        if !self.desk.done.wait(500) { self.check()?; return Err(AUDCLNT_E_DEVICE_INVALIDATED.into()) }
        self.check()
    }
    pub fn start(&self) -> Result<()> { self.order(PLAY) }
    pub fn pause(&self) -> Result<()> { self.order(PAUSE) }
    pub fn clear(&self) -> Result<()> { self.order(CLEAR) }
    pub fn set_volume(&self, volume: f32) { self.desk.volume.store(volume.to_bits(), Ordering::Relaxed) }
    pub fn write(&self, samples: &[f32]) -> Result<()> { self.check()?; self.desk.ring.write(samples); Ok(()) }
    pub fn queued(&self) -> Result<usize> { self.check()?; Ok(self.desk.ring.len() / self.desk.wide) }
    pub fn heard(&self) -> Result<(f64, Instant)> {
        self.check()?;
        let (frames, counter) = self.desk.place.get();
        Ok((f64::from_bits(frames), if counter == 0 { Instant::now() } else { moment(counter) }))
    }
}
impl Drop for Fed {
    fn drop(&mut self) {
        if self.check().is_err() { return }
        // The next device may be the same one, which has to be free then.
        self.desk.done.wait(0);
        self.desk.order.store(QUIT, Ordering::Release);
        self.desk.called.set();
        self.desk.done.wait(300);
    }
}

/// What lay where: so many frames of the ring, from that one on, went to the device as its frames from there on.
#[derive(Clone, Copy, Default)]
struct Part { device: u64, ring: u64, count: u64 }

fn work(mut drive: impl Drive, desk: Arc<Desk>) {
    join_apartment();
    prefer_this_thread(w!("Pro Audio"));
    let result = run(&mut drive, &desk);
    _ = drive.stop();
    drop(drive);
    desk.fault.store(match result { Ok(()) => AUDCLNT_E_DEVICE_INVALIDATED.0, Err(error) => error.code().0 }, Ordering::Release);
    desk.done.set();
}
fn run(drive: &mut impl Drive, desk: &Arc<Desk>) -> Result<()> {
    let mut source = Source { desk: desk.clone(), gain: 0.0, aim: 0.0, step: (1.0 / (0.005 * desk.rate)) as f32, took: 0 };
    let (mut runs, mut waits_for, mut silent_turns, mut late) = (false, 0, 0u32, 0);
    let (mut parts, mut next_part) = ([Part::default(); 16], 0);
    // Frames that the device got, and where in the ring the film began.
    let (mut given, mut origin) = (0u64, 0u64);
    let handles = [desk.called.handle(), drive.event()];
    loop {
        // SAFETY: both events live as long as the two that have them.
        let woken = unsafe { WaitForMultipleObjects(&handles, false, if runs { 200 } else { INFINITE }) };
        if woken == WAIT_TIMEOUT {
            // A busy computer may be late once. A device that is gone never comes.
            late += 1;
            if late > 3 { return Err(AUDCLNT_E_DEVICE_INVALIDATED.into()) }
            continue;
        }
        if woken == WAIT_OBJECT_0 {
            match desk.order.swap(0, Ordering::AcqRel) {
                0 => {}
                PLAY => {
                    (source.aim, waits_for, silent_turns) = (1.0, 0, 0);
                    if !runs { given += drive.start()? as u64; (runs, late) = (true, 0) }
                    desk.done.set();
                }
                order => { source.aim = 0.0; (waits_for, silent_turns) = (order, 0) }
            }
            if waits_for == 0 || runs { continue }
        } else {
            late = 0;
            source.took = 0;
            let from = (desk.ring.read() - origin) / desk.wide as u64;
            let count = drive.turn(&mut source)?;
            desk.ring.release(source.took * desk.wide);
            parts[next_part] = Part { device: given, ring: from, count: source.took as u64 };
            next_part = (next_part + 1) % parts.len();
            given += count as u64;
            let (place, counter) = match drive.clock() {
                Some((clock, per_second)) => {
                    let (mut place, mut counter) = (0, 0);
                    // SAFETY: it writes two numbers.
                    unsafe { clock.GetPosition(&mut place, Some(&mut counter))? };
                    (place as f64 / per_second * desk.rate, counter)
                }
                // Windows plays what it gets two turns later.
                None => (given as f64 - 2.0 * count as f64, counter_now()),
            };
            // The part that is heard now, or the last one before it.
            let mut heard = None;
            for part in &parts {
                if part.count > 0 && part.device as f64 <= place && heard.is_none_or(|best: &Part| part.device > best.device) {
                    heard = Some(part)
                }
            }
            if let Some(part) = heard {
                let inside = (place - part.device as f64).min(part.count as f64);
                // In the silence behind it time passes, but not the film.
                desk.place.set((part.ring as f64 + inside).to_bits(), counter);
            }
            if source.aim != 0.0 || source.gain != 0.0 { continue }
            silent_turns += 1;
            // The last of the fade is with the device still.
            if silent_turns < 3 && waits_for != 0 { continue }
        }
        // It is silent.
        match waits_for {
            0 => {}
            QUIT => { _ = drive.stop(); return Ok(()) }
            order => {
                if order == CLEAR {
                    desk.ring.release(desk.ring.len());
                    origin = desk.ring.read();
                    parts = [Part::default(); 16];
                    desk.place.set(0, 0);
                }
                waits_for = 0;
                if runs && drive.turns_in_pause().is_none() { drive.stop()?; runs = false }
                desk.done.set();
            }
        }
        if let Some(most) = drive.turns_in_pause() && runs && source.aim == 0.0 && silent_turns > most { return Ok(()) }
    }
}
