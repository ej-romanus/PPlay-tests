//! The thread that fills an [`Output`] with the film's sound, and the film's clock, which goes by what is heard.
//!
//! It sleeps nearly all the time: a fifth of a second of sound lies with the device, and it comes back when half of that is gone. Right after the viewer
//! changed something it keeps less there, so that the next change is heard sooner. Nothing polls.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::Thread;
use std::time::{Duration, Instant};

use pplay_reel::{Block, Fault, Lane, Seconds, Serial, Stop, Taken, Wakes, held};

use crate::bursts::Bits;
use crate::clock::{Clock, KNOTS, Knot};
use crate::line::{Line, Manner, Seam};
use crate::output::{Counting, Format, Output, OutputWish};
use crate::shape::Look;

/// So much lies with the device while nobody touches anything, and for a while after somebody did.
const CALM: Seconds = 0.2;
const TOUCHED: Seconds = 0.08;
const TOUCHED_FOR: Duration = Duration::from_secs(3);
/// Files only say whole milliseconds, and encoders jitter: what is closer than this to where it should be follows without a gap.
const SLACK: Seconds = 0.02;
/// Further ahead than this the file's time is usually wrong.
const LONGEST_QUIET: Seconds = 70.0;
/// So long the film waits for sound that doesn't come. Then there is a hole in the track, and the film goes on without it.
const PATIENCE: Duration = Duration::from_millis(750);
/// The clock goes on by itself for so long. Nobody is gone longer than that unless the computer slept.
const ALONE: Duration = Duration::from_secs(2);
/// A new device begins with silence for so long, while it gets going.
const LEAD: Seconds = 0.04;
/// Frames that go through at once.
const PIECE: usize = 1024;

/// What the one who has the speaker may want to know. Told on the speaker's own thread, so nothing in there should take long.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// Enough is there to begin with, after a jump or at the start.
    Ready(Serial),
    /// The sound ran out, although the film isn't over. The clock stands still, for three quarters of a second at most.
    Dry, /// And goes on.
    Flows,
    /// The track is over and was heard. The clock goes on.
    Ended(Serial),
    /// It comes out of something else now: for the settings that each output has, and for what the player tells of itself.
    Device(Format),
    /// The receiver doesn't take the film's own bits. It needs sound now, from where the film is.
    NoBits(Bits),
}

/// What is wanted of it at this moment.
#[derive(Clone, Debug, PartialEq)]
struct Wishes {
    plays: bool, has_sound: bool, manner: Manner, delay: Seconds, volume: f64, fade: f64, is_muted: bool, bits: Option<Bits>,
    jump: Option<(Option<Seconds>, Serial)>, quiet_until: Seconds,
}

type Asks = Arc<dyn Fn() -> bool + Send + Sync>;
struct Shared { wishes: Mutex<Wishes>, others: Mutex<Option<Asks>>, is_new: AtomicBool, is_over: AtomicBool, bell: Arc<Bell>, clock: Clock }

/// Wakes the thread, from wherever, also where it waits for sound.
struct Bell(OnceLock<(Thread, Lane<Block>)>);
impl Wakes for Bell { fn wake(&self) { if let Some((thread, lane)) = self.0.get() { lane.nudge(); thread.unpark() } } }

/// The film's sound. Everything here only notes what is wanted and returns at once. Dropping it ends the sound.
pub struct Speaker { shared: Arc<Shared> }
impl Speaker {
    /// Stands still at first. `tell` is called on a thread of its own.
    pub fn new(lane: Lane<Block>, stop: &Stop, output: Box<dyn Output>, tell: impl Fn(News) + Send + 'static) -> Speaker {
        let speaker = Speaker::quiet();
        let (shared, stop) = (speaker.shared.clone(), stop.clone());
        stop.wakes(&shared.bell);
        let work = move || {
            _ = shared.bell.0.set((std::thread::current(), lane.clone()));
            let mut filler = Filler::new(lane, &stop, shared, output, Box::new(tell));
            loop {
                match filler.step(Instant::now()) {
                    Wait::Over => break,
                    Wait::Bell => std::thread::park(),
                    Wait::For(time) => std::thread::park_timeout(time),
                    Wait::Sound(time) => match filler.lane.take(time) { Ok(Taken::Item(block)) => filler.waiting = Some(block), Ok(_) => {} Err(_) => break },
                }
            }
            filler.close();
        };
        if let Err(error) = std::thread::Builder::new().name("sound".into()).spawn(work) { log::error!("no thread for the sound: {error}") }
        speaker
    }
    fn quiet() -> Speaker {
        let wishes = Wishes {
            plays: false,
            has_sound: true,
            manner: Manner::default(),
            delay: 0.0,
            volume: 1.0,
            fade: 1.0,
            is_muted: false,
            bits: None,
            jump: None,
            quiet_until: f64::MIN,
        };
        Speaker {
            shared: Arc::new(Shared {
                wishes: Mutex::new(wishes),
                others: Mutex::new(None),
                is_new: AtomicBool::new(true),
                is_over: AtomicBool::new(false),
                bell: Arc::new(Bell(OnceLock::new())),
                clock: Clock::new(),
            }),
        }
    }
    /// For any thread, and cheap to clone.
    pub fn clock(&self) -> Clock { self.shared.clock.clone() }
    fn wish(&self, change: impl FnOnce(&mut Wishes)) {
        {
            let mut wishes = held(&self.shared.wishes);
            let before = wishes.clone();
            change(&mut wishes);
            if *wishes == before { return }
            self.shared.is_new.store(true, Ordering::Release);
        }
        self.shared.bell.wake();
    }
    pub fn play(&self) { self.wish(|w| w.plays = true) }
    pub fn pause(&self) { self.wish(|w| w.plays = false) }
    /// Whether the film has sound that is played at all. Without it the clock is a plain one, and nothing is taken from the lane.
    pub fn set_has_sound(&self, has: bool) { self.wish(|w| w.has_sound = has) }
    /// Right after `Stop::jumps`, which gave that number. The clock stands there at once. Sound from before `to` is left out. `None`: wherever the next sound
    /// is.
    pub fn jump(&self, to: Option<Seconds>, serial: Serial) {
        if let Some(to) = to { let clock = &self.shared.clock; clock.hold(to, clock.speed(), serial) }
        self.wish(|w| w.jump = Some((to, serial)));
    }
    /// From 0.25 to 4. Without `keeps_voices` they get higher and lower with it.
    pub fn set_speed(&self, speed: f64, keeps_voices: bool) {
        let speed = if speed.is_finite() { speed.clamp(crate::stretch::SLOWEST, crate::stretch::FASTEST) } else { 1.0 };
        self.wish(|w| (w.manner.speed, w.manner.keeps_voices) = (speed, keeps_voices));
    }
    pub fn set_look(&self, look: Look) { self.wish(|w| w.manner.look = look) }
    /// How many seconds later than the picture. Below 0 for sooner.
    pub fn set_delay(&self, delay: Seconds) { self.wish(|w| w.delay = if delay.is_finite() { delay.clamp(-10.0, 10.0) } else { 0.0 }) }
    /// From 0 to 1, as the viewer sees it. What is above full is [`Look::boost`].
    pub fn set_volume(&self, volume: f64) { self.wish(|w| w.volume = volume.clamp(0.0, 1.0)) }
    pub fn set_muted(&self, is_muted: bool) { self.wish(|w| w.is_muted = is_muted) }
    /// A part of the volume, for falling asleep.
    pub fn fade(&self, to: f64) { self.wish(|w| w.fade = to.clamp(0.0, 1.0)) }
    /// The lane brings what [`crate::bursts::Packer`] makes instead of sound, from the next jump on. Speed, options and volume don't count then.
    pub fn set_bits(&self, bits: Option<Bits>) { self.wish(|w| w.bits = bits) }
    /// Asked when the sound runs out: whether the pictures could go on. `false` means that the whole film waits for the net, and the clock waits with it for
    /// as long as it takes. Without this it is always taken for a hole in the track after three quarters of a second.
    pub fn when_dry(&self, can_others_go_on: impl Fn() -> bool + Send + Sync + 'static) { *held(&self.shared.others) = Some(Arc::new(can_others_go_on)) }
    /// The reader knows that there is no sound in the film up to there, so nobody has to wait for it.
    pub fn no_sound_until(&self, at: Seconds) { self.wish(|w| w.quiet_until = at) }
}
impl Drop for Speaker { fn drop(&mut self) { self.shared.is_over.store(true, Ordering::Release); self.shared.bell.wake() } }

/// What the thread does until it is needed again. The bell ends each of them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wait { Bell, For(Duration), Sound(Duration), Over }

/// From this frame of the device on, the film is at `film` and goes on by `pace` with each.
#[derive(Clone, Copy, Debug)]
struct Piece { frame: f64, film: Seconds, pace: f64 }

/// What is made for the device, and which moment of the film each frame of it is.
#[derive(Default)]
struct Made {
    /// The device's places.
    wide: usize,
    /// Not with the device yet, from there on.
    ready: Vec<f32>, from: usize,
    edge: Option<Seam>,
    pieces: VecDeque<Piece>,
    /// Frames that the device got.
    written: u64,
    /// The film's moment after the last one.
    film_end: Seconds,
}
impl Made {
    fn new(format: &Format) -> Made {
        let wide = format.places.len().max(1);
        let mut edge = Seam::new(wide, format.rate);
        edge.reset();
        Made { wide, edge: Some(edge), ..Made::default() }
    }
    fn clear(&mut self) {
        self.ready.clear();
        self.pieces.clear();
        (self.from, self.written) = (0, 0);
        if let Some(edge) = &mut self.edge { edge.reset() }
    }
    /// - `at`: where in the film `x` begins.
    fn add(&mut self, line: &mut Line, x: &[f32], at: Seconds, length: Seconds, manner: &Manner) {
        let start = self.ready.len();
        line.run(x, manner, &mut self.ready);
        self.added(start, at + length - line.pending(), true);
    }
    /// What is in `ready` from `start` on takes the film up to `end`.
    fn added(&mut self, start: usize, end: Seconds, is_sound: bool) {
        if is_sound && let Some(edge) = &mut self.edge { if edge.is_idle() { edge.note(&self.ready[start..]) } else { edge.run(&mut self.ready[start..]) } }
        let first = self.written + ((start - self.from) / self.wide) as u64;
        note(&mut self.pieces, first, (self.ready.len() - start) / self.wide, self.film_end, end);
        self.film_end = end;
    }
    fn is_empty(&self) -> bool { self.ready.is_empty() }
    fn film_at(&self, frame: f64) -> Seconds {
        let piece = self.pieces.iter().rev().find(|piece| piece.frame <= frame).or(self.pieces.front());
        piece.map_or(self.film_end, |piece| piece.film + (frame - piece.frame) * piece.pace)
    }
    /// The frame that is heard when the film is there.
    fn frame_at(&self, film: Seconds) -> f64 {
        let piece = self.pieces.iter().rev().find(|piece| piece.film <= film && piece.pace > 0.0).or(self.pieces.front());
        piece.map_or(0.0, |piece| piece.frame + if piece.pace > 0.0 { (film - piece.film) / piece.pace } else { 0.0 })
    }
}

/// What the thread does, without the sleeping, so that tests can let any time pass.
struct Filler {
    lane: Lane<Block>, stop: Stop, shared: Arc<Shared>, tell: Box<dyn Fn(News) + Send>,
    wishes: Wishes,
    output: Box<dyn Output>, stand_in: Counting,
    /// What is open, and whether the one that only counts stands in for the device.
    format: Option<Format>, is_stand_in: bool, wish: Option<OutputWish>, told: Option<Format>,
    again_at: Option<Instant>, tries: u32,
    serial: Serial, jumped_at: Option<Instant>,
    /// The next block, and how far it is used.
    waiting: Option<Block>, used: usize,
    line: Option<Line>,
    /// Where the next sound that goes in should be.
    expected: Option<Seconds>,
    /// It has to begin exactly there.
    is_exact: bool,
    has_ended: bool, told_end: bool,
    made: Made,
    runs: bool, is_ready: bool, is_dry: bool, dry_since: Option<Instant>, has_tail: bool,
    /// The device's place as a line: at that moment, that frame, so many a second. `None` until it moves.
    beat: Option<(Instant, f64, f64)>, /// The frame that it began with the last time.
    began: f64, started: Instant, last_heard: (f64, Instant),
    /// How often in a row it began too late.
    late: u32,
    touched: Option<Instant>,
    /// The time that the step was told, and when that was.
    step_at: (Instant, Instant),
    /// Goes on by itself, without any device: no sound in the film, or none left.
    plain: Option<(Instant, Seconds)>,
    flat: Vec<f32>,
}

impl Filler {
    fn new(lane: Lane<Block>, stop: &Stop, shared: Arc<Shared>, mut output: Box<dyn Output>, tell: Box<dyn Fn(News) + Send>) -> Filler {
        let (bell, now) = (shared.bell.clone(), Instant::now());
        output.watch(Arc::new(move || bell.wake()));
        let wishes = held(&shared.wishes).clone();
        Filler {
            lane,
            stop: stop.clone(),
            shared,
            tell,
            wishes,
            output,
            stand_in: Counting::new(),
            format: None,
            is_stand_in: false,
            wish: None,
            told: None,
            again_at: None,
            tries: 0,
            serial: stop.serial(),
            jumped_at: None,
            waiting: None,
            used: 0,
            line: None,
            expected: None,
            is_exact: false,
            has_ended: false,
            told_end: false,
            made: Made::default(),
            runs: false,
            is_ready: false,
            is_dry: false,
            dry_since: None,
            has_tail: false,
            beat: None,
            began: 0.0,
            started: now,
            last_heard: (0.0, now),
            late: 0,
            touched: None,
            step_at: (now, now),
            plain: None,
            flat: vec![],
        }
    }
    /// What time it is by now, as some of this takes a while.
    fn moment(&self) -> Instant { self.step_at.0 + self.step_at.1.elapsed() }
    fn clock(&self) -> &Clock { &self.shared.clock }
    fn out(&mut self) -> &mut dyn Output { if self.is_stand_in { &mut self.stand_in } else { &mut *self.output } }
    fn close(&mut self) {
        if self.runs { _ = self.out().pause() }
        self.output.close();
    }

    /// Does all that is due, and says how long there is nothing to do.
    fn step(&mut self, now: Instant) -> Wait {
        self.step_at = (now, Instant::now());
        if self.stop.is_on() || self.shared.is_over.load(Ordering::Acquire) { return Wait::Over }
        self.listen(now);
        if let Some(at) = self.jumped_at {
            // Whoever jumps says where to right after that.
            if now.saturating_duration_since(at) < Duration::from_millis(250) {
                return Wait::For(Duration::from_millis(250) - now.saturating_duration_since(at));
            }
            self.jumped_at = None;
        }
        if !self.wishes.has_sound { return self.go_plainly(now) }
        // A device that is lost is another one right after that. More often than that at once it isn't worth it.
        for _ in 0..3 {
            match self.fill(now) {
                Ok(wait) => return wait,
                Err(Fault::Stopped) => return Wait::Over,
                Err(fault) => { log::info!("sound: the device said {fault}"); self.lose(now, &fault) }
            }
        }
        Wait::For(Duration::from_millis(100))
    }

    // What is wanted

    fn listen(&mut self, now: Instant) {
        let serial = self.stop.serial();
        if self.shared.is_new.swap(false, Ordering::Acquire) {
            let new = held(&self.shared.wishes).clone();
            let old = std::mem::replace(&mut self.wishes, new);
            let new = &self.wishes;
            if old.manner != new.manner || old.delay != new.delay { self.touched = Some(now) }
            if old.delay != new.delay { self.is_exact = true }
            let is_louder = (old.volume, old.fade, old.is_muted) != (new.volume, new.fade, new.is_muted);
            if old.has_sound && !new.has_sound { self.leave_device(now) }
            if !old.has_sound && self.wishes.has_sound { self.come_back(now) }
            if old.bits != self.wishes.bits { self.clock().set_can_lock(self.wishes.bits.is_none()) }
            if old.manner.speed != self.wishes.manner.speed && self.plain.is_some() { let at = self.clock().at(now); self.plain = Some((now, at)) }
            if is_louder { self.tell_volume() }
        }
        let asked = self.wishes.jump.filter(|(_, theirs)| *theirs == serial);
        if serial != self.serial {
            self.jump(serial);
            if asked.is_none() { self.jumped_at = Some(now) }
        }
        if let Some((to, _)) = asked {
            // The same jump once more is another track, or this one again: what waits is from before, unless it is what is wanted.
            if let (Some(to), Some(block)) = (to, &self.waiting) && !(block.at - self.wishes.delay.abs() <= to + 0.05 && block.at + block.length() > to) { (self.waiting, self.used) = (None, 0) }
            self.wishes.jump = None;
            self.jumped_at = None;
            if let Some(to) = to {
                // Usually it was waited for, and nothing went on meanwhile.
                if !self.made.pieces.is_empty() { self.jump(serial) }
                self.expected = Some(to);
                self.is_exact = true;
                self.made.film_end = to;
                if self.plain.is_some() { self.plain = Some((now, to)) }
                let speed = self.wishes.manner.speed;
                self.clock().hold(to, speed, serial);
            }
            // In the shared ones too, or the same jump would count again with the next wish.
            let mut kept = held(&self.shared.wishes);
            if kept.jump.is_some_and(|(_, theirs)| theirs == serial) { kept.jump = None }
        }
    }
    fn tell_volume(&mut self) {
        // The same steps as in the Mac app.
        let volume = if self.wishes.is_muted { 0.0 } else { (self.wishes.volume * self.wishes.fade).powi(3) as f32 };
        self.out().set_volume(volume);
    }
    /// Forgets everything about where it was.
    fn jump(&mut self, serial: Serial) {
        let at = self.clock().at(self.moment());
        self.serial = serial;
        if self.format.is_some() && let Err(fault) = self.out().clear() { log::info!("sound: {fault} at a jump"); self.drop_device() }
        // What a take got before may be from behind the jump already.
        if self.waiting.as_ref().is_some_and(|block| block.serial != serial) { self.waiting = None }
        self.used = 0;
        if let Some(line) = &mut self.line { line.reset() }
        (self.expected, self.is_exact, self.has_ended, self.told_end) = (None, false, false, false);
        self.forget_written();
        (self.is_ready, self.is_dry, self.dry_since) = (false, false, None);
        if self.plain.take().is_some() && !self.wishes.has_sound { self.plain = Some((self.moment(), at)) }
        let speed = self.wishes.manner.speed;
        // Until it is known where it goes on. `Speaker::jump` may have said so already.
        if self.clock().serial() != serial { self.clock().hold(at, speed, serial) }
    }
    fn forget_written(&mut self) { self.made.clear(); (self.runs, self.beat, self.has_tail) = (false, None, false) }

    // Without a device

    fn leave_device(&mut self, now: Instant) {
        let at = self.clock().at(now);
        if self.runs { _ = self.out().pause() }
        self.output.close();
        self.drop_device();
        (self.waiting, self.used) = (None, 0);
        self.plain = Some((now, at));
    }
    fn come_back(&mut self, now: Instant) {
        let at = self.clock().at(now);
        self.plain = None;
        self.goes_on_from(at);
    }
    /// The next sound that is heard belongs to that moment.
    fn goes_on_from(&mut self, at: Seconds) {
        // What is inside is of no use, but for how loud the film is.
        if let Some(line) = &mut self.line { line.reset() }
        (self.expected, self.is_exact, self.made.film_end, self.has_ended, self.told_end) = (Some(at), true, at, false, false);
    }
    fn drop_device(&mut self) { self.format = None; self.wish = None; self.is_stand_in = false; self.forget_written() }
    /// The clock alone. It comes back once a second only to say that it is still there, or the film would go on while the computer sleeps.
    fn go_plainly(&mut self, now: Instant) -> Wait {
        if self.plain.is_none() { let at = self.clock().at(now); self.plain = Some((now, at)) }
        let (speed, serial, lock) = (self.wishes.manner.speed, self.serial, self.clock().locked());
        if !self.is_ready { self.is_ready = true; (self.tell)(News::Ready(serial)) }
        let was = self.clock().read_at(now);
        // From where the clock is by now, which stopped if this came too late.
        let at = if was.serial == serial { was.at } else { self.plain.map_or(was.at, |plain| plain.1) };
        self.plain = Some((now, at));
        if !self.wishes.plays { self.clock().hold(at, speed, serial); return Wait::Bell }
        self.clock().go(&[Knot { when: now, at, pace: speed * lock }], now + ALONE, speed, serial);
        Wait::For(ALONE / 2)
    }

    // With a device

    fn wanted(&self) -> Option<OutputWish> {
        let block = self.waiting.as_ref()?;
        Some(OutputWish { rate: block.rate, places: block.places.clone(), bits: self.wishes.bits, spreads: self.wishes.manner.look.spatial })
    }
    fn open(&mut self, wish: OutputWish, now: Instant) -> Result<(), Fault> {
        // The film goes on meanwhile, if it did.
        let was = self.clock().read_at(now);
        let goes_on = self.wishes.plays && was.moves && self.is_ready;
        self.drop_device();
        let opened = self.output.open(&wish);
        let format = match opened {
            Ok(format) if format.rate > 0 && !format.places.is_empty() => { self.again_at = None; self.tries = 0; format }
            other => {
                let fault = other.err().unwrap_or_else(|| Fault::Other("no speakers".into()));
                if let Some(bits) = wish.bits {
                    // Nobody can count bits. Whoever decodes has to do it from now on.
                    log::info!("sound: no bits: {fault}");
                    self.wishes.bits = None;
                    held(&self.shared.wishes).bits = None;
                    self.clock().set_can_lock(true);
                    (self.waiting, self.used) = (None, 0);
                    (self.tell)(News::NoBits(bits));
                    return Ok(());
                }
                // No device: `watch` tells of the next one. Taken by somebody else: nobody tells, so it is tried again.
                let wait = Duration::from_millis(if fault == Fault::Offline { 15_000 } else { (250 << self.tries.min(3)) as u64 });
                if self.tries == 0 { log::info!("sound: no device: {fault}") }
                self.tries += 1;
                self.again_at = Some(now + wait);
                self.is_stand_in = true;
                self.stand_in.open(&wish)?
            }
        };
        let kept = self.line.take();
        if wish.bits.is_none() {
            let mut line = Line::new(wish.rate, &wish.places, format.rate, &format.places);
            if let Some(kept) = &kept { line.learn(kept) }
            self.line = Some(line);
        }
        self.made = Made { film_end: self.made.film_end, ..Made::new(&format) };
        if self.told.as_ref() != Some(&format) { self.told = Some(format.clone()); (self.tell)(News::Device(format.clone())) }
        self.format = Some(format);
        self.wish = Some(wish);
        self.tell_volume();
        if self.is_ready || was.moves {
            // The next sound belongs where the film will be when the device has got going.
            let speed = self.wishes.manner.speed;
            let later = self.moment();
            let at = self.clock().at(later);
            let to = if goes_on && !self.is_stand_in { at + LEAD * speed } else { at };
            self.goes_on_from(to);
            if goes_on { self.clock().go(&[Knot { when: later, at, pace: speed }], later + ALONE, speed, self.serial) }
        }
        Ok(())
    }
    /// The device doesn't play any more. The film goes on by the plain clock until there is another.
    fn lose(&mut self, now: Instant, _fault: &Fault) {
        let (was, speed, serial) = (self.clock().read_at(now), self.wishes.manner.speed, self.serial);
        self.out().close();
        self.drop_device();
        if self.wishes.plays && self.is_ready { self.clock().go(&[Knot { when: now, at: was.at, pace: speed }], now + ALONE, speed, serial) }
        // What was written and not heard yet is gone. The next sound is found by the clock.
        self.goes_on_from(was.at);
    }

    fn fill(&mut self, now: Instant) -> Result<Wait, Fault> {
        // Something new with the devices, or time to try again.
        if self.format.is_some() {
            let again = if self.is_stand_in { self.again_at.is_some_and(|at| now >= at) || self.output.has_changed() } else { self.output.has_changed() };
            if again && let Some(wish) = self.wish.clone() {
                if self.is_stand_in { self.again_at = None }
                self.open(wish, now)?;
                if self.format.is_none() { return Ok(Wait::For(Duration::from_millis(20))) }
            }
        }
        if self.has_ended && self.plain.is_some() { return Ok(self.go_plainly(now)) }
        self.next_block()?;
        if self.format.is_none() {
            let Some(wish) = self.wanted() else {
                // A track without any sound is over at once.
                if self.has_ended { self.plain.get_or_insert((now, self.expected.unwrap_or(self.made.film_end))); return Ok(self.go_plainly(now)) }
                return Ok(Wait::Sound(self.waits_plainly(now)));
            };
            self.open(wish, now)?;
            if self.format.is_none() { return Ok(Wait::For(Duration::from_millis(20))) }
        }
        if self.wishes.plays && self.runs { self.keep_time(now)? }
        self.make(now)?;
        self.follow_wishes(now)?;
        self.publish(now)?;
        self.rest(now)
    }
    /// Without a device and without anything to open one for: how long there is patience.
    fn waits_plainly(&mut self, now: Instant) -> Duration {
        if !self.wishes.plays { return Duration::from_secs(1) }
        let at = self.clock().at(now);
        if !self.has_patience(now, at) {
            let (at, speed) = (self.clock().at(now), self.wishes.manner.speed);
            if !self.is_ready { self.is_ready = true; (self.tell)(News::Ready(self.serial)) }
            self.expected = Some(at);
            self.is_exact = true;
            self.made.film_end = at;
            self.clock().go(&[Knot { when: now, at, pace: speed }], now + ALONE, speed, self.serial);
            return Duration::from_millis(500);
        }
        Duration::from_millis(100)
    }
    fn has_patience(&mut self, now: Instant, at: Seconds) -> bool {
        if self.wishes.quiet_until > at { return false }
        // While the pictures wait as well it is the net, and everything waits together.
        let others = held(&self.shared.others).clone();
        if others.is_some_and(|others| !others()) { self.dry_since = Some(now) }
        now.saturating_duration_since(*self.dry_since.get_or_insert(now)) < PATIENCE
    }

    /// Makes sure that there is one to go on with, if the lane has any.
    fn next_block(&mut self) -> Result<(), Fault> {
        // Not for ever: who gives the wrong kind without end would keep it from hearing of a pause.
        for _ in 0..256 {
            if let Some(block) = &self.waiting {
                let is_bits = self.wishes.bits.is_some();
                let is_carrier = crate::bursts::is_carrier(&block.places);
                let is_good = block.serial == self.serial
                    && self.used < block.count()
                    && is_bits == is_carrier
                    && block.places.len() <= crate::shape::MOST
                    && block.rate >= 1000;
                if is_good {
                    return Ok(());
                }
                self.waiting = None;
            }
            self.used = 0;
            if self.stop.serial() != self.serial { return Ok(()) }
            match self.lane.try_take()? {
                Taken::Item(block) => { self.waiting = Some(block); self.has_ended = false }
                Taken::End => { self.has_ended = true; return Ok(()) }
                Taken::Nothing => return Ok(()),
            }
        }
        Ok(())
    }
    fn rate(&self) -> f64 { self.format.as_ref().map_or(48000.0, |format| format.rate as f64) }
    /// How much shall lie with the device, in frames.
    fn level(&self, now: Instant) -> f64 {
        let Some(format) = &self.format else { return 0.0 };
        let is_touched = self.touched.is_some_and(|at| now.saturating_duration_since(at) < TOUCHED_FOR);
        if is_touched { TOUCHED } else { CALM }.clamp(format.least, format.most.max(format.least)) * format.rate as f64
    }

    /// Takes sound from the lane, makes of it what is wanted, and gives it to the device, until there is enough.
    fn make(&mut self, now: Instant) -> Result<(), Fault> {
        let level = self.level(now);
        for _ in 0..10_000 {
            let queued = self.out().queued()?;
            let room = (level - queued as f64).max(0.0) as usize;
            if room == 0 { return Ok(()) }
            let (wide, from) = (self.made.wide, self.made.from);
            let there = (self.made.ready.len() - from) / wide;
            if there > 0 {
                let count = there.min(room);
                write(self.is_stand_in, &mut self.stand_in, &mut self.output, &self.made.ready[from..from + count * wide])?;
                self.made.written += count as u64;
                self.made.from += count * wide;
                if count == there { self.made.ready.clear(); self.made.from = 0 }
                continue;
            }
            self.next_block()?;
            if !self.make_piece(now)? { return Ok(()) }
        }
        Ok(())
    }
    /// One piece more in `ready`. `false`: there is nothing to make it of.
    fn make_piece(&mut self, now: Instant) -> Result<bool, Fault> {
        let Some(block) = &self.waiting else {
            if self.has_ended { return Ok(self.finish_line()) }
            return Ok(false);
        };
        let wish = OutputWish { rate: block.rate, places: block.places.clone(), bits: self.wishes.bits, spreads: self.wishes.manner.look.spatial };
        if self.wish.as_ref() != Some(&wish) {
            // The track goes on in another way, as with advertisements before a film.
            if self.finish_line() { return Ok(true) }
            if self.out().suits(&wish) {
                if let Some(format) = &self.format && wish.bits.is_none() && !self.line.as_ref().is_some_and(|line| line.fits(wish.rate, &wish.places)) {
                    let mut line = Line::new(wish.rate, &wish.places, format.rate, &format.places);
                    if let Some(kept) = &self.line { line.learn(kept) }
                    self.line = Some(line);
                    if let Some(edge) = &mut self.made.edge { edge.mark() }
                }
                self.wish = Some(wish);
            } else {
                // What is with the device is heard first, or it would be lost.
                if self.runs && self.out().queued()? > 0 { return Ok(false) }
                self.open(wish, now)?;
                if self.format.is_none() { return Ok(false) }
            }
        }
        let manner = self.manner();
        let Some(block) = &self.waiting else { return Ok(false) };
        let (rate, wide) = (block.rate as f64, block.places.len());
        let (count, used) = (block.count(), self.used);
        let said = block.at + used as f64 / rate + self.wishes.delay;
        if self.expected.is_none() && !(said.is_finite() && said < 1e6) { self.used = count; return Ok(true) }
        let expected = *self.expected.get_or_insert(said.max(0.0));
        if self.made.pieces.is_empty() && self.made.is_empty() && self.line.as_ref().is_none_or(|line| line.pending() == 0.0) { self.made.film_end = expected }
        let off = said - expected;
        if self.wishes.bits.is_some() { self.add_bits(off, expected); return Ok(true) }
        let Some(line) = &mut self.line else { return Ok(false) };
        let most = if self.is_exact { 1.5 / rate } else { SLACK };
        let pieces = PIECE * (rate / 48000.0).ceil().max(1.0) as usize;
        // Far ahead the file's time is wrong, and not the sound missing, unless it goes on like that. Then it is taken as it comes.
        let is_hole = off > most
            && (off <= LONGEST_QUIET || off < 12.0 * 3600.0 && self.lane.peek(|next| (next.at - block.at - block.length()).abs() < 1.0) == Some(true));
        if is_hole {
            // Players lose their place over a hole, so there is silence instead.
            let pieces = pieces.min((off * rate).round().max(1.0) as usize);
            self.flat.clear();
            self.flat.resize(pieces * wide, 0.0);
            if !self.has_tail { line.break_here(); self.has_tail = true }
            self.made.add(line, &self.flat, expected, pieces as f64 / rate, &manner);
            (self.expected, self.is_exact) = (Some(expected + pieces as f64 / rate), true);
            return Ok(true);
        }
        if off < -most {
            // It was there already, or is from before the jump.
            self.used += ((-off * rate).round().max(1.0) as usize).min(count - used);
            line.break_here();
            self.is_exact = true;
            return Ok(true);
        }
        if self.has_tail { line.break_here(); self.has_tail = false }
        let pieces = pieces.min(count - used);
        self.made.add(line, &block.samples[used * wide..(used + pieces) * wide], expected, pieces as f64 / rate, &manner);
        self.used += pieces;
        self.expected = Some(expected + pieces as f64 / rate);
        (self.is_exact, self.dry_since) = (false, None);
        Ok(true)
    }
    fn manner(&self) -> Manner { Manner { lock: self.clock().locked(), ..self.wishes.manner } }
    /// What the film's clock does in a second. A receiver gets its bits as they are.
    fn speed(&self) -> f64 { if self.wishes.bits.is_some() { 1.0 } else { self.wishes.manner.speed } }
    fn add_bits(&mut self, off: Seconds, expected: Seconds) {
        let Some(block) = &self.waiting else { return };
        // Bursts can't be cut. Those from before are left out whole, and a hole is one for the receiver too.
        let (rate, count) = (block.rate as f64, block.count());
        self.used = count;
        if off < -block.length() / 2.0 { return }
        let (start, quiet) = (self.made.ready.len(), if off > SLACK && off <= LONGEST_QUIET { (off * rate) as usize } else { 0 });
        self.made.ready.resize(start + quiet * block.places.len(), 0.0);
        self.made.ready.extend_from_slice(&block.samples);
        let end = expected + quiet as f64 / rate + block.length();
        self.made.added(start, end, false);
        (self.expected, self.is_exact, self.dry_since) = (Some(end), false, None);
    }
    /// What is still inside. `false` once there is nothing.
    fn finish_line(&mut self) -> bool {
        let manner = self.manner();
        let Some(line) = &mut self.line else { return false };
        let (inside, start) = (line.pending(), self.made.ready.len());
        if inside <= 0.0005 { return false }
        line.finish(&manner, &mut self.made.ready);
        self.made.added(start, self.made.film_end + inside, true);
        self.made.ready.len() > start
    }

    fn follow_wishes(&mut self, now: Instant) -> Result<(), Fault> {
        let (queued, rate) = (self.out().queued()? as f64, self.rate());
        let least = self.format.as_ref().map_or(0.0, |format| format.least);
        let is_enough = queued >= least * rate * 0.95 || self.has_ended && self.waiting.is_none();
        if !self.is_ready && is_enough {
            self.is_ready = true;
            if !self.clock().read_at(now).moves { let (at, speed) = (self.made.film_at(0.0), self.speed()); self.clock().hold(at, speed, self.serial) }
            (self.tell)(News::Ready(self.serial));
        }
        if self.runs && !self.wishes.plays {
            self.keep_time(now)?;
            self.out().pause()?;
            self.runs = false;
            // The fade was heard as well.
            let (frames, _) = self.out().heard()?;
            let frame = frames.min(self.made.written as f64);
            self.beat = None;
            let (at, speed) = (self.made.film_at(frame), self.wishes.manner.speed);
            self.clock().hold(at.max(self.clock().at(self.moment())), speed, self.serial);
        }
        if !self.runs && self.wishes.plays && self.is_ready && is_enough && queued > 0.0 {
            self.began = self.out().heard()?.0;
            self.out().start()?;
            (self.runs, self.beat, self.started, self.last_heard) = (true, None, now, (-1.0, now));
            self.dry_since = None;
            if self.is_dry { self.is_dry = false; (self.tell)(News::Flows) }
        }
        Ok(())
    }

    // The clock

    /// Asks the device where it is, and draws a line through what it says. Devices tell it in steps and a little off, and the pictures shouldn't notice.
    fn keep_time(&mut self, now: Instant) -> Result<(), Fault> {
        let (frames, when) = self.out().heard()?;
        let (rate, written) = (self.rate(), self.made.written as f64);
        if frames > self.last_heard.0 + 0.5 {
            self.last_heard = (frames, now)
        } else if self.out().queued()? as f64 > 0.05 * rate
            && now.saturating_duration_since(self.last_heard.1) > Duration::from_secs(if self.beat.is_none() { 3 } else { 1 })
        {
            // It has enough and doesn't move: asleep, or gone without a word.
            return Err(Fault::Other("it stands still".into()));
        }
        // It stays at 0 for a moment after the start.
        if self.beat.is_none() && frames <= self.began { return Ok(()) }
        let heard = (frames + seconds_from(when, now).clamp(-0.1, 0.1) * rate).clamp(0.0, written.max(frames));
        let (serial, was) = (self.serial, self.clock().read_at(now));
        if self.beat.is_none() && was.moves && was.at - self.made.film_at(heard) > 0.06 && self.late < 2 {
            // It took its time to get going, as headphones without a wire do. The film went on and doesn't come back for that.
            self.late += 1;
            self.out().clear()?;
            self.forget_written();
            self.goes_on_from(was.at + LEAD * was.speed);
            return Ok(());
        }
        self.late = 0;
        self.beat = Some(match self.beat {
            None => {
                // The clock stood where it was paused, or went on while another device took over, and is led from there.
                let ours = if was.serial == serial { self.made.frame_at(was.at) } else { heard };
                if (ours - heard).abs() < 0.06 * rate { self.led(now, ours, heard, rate) } else { (now, heard, rate) }
            }
            Some((since, frame, pace)) => {
                let ours = frame + seconds_from(since, now) * pace;
                match (ours - heard) / rate {
                    // The device is slow to get going, or the computer is busy. The film waits for the sound at half its pace, and never goes back.
                    0.06..0.5 => (now, ours, rate * 0.5),
                    -0.06..0.06 => self.led(now, ours, heard, rate),
                    _ => (now, heard, rate),
                }
            }
        });
        // What was heard long ago isn't asked for any more.
        let from = heard - rate;
        while self.made.pieces.len() > 1 && self.made.pieces[1].frame < from { self.made.pieces.pop_front(); }
        Ok(())
    }
    /// Gets there over about a second and a half, so slowly that nobody sees it. In the first two seconds a little quicker.
    fn led(&self, now: Instant, ours: f64, heard: f64, rate: f64) -> (Instant, f64, f64) {
        let most = if now.saturating_duration_since(self.started) < Duration::from_secs(4) { 0.015 } else { 0.003 };
        (now, ours, rate * (1.0 + ((heard - ours) / rate / 1.5).clamp(-most, most)))
    }
    fn publish(&mut self, now: Instant) -> Result<(), Fault> {
        if !self.runs { return Ok(()) }
        let Some((since, frame, pace)) = self.beat else { return Ok(()) };
        let (speed, serial) = (self.speed(), self.serial);
        let ours = frame + seconds_from(since, now) * pace;
        let mut knots = [Knot { when: now, at: self.made.film_at(ours), pace: 0.0 }; KNOTS];
        let here = self.made.pieces.iter().rev().find(|piece| piece.frame <= ours).or(self.made.pieces.front());
        knots[0].pace = here.map_or(0.0, |piece| piece.pace) * pace;
        let mut count = 1;
        for piece in self.made.pieces.iter().filter(|piece| piece.frame > ours).take(KNOTS - 1) {
            knots[count] = Knot { when: now + Duration::from_secs_f64((piece.frame - ours) / pace), at: piece.film, pace: piece.pace * pace };
            count += 1;
        }
        // No further than there is sound. If more comes it says so before that.
        let is_last = self.has_ended && self.waiting.is_none() && self.made.is_empty();
        let left = if is_last { ALONE.as_secs_f64() } else { ((self.made.written as f64 - ours) / pace).max(0.0) };
        self.clock().go(&knots[..count], now + Duration::from_secs_f64(left), speed, serial);
        Ok(())
    }

    /// When it has to look again, and what to do when nothing comes.
    fn rest(&mut self, now: Instant) -> Result<Wait, Fault> {
        let (rate, queued) = (self.rate(), self.out().queued()? as f64);
        let (least, most) = (Duration::from_millis(4), Duration::from_secs(1));
        if !self.wishes.plays {
            // It is filled, and then sleeps until somebody wants something.
            if self.is_ready && (queued >= self.level(now) * 0.5 || self.has_ended) {
                return Ok(match self.again_at {
                    Some(at) if self.is_stand_in => Wait::For((at.saturating_duration_since(now)).max(least)),
                    _ => Wait::Bell,
                });
            }
            return Ok(if self.waiting.is_none() && !self.has_ended { Wait::Sound(Duration::from_millis(250)) } else { Wait::For(Duration::from_millis(20)) });
        }
        if !self.runs {
            if self.has_ended && self.waiting.is_none() && queued == 0.0 { return Ok(self.end(now)) }
            if self.waiting.is_some() { return Ok(Wait::For(least)) }
            return self.starve(now);
        }
        // Just begun: until it moves the clock doesn't either.
        if self.beat.is_none() { return Ok(Wait::For(Duration::from_millis(5))) }
        if self.waiting.is_none() && self.made.is_empty() {
            let heard = self.out().heard()?.0;
            if self.has_ended {
                if queued == 0.0 && (heard + 1.0 >= self.made.written as f64 || now.saturating_duration_since(self.last_heard.1) > Duration::from_millis(300)) {
                    return Ok(self.end(now));
                }
                return Ok(Wait::For(Duration::from_secs_f64(((self.made.written as f64 - heard) / rate).clamp(0.005, 0.5))));
            }
            // Nothing there to go on with.
            if queued <= 0.03 * rate { return self.starve(now) }
            return Ok(Wait::Sound(Duration::from_secs_f64(((queued / rate) - 0.025).clamp(0.004, 0.25))));
        }
        let level = self.level(now);
        let until = Duration::from_secs_f64(((queued - level / 2.0) / rate).max(0.0)).clamp(least, most);
        Ok(Wait::For(match self.again_at { Some(at) if self.is_stand_in => until.min(at.saturating_duration_since(now)).max(least), _ => until }))
    }
    /// The track is over and was heard.
    fn end(&mut self, now: Instant) -> Wait {
        let at = self.made.film_end.max(self.clock().at(now));
        if self.runs { _ = self.out().pause() }
        self.forget_written();
        self.plain = Some((now, at));
        let (speed, serial) = (self.speed(), self.serial);
        self.clock().go(&[Knot { when: now, at, pace: speed }], now + ALONE, speed, serial);
        if !self.told_end { self.told_end = true; (self.tell)(News::Ended(serial)) }
        self.go_plainly(now)
    }
    /// It runs dry although the film isn't over.
    fn starve(&mut self, now: Instant) -> Result<Wait, Fault> {
        let (rate, queued) = (self.rate(), self.out().queued()? as f64);
        let film = self.expected.unwrap_or(self.made.film_end);
        if !self.has_patience(now, film) { return self.go_on_silently(now) }
        if !self.runs {
            let since = self.dry_since.unwrap_or(now);
            return Ok(Wait::Sound(PATIENCE.saturating_sub(now.saturating_duration_since(since)).clamp(Duration::from_millis(4), Duration::from_millis(250))));
        }
        if queued > 0.0 {
            // It fades out instead of breaking off. That takes no time of the film.
            if !self.has_tail && self.wishes.bits.is_none() && let Some(edge) = &mut self.made.edge {
                self.flat.clear();
                edge.tail(&mut self.flat);
                edge.reset();
                let count = self.flat.len() / self.made.wide;
                note(&mut self.made.pieces, self.made.written, count, self.made.film_end, self.made.film_end);
                write(self.is_stand_in, &mut self.stand_in, &mut self.output, &self.flat)?;
                self.made.written += count as u64;
                self.has_tail = true;
                self.publish(now)?;
            }
            return Ok(Wait::Sound(Duration::from_secs_f64((queued / rate + 0.009).max(0.004))));
        }
        // Stopped, so that the device doesn't count what isn't there.
        self.out().pause()?;
        (self.runs, self.beat, self.is_dry, self.dry_since) = (false, None, true, Some(now));
        let (at, speed) = (self.made.film_end, self.wishes.manner.speed);
        self.clock().hold(at, speed, self.serial);
        (self.tell)(News::Dry);
        Ok(Wait::Sound(Duration::from_millis(250)))
    }
    /// There is a hole in the track. Silence fills it, a little at a time, until sound comes or somebody knows better.
    fn go_on_silently(&mut self, now: Instant) -> Result<Wait, Fault> {
        let Some(wish) = self.wish.clone().filter(|wish| wish.bits.is_none()) else { return Ok(Wait::Sound(Duration::from_millis(250))) };
        let (manner, rate, expected) = (self.manner(), wish.rate as f64, self.expected.unwrap_or(self.made.film_end));
        let frames = ((self.level(now) / self.rate() * rate * 0.5 * manner.speed) as usize).max(1);
        let Some(line) = &mut self.line else { return Ok(Wait::Sound(Duration::from_millis(250))) };
        if !self.has_tail { line.break_here(); self.has_tail = true }
        self.flat.clear();
        self.flat.resize(frames * wish.places.len(), 0.0);
        self.made.add(line, &self.flat, expected, frames as f64 / rate, &manner);
        self.expected = Some(expected + frames as f64 / rate);
        // What comes is measured from here.
        self.is_exact = true;
        self.make(now)?;
        let since = self.dry_since;
        self.follow_wishes(now)?;
        // `make` and the start of the device forget it, but nothing came.
        self.dry_since = since;
        self.publish(now)?;
        let queued = self.out().queued()? as f64;
        Ok(Wait::Sound(Duration::from_secs_f64((queued / self.rate() - 0.025).clamp(0.004, 0.25))))
    }
}
fn write(is_stand_in: bool, stand_in: &mut Counting, output: &mut Box<dyn Output>, samples: &[f32]) -> Result<(), Fault> {
    if is_stand_in { stand_in.write(samples) } else { output.write(samples) }
}
fn seconds_from(from: Instant, to: Instant) -> f64 {
    to.checked_duration_since(from).map_or_else(|| -(from - to).as_secs_f64(), |time| time.as_secs_f64())
}
/// So many frames from there on take the film from `from` to `to`.
fn note(pieces: &mut VecDeque<Piece>, frame: u64, count: usize, from: Seconds, to: Seconds) {
    if count == 0 { return }
    let pace = ((to - from) / count as f64).max(0.0);
    if let Some(last) = pieces.back() {
        // One line goes on, which is nearly always so.
        let there = last.film + (frame as f64 - last.frame) * last.pace;
        if (there - from).abs() < 2e-5 && (there + last.pace * count as f64 - to).abs() < 2e-5 { return }
    }
    pieces.push_back(Piece { frame: frame as f64, film: from, pace });
}

#[cfg(test)]
#[path = "speaker_tests.rs"]
mod tests;
