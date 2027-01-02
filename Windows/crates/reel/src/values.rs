//! What the parts of the engine hand to each other.

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

/// A moment or a length of the film, in seconds. Films begin at 0, whatever their files say.
pub type Seconds = f64;

/// Counts jumps. What was read or made before the last one has a smaller number, and whoever gets it throws it away.
pub type Serial = u32;

// Faults

/// Why something of a film didn't work.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// It was closed. Nobody needs to hear of it.
    Stopped,
    /// The server can't prove who it is.
    UnknownServer(String),
    /// What the server said instead of the film, such as 404.
    Refused(u16),
    /// Nothing came for too long, or the connection broke and didn't come back.
    Silent,
    Offline,
    /// The file isn't a film, or is broken beyond what can be played.
    Unreadable(String),
    /// No decoder for it.
    Unknown(String),
    /// The graphics card or the sound device is another one now. Make it again and go on.
    Lost,
    Other(String),
}
impl fmt::Display for Fault {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result { write!(to, "{self:?}") }
}
impl std::error::Error for Fault {}

// Stopping

/// One switch for a film's whole life. Whoever waits for something waits for this too.
#[derive(Clone, Default)]
pub struct Stop(Arc<StopInner>);
#[derive(Default)]
struct StopInner { is_on: AtomicBool, serial: AtomicU32, woken: Mutex<Vec<Weak<dyn Wakes>>> }

/// Something that sleeps and has to look again.
pub trait Wakes: Send + Sync { fn wake(&self); }

impl Stop {
    pub fn new() -> Stop { Stop::default() }
    pub fn is_on(&self) -> bool { self.0.is_on.load(Ordering::Acquire) }
    pub fn turn_on(&self) { self.0.is_on.store(true, Ordering::Release); self.wake_all() }
    /// `Err(Fault::Stopped)` once it is on, for `?`.
    pub fn check(&self) -> Result<(), Fault> { if self.is_on() { Err(Fault::Stopped) } else { Ok(()) } }
    /// The jump that counts now.
    pub fn serial(&self) -> Serial { self.0.serial.load(Ordering::Acquire) }
    /// The film goes on somewhere else. Everything older doesn't count from here on.
    pub fn jumps(&self) -> Serial { let now = self.0.serial.fetch_add(1, Ordering::AcqRel) + 1; self.wake_all(); now }
    /// Wakes that whenever this is turned on or the film jumps.
    pub fn wakes(&self, who: &Arc<impl Wakes + 'static>) {
        let who: Arc<dyn Wakes> = who.clone();
        let mut all = held(&self.0.woken);
        all.retain(|one| one.strong_count() > 0);
        all.push(Arc::downgrade(&who));
    }
    fn wake_all(&self) { for one in held(&self.0.woken).clone() { if let Some(one) = one.upgrade() { one.wake() } } }
}

/// A lock that a panic elsewhere doesn't poison: a film goes on with what there is.
pub fn held<T: ?Sized>(what: &Mutex<T>) -> MutexGuard<'_, T> { what.lock().unwrap_or_else(PoisonError::into_inner) }

// Lanes

/// A queue from one thread to another that holds no more than so much. Whoever gives waits for room, whoever takes waits for something.
pub struct Lane<T>(Arc<LaneInner<T>>);
impl<T> Clone for Lane<T> { fn clone(&self) -> Self { Lane(self.0.clone()) } }

struct LaneInner<T> { queue: Mutex<Queue<T>>, changed: Condvar, most: usize, stop: Stop, size: fn(&T) -> usize }
struct Queue<T> { items: VecDeque<(Serial, T)>, size: usize, has_ended: Option<Serial>, is_nudged: bool }

/// What came out of a lane.
#[derive(Debug, PartialEq)]
pub enum Taken<T> { Item(T), /// Nothing more comes until the next jump.
    End, /// Nothing was there in time.
    Nothing }

impl<T: Send + 'static> Wakes for LaneInner<T> {
    fn wake(&self) { drop(held(&self.queue)); self.changed.notify_all() }
}

impl<T: Send + 'static> Lane<T> {
    /// - `most`: of what `size` counts, such as pieces or bytes. One item always fits into an empty lane.
    pub fn new(stop: &Stop, most: usize, size: fn(&T) -> usize) -> Lane<T> {
        let inner = Arc::new(LaneInner { queue: Mutex::new(Queue { items: VecDeque::new(), size: 0, has_ended: None, is_nudged: false }), changed: Condvar::new(), most, stop: stop.clone(), size });
        stop.wakes(&inner);
        Lane(inner)
    }
    pub fn of(stop: &Stop, most: usize) -> Lane<T> { Lane::new(stop, most, |_| 1) }

    /// Waits for room. What belongs to an older jump is dropped, which also is what a jump does to somebody who waits here.
    pub fn give(&self, serial: Serial, item: T) -> Result<(), Fault> {
        let size = (self.0.size)(&item);
        let mut queue = held(&self.0.queue);
        loop {
            self.0.stop.check()?;
            let now = self.0.stop.serial();
            if serial != now { return Ok(()) }
            queue.forget_before(now, self.0.size);
            if queue.items.is_empty() || queue.size + size <= self.0.most { break }
            queue = self.0.changed.wait(queue).unwrap_or_else(PoisonError::into_inner);
        }
        queue.size += size;
        queue.items.push_back((serial, item));
        self.0.changed.notify_all();
        Ok(())
    }

    /// The film is over for this lane, until somebody jumps.
    pub fn end(&self, serial: Serial) { held(&self.0.queue).has_ended = Some(serial); self.0.changed.notify_all() }

    /// Waits for the next one, at most so long.
    pub fn take(&self, most: Duration) -> Result<Taken<T>, Fault> {
        let until = Instant::now() + most;
        let mut queue = held(&self.0.queue);
        loop {
            self.0.stop.check()?;
            let now = self.0.stop.serial();
            queue.forget_before(now, self.0.size);
            if let Some((_, item)) = queue.items.pop_front() {
                queue.size -= (self.0.size)(&item);
                self.0.changed.notify_all();
                return Ok(Taken::Item(item));
            }
            if queue.has_ended == Some(now) { return Ok(Taken::End) }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || std::mem::take(&mut queue.is_nudged) { return Ok(Taken::Nothing) }
            queue = self.0.changed.wait_timeout(queue, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
    /// Whoever waits for the next one has something else to do first. If nobody waits now, the next one to wait doesn't.
    pub fn nudge(&self) { held(&self.0.queue).is_nudged = true; self.0.changed.notify_all() }
    pub fn try_take(&self) -> Result<Taken<T>, Fault> { self.take(Duration::ZERO) }
    /// Looks at the next one without taking it.
    pub fn peek<R>(&self, look: impl FnOnce(&T) -> R) -> Option<R> {
        let mut queue = held(&self.0.queue);
        queue.forget_before(self.0.stop.serial(), self.0.size);
        queue.items.front().map(|(_, item)| look(item))
    }
    pub fn len(&self) -> usize { held(&self.0.queue).items.len() }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn size(&self) -> usize { held(&self.0.queue).size }
    pub fn is_full(&self) -> bool { self.size() >= self.0.most }
}

impl<T> Queue<T> {
    fn forget_before(&mut self, serial: Serial, size: fn(&T) -> usize) {
        while self.items.front().is_some_and(|(theirs, _)| *theirs != serial) {
            if let Some((_, item)) = self.items.pop_front() { self.size -= size(&item) }
        }
    }
}

// Pictures

/// How a film's numbers become colours. The names are those of ITU-T H.273.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Colour {
    pub matrix: Matrix,
    pub primaries: Primaries,
    pub transfer: Transfer,
    /// From 0 to the largest number, instead of the usual 16 to 235.
    pub is_full: bool,
    pub place: ChromaPlace,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Matrix { Rgb, #[default] Bt709, Bt601, Fcc, Smpte240, YCgCo, Bt2020, Bt2020Constant, ICtCp, /// Dolby Vision's own, which only its values can read.
    Dolby }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Primaries { #[default] Bt709, Bt470M, Bt601_625, Bt601_525, Film, Bt2020, DciP3, DisplayP3 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Transfer { #[default] Bt709, Gamma22, Gamma28, Linear, Srgb, Pq, Hlg }
impl Transfer { pub fn is_hdr(self) -> bool { matches!(self, Transfer::Pq | Transfer::Hlg) } }
/// Where a colour sample of 4:2:0 lies among its four dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ChromaPlace { #[default] Left, Centre, TopLeft, Top, BottomLeft, Bottom }

/// What the whole film says about its light, in nits. 0 where it says nothing.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct StaticLight { pub mastering_most: f32, pub mastering_least: f32, /// The brightest dot, and the brightest picture on average.
    pub content_most: f32, pub content_average: f32, /// Red, green, blue and white of the display that it was made on, each as x and y.
    pub mastering_colours: Option<[[f32; 2]; 4]> }

/// What HDR10+ says about a scene, in nits.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Plus { pub most: [f32; 3], pub average: f32, pub target: f32, /// The curve: where it bends, and the numbers after that.
    pub knee: [f32; 2], pub anchors: Vec<f32> }

/// How the dots of a picture are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Layout {
    /// How many bits each number has, and how many it is kept in, from the top (`P010`) or from the bottom (`is_low`).
    pub bits: u8, pub is_low: bool,
    /// Light, and how much smaller colour is than that: (1, 1) for 4:2:0, (1, 0) for 4:2:2, (0, 0) for 4:4:4.
    pub smaller: (u8, u8),
    /// Blue and red lie together in one plane, as graphics cards want it. Otherwise each has its own.
    pub is_paired: bool,
    /// No colour at all.
    pub is_grey: bool,
}

/// A picture in memory, as it came from a decoder on the processor.
pub struct Planes { pub layout: Layout, pub planes: Vec<Plane>, /// Lives as long as the planes are looked at.
    pub keeps: Box<dyn Send + Sync> }
pub struct Plane { pub bytes: *const u8, /// From one row to the next, which may be less than 0.
    pub stride: isize, pub width: u32, pub height: u32 }
// SAFETY: nobody writes to them any more once they are in a frame, and `keeps` holds the memory.
unsafe impl Send for Plane {}
unsafe impl Sync for Plane {}

/// A picture on the graphics card: one slice of the decoder's textures, or one of its own.
#[cfg(windows)]
pub struct OnCard { pub texture: windows::Win32::Graphics::Direct3D11::ID3D11Texture2D, pub slice: u32, pub layout: Layout, /// Of the texture, which is often larger than the picture.
    pub size: (u32, u32), /// Which [`pplay_d3d::Graphics`] it belongs to.
    pub graphics: u64, /// The decoder gets the slice back when this goes.
    pub keeps: Box<dyn Send + Sync> }

pub enum Pixels { Memory(Planes), #[cfg(windows)] Card(OnCard) }

/// Pictures that are stored as two halves, each of its own moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fields { #[default] None, TopFirst, BottomFirst }

/// One picture of the film.
pub struct Frame {
    pub at: Seconds, pub length: Seconds, pub serial: Serial,
    pub pixels: Pixels,
    /// What is to be seen, and where it begins in the pixels.
    pub size: (u32, u32), pub from: (u32, u32),
    /// How wide a dot is for its height.
    pub dot: f64,
    /// Quarter turns to the right before it is shown, and whether it is a mirror image.
    pub turns: u8, pub is_mirrored: bool,
    pub colour: Colour,
    pub light: StaticLight,
    pub plus: Option<Arc<Plus>>,
    /// Dolby Vision's values for this picture.
    pub dolby: Option<Arc<crate::dolby::Dolby>>,
    /// The second layer of profile 7, where it adds something.
    pub layer: Option<Arc<Frame>>,
    pub fields: Fields,
    /// Nothing before it is needed to show it.
    pub is_key: bool,
}

// Sound

/// Where a speaker stands. The order of SMPTE, which Windows uses as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place { Left, Right, Centre, Low, BackLeft, BackRight, LeftOfCentre, RightOfCentre, BackCentre, SideLeft, SideRight, TopCentre, TopFrontLeft, TopFrontCentre, TopFrontRight,
    TopBackLeft, TopBackCentre, TopBackRight, TopSideLeft, TopSideRight, Other }
impl Place { pub fn is_high(self) -> bool { self >= Place::TopCentre && self < Place::Other } }

/// A piece of the film's sound.
pub struct Block { pub at: Seconds, pub serial: Serial, pub rate: u32, pub places: Arc<[Place]>, /// One place after the other, as they are heard. From -1 to 1, and beyond where the film does that.
    pub samples: Vec<f32> }
impl Block {
    pub fn count(&self) -> usize { self.samples.len() / self.places.len().max(1) }
    pub fn length(&self) -> Seconds { self.count() as f64 / self.rate.max(1) as f64 }
}

// Packets

/// A piece of one of the film's streams, as it is stored. A copy shares its data.
#[derive(Clone)]
pub struct Packet {
    /// Its place among the file's streams.
    pub stream: usize,
    pub at: Seconds, pub decoded_at: Seconds, pub length: Seconds,
    pub is_key: bool, pub serial: Serial,
    pub data: crate::ff::Packet,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lane_keeps_order_and_ends() {
        let stop = Stop::new();
        let lane = Lane::of(&stop, 8);
        for number in 0..3 { lane.give(0, number).unwrap() }
        lane.end(0);
        for number in 0..3 { assert_eq!(lane.try_take(), Ok(Taken::Item(number))) }
        assert_eq!(lane.try_take(), Ok(Taken::End));
    }

    #[test]
    fn a_jump_empties_it_and_drops_what_comes_late() {
        let stop = Stop::new();
        let lane = Lane::of(&stop, 8);
        lane.give(0, 1).unwrap();
        lane.end(0);
        assert_eq!(stop.jumps(), 1);
        assert_eq!(lane.try_take(), Ok(Taken::Nothing));
        lane.give(0, 2).unwrap();
        lane.give(1, 3).unwrap();
        assert_eq!(lane.try_take(), Ok(Taken::Item(3)));
    }

    #[test]
    fn whoever_waits_for_room_goes_on_after_a_jump_or_at_the_end() {
        let stop = Stop::new();
        let lane = Lane::new(&stop, 10, |size: &usize| *size);
        // One always fits.
        lane.give(0, 50).unwrap();
        let (theirs, other) = (lane.clone(), std::thread::spawn({ let lane = lane.clone(); move || lane.give(0, 5) }));
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(theirs.len(), 1);
        stop.jumps();
        assert_eq!(other.join().unwrap(), Ok(()));
        assert_eq!(lane.try_take(), Ok(Taken::Nothing));
        lane.give(1, 50).unwrap();
        let other = std::thread::spawn({ let lane = lane.clone(); move || lane.give(1, 5) });
        std::thread::sleep(Duration::from_millis(20));
        stop.turn_on();
        assert_eq!(other.join().unwrap(), Err(Fault::Stopped));
        assert_eq!(lane.take(Duration::from_secs(9)), Err(Fault::Stopped));
    }

    #[test]
    fn whoever_waits_for_something_gets_it() {
        let stop = Stop::new();
        let lane = Lane::of(&stop, 1);
        let other = std::thread::spawn({ let lane = lane.clone(); move || lane.take(Duration::from_secs(9)) });
        std::thread::sleep(Duration::from_millis(20));
        lane.give(0, 7).unwrap();
        assert_eq!(other.join().unwrap(), Ok(Taken::Item(7)));
    }
}
