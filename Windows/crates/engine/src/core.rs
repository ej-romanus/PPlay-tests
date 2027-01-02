//! What all threads of a film know together, and the rules for when it plays, waits and is over.
//!
//! Nobody waits in here, and nothing is called with the lock held that could call back: speaker and show only note what they are told.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{Duration, Instant};

use pplay_decode::{Card, PictureWish};
use pplay_film::{About, Link};
use pplay_reel::{Block, Fault, Frame, Lane, Seconds, Serial, Stop, held};
use pplay_show::{Feed, News as Shown, Report, Show};
use pplay_sound::bursts::Bits;
use pplay_sound::{Clock, Format, Memory, Speaker};
use pplay_words::{News as Said, Words};

use crate::tray::{Heard, Tray};

/// What the app hears. It comes from any of the threads, with the number of the film that it is about, see [`crate::Player::open`].
#[derive(Debug)]
pub enum Event {
    /// What is in the film is known. The sound and the words that the viewer wants are chosen now.
    Opened(Arc<About>),
    /// It couldn't be opened.
    Failed(Fault),
    /// The first picture after opening or a jump is on its way to the display.
    Picture { at: Seconds },
    /// So far one [`crate::Player::step`] got.
    Stepped { at: Seconds },
    /// It stands still because something isn't there yet: after opening, after a jump, and when the download runs dry.
    Waits(bool),
    /// The last picture and the last sound had their time. It doesn't play any more.
    Ended,
    /// The reader got this instead of more of the film. It goes on trying, and [`Link`] says how that goes.
    Trouble(Fault),
    /// Nobody can decode these pictures, or this sound.
    NoPicture(Fault), NoSound(Fault),
    /// Who decodes the pictures is somebody else now, and why. For the log.
    Decodes(String),
    /// Whether the sound of that stream has places overhead.
    Height { stream: usize, has: bool },
    /// Where the sound comes out.
    Sound(Format),
    /// A receiver doesn't take the film's own sound, so it is decoded here from now on.
    NoBits(Bits),
    /// Subtitles came, or can't be had.
    Words(Said),
    /// The graphics card is gone. Somebody has to give another one, and another window's home.
    Lost,
    /// The film's plane for the window, and its picture where there are no planes.
    #[cfg(windows)]
    Plane(pplay_show::Fresh),
    #[cfg(windows)]
    Texture(windows::Win32::Graphics::Direct3D11::ID3D11Texture2D),
}

/// Whoever shows the pictures, whatever it shows them on.
pub trait Shows: Send + Sync {
    fn set_film(&self, film: Option<pplay_show::Film>);
    fn feed(&self, lane: &Lane<Arc<Frame>>) -> Feed;
    fn play(&self, plays: bool);
    fn step(&self, pictures: u32);
    fn ring(&self);
    fn words_changed(&self);
    fn report(&self) -> Report;
}
impl<S: pplay_show::Screen + 'static> Shows for Show<S> where Show<S>: Send + Sync {
    fn set_film(&self, film: Option<pplay_show::Film>) { Show::set_film(self, film) }
    fn feed(&self, lane: &Lane<Arc<Frame>>) -> Feed { Show::feed(self, lane) }
    fn play(&self, plays: bool) { Show::play(self, plays) }
    fn step(&self, pictures: u32) { Show::step(self, pictures) }
    fn ring(&self) { Show::ring(self) }
    fn words_changed(&self) { Show::words_changed(self) }
    fn report(&self) -> Report { Show::report(self) }
}

/// Which way the film's sound goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Route { /// Decoded here, with what is overhead where the device can do that.
    #[default] Decoded, /// As it is in the film, to a receiver that decodes it. Options and speeds don't count then.
    Bits }

/// Somewhere else in the film.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Goal { pub to: Seconds, pub serial: Serial,
    /// How much sooner than that it may begin, where that saves waiting.
    pub before: Seconds }

/// How a film stands. All of it may be asked from any thread.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct State {
    /// The viewer wants it to play.
    pub plays: bool,
    /// It is open.
    pub is_open: bool,
    /// The first picture since opening or the last jump was shown.
    pub has_picture: bool,
    /// The download ran dry.
    pub is_dry: bool,
    pub has_ended: bool,
    /// It is open and ready, but nobody came to see it yet.
    pub is_held: bool,
}

#[derive(Default)]
pub(crate) struct Inside {
    pub state: State,
    /// Where a jump goes, until its picture is there, and where the film is opened.
    pub place: Seconds,
    /// The sound ran out, although pictures go on.
    pub sound_is_dry: bool,
    pub shown_over: bool, pub sound_over: bool,
    /// The film was moved on picture by picture, and the sound is still where it was.
    pub stepped: Option<Seconds>,
    /// Steps that were asked for while the film was on its way.
    pub steps: i32, pub stepped_to: Option<Seconds>,
    pub runs: bool, pub told_waits: Option<bool>,
    pub dry_count: u32,
    /// For the reader, which does it at its next step.
    pub goal: Option<Goal>,
    pub is_shown: bool,
}

/// One film, from opening to closing.
pub(crate) struct Run {
    pub number: u32,
    pub stop: Stop, pub link: Link, pub tray: std::sync::OnceLock<Tray>,
    pub about: std::sync::OnceLock<Arc<About>>,
    pub speaker: Speaker, pub clock: Clock,
    pub blocks: Lane<Block>,
    pub frames: std::sync::OnceLock<Lane<Arc<Frame>>>,
    pub inside: Mutex<Inside>,
    /// Which sound the app wants. `None`: it hasn't said so.
    pub heard: Mutex<Option<Heard>>,
    pub chosen: AtomicBool,
    pub route: Mutex<Route>,
    /// A receiver said no to all of the film's own sound, and may take a part of it.
    pub simpler: Mutex<Option<Bits>>,
    /// Every sound is read, whether it is heard or not, as all of them lie beside the pictures in the file.
    pub reads_all: AtomicBool,
    /// The film's sound and pictures were begun to be read, so that another sound means going back.
    pub is_reading: AtomicBool,
    pub height: bool,
    pub wish: Mutex<PictureWish>, pub card: Mutex<Option<Card>>, pub card_turn: AtomicU32,
    pub heights: Mutex<HashMap<usize, bool>>,
    pub sound: Mutex<Option<Format>>, pub way: Mutex<Option<pplay_decode::Way>>,
    pub adds_layer: AtomicBool,
    pub ear: Listening,
    pub me: Mutex<Weak<Core>>,
}

/// How loud voices are, for fitting subtitles. Only while somebody asks.
#[derive(Default)]
pub(crate) struct Listening { pub memory: Arc<Memory>, pub until: Mutex<Option<Instant>> }
impl Listening { pub fn is_on(&self) -> bool { held(&self.until).is_some_and(|until| Instant::now() < until) } }

pub(crate) type Tell = Arc<dyn Fn(u32, Event) + Send + Sync>;

pub(crate) struct Core {
    pub show: RwLock<Option<Arc<dyn Shows>>>,
    pub run: Mutex<Option<Arc<Run>>>,
    pub words: Words,
    pub tell: Tell,
}

impl Core {
    pub fn run(&self) -> Option<Arc<Run>> { held(&self.run).clone() }
    pub fn with_show(&self, what: impl FnOnce(&dyn Shows)) {
        if let Some(show) = &*self.show.read().unwrap_or_else(std::sync::PoisonError::into_inner) { what(&**show) }
    }
    pub fn tell(&self, run: &Run, event: Event) { if !run.stop.is_on() { (self.tell)(run.number, event) } }

    /// After anything that decides whether the film goes on.
    pub fn settle(&self, run: &Run, inside: &mut Inside) {
        let state = inside.state;
        let runs = state.plays && state.is_open && !state.is_held && state.has_picture && !state.is_dry && !state.has_ended;
        if runs != inside.runs {
            inside.runs = runs;
            if runs { run.speaker.play() } else { run.speaker.pause() }
            self.with_show(|show| show.ring());
        }
        let waits = !state.has_ended && (!state.has_picture || state.plays && (state.is_dry || inside.sound_is_dry));
        if inside.told_waits != Some(waits) { inside.told_waits = Some(waits); self.tell(run, Event::Waits(waits)) }
    }

    /// Everything that isn't the app may still have to be told that the film is elsewhere. `inside` stays locked, so that no second jump comes between.
    pub fn jump(&self, run: &Run, inside: &mut Inside, to: Seconds, before: Seconds) {
        let to = to.max(0.0);
        inside.place = to;
        (inside.state.has_picture, inside.state.has_ended, inside.state.is_dry) = (false, false, false);
        (inside.sound_is_dry, inside.shown_over, inside.sound_over, inside.stepped) = (false, false, false, None);
        // While it is being opened nobody reads any more for a jump. Whoever opens it looks at the place when that is done.
        if inside.state.is_open {
            inside.runs = false;
            run.speaker.pause();
            let serial = run.stop.serial().wrapping_add(1);
            inside.goal = Some(Goal { to, serial, before });
            run.stop.jumps();
            run.speaker.jump(Some(to), serial);
        }
        self.settle(run, inside);
    }

    /// The pictures go on or back by so many.
    pub fn step(&self, run: &Run, inside: &mut Inside, steps: i32) {
        if !inside.state.is_open || steps == 0 { return }
        if !inside.state.has_picture { inside.steps += steps; return }
        if steps > 0 { return self.with_show(|show| show.step(steps as u32)) }
        let (fps, length) = run.about.get().map_or((0.0, 0.0), |about| (about.fps, about.length));
        let mut shown = None;
        self.with_show(|show| shown = show.report().at);
        let now = inside.stepped.or(inside.stepped_to).unwrap_or_else(|| run.clock.now());
        let Some(to) = pplay_show::pace::step_to(steps, now, inside.stepped_to, shown, fps, length) else { return };
        self.jump(run, inside, to, 0.0);
        inside.stepped_to = Some(to);
    }

    /// The sound goes to where the pictures are.
    pub fn catch_up(&self, run: &Run, inside: &mut Inside) {
        inside.stepped_to = None;
        let Some(at) = inside.stepped.take() else { return };
        run.speaker.jump(Some(at), run.stop.serial());
        if let Some(tray) = run.tray.get() && matches!(tray.heard(), Heard::Stream(_)) { let heard = tray.heard(); self.hear(run, tray, heard, at) }
    }
    pub fn hear(&self, run: &Run, tray: &Tray, heard: Heard, at: Seconds) {
        tray.hear(heard, Some(at));
        // Whoever decodes may wait for room in there. It goes on, sees that something else is wanted, and throws the rest away.
        while let Ok(pplay_reel::Taken::Item(_)) = run.blocks.try_take() {}
    }

    /// Where the film is.
    pub fn place(&self, run: &Run) -> Seconds {
        let inside = held(&run.inside);
        if !inside.state.is_open || !inside.state.has_picture { return inside.place }
        if let Some(at) = inside.stepped { return at }
        if inside.stepped_to.is_some() && !inside.state.plays { return inside.place }
        let length = run.about.get().map_or(0.0, |about| about.length);
        if inside.state.has_ended && length > 0.0 { return length }
        let now = run.clock.now().max(0.0);
        if length > 0.0 { now.min(length) } else { now }
    }

    // What the threads say

    /// So much has to be there before a film goes on that ran dry. Each time it happens it is a little more.
    fn is_enough(&self, run: &Run, tray: &Tray) -> bool {
        if tray.has_ended() { return true }
        if tray.is_dry() { return false }
        let wanted = (3.0 + 2.0 * f64::from(held(&run.inside).dry_count.saturating_sub(1))).min(8.0);
        let at = self.place(run);
        // What nobody asks for won't come, so there is no reason to wait for it.
        run.link.buffered(at) >= wanted || !run.link.asking()
    }
    pub fn is_dry(&self, run: &Run) -> bool { held(&run.inside).state.is_dry }
    /// Called by the reader whenever there is more.
    pub fn may_flow(&self, run: &Run, tray: &Tray) {
        if !self.is_dry(run) || !self.is_enough(run, tray) { return }
        let mut inside = held(&run.inside);
        inside.state.is_dry = false;
        self.settle(run, &mut inside);
    }

    pub fn heard_speaker(&self, run: &Run, news: pplay_sound::News) {
        use pplay_sound::News;
        match news {
            News::Ready(_) => self.with_show(|show| show.ring()),
            News::Dry | News::Flows => {
                let mut inside = held(&run.inside);
                inside.sound_is_dry = news == News::Dry;
                self.settle(run, &mut inside);
                drop(inside);
                self.with_show(|show| show.ring());
            }
            News::Ended(serial) => if serial == run.stop.serial() { let mut inside = held(&run.inside); inside.sound_over = true; self.look_for_end(run, &mut inside) },
            News::Device(format) => { *held(&run.sound) = Some(format.clone()); self.tell(run, Event::Sound(format)) }
            News::NoBits(bits) => {
                let simpler = bits.simpler();
                if simpler.is_none() { *held(&run.route) = Route::Decoded }
                *held(&run.simpler) = simpler;
                if let Some(tray) = run.tray.get() { let at = self.place(run); self.hear(run, tray, tray.heard(), at) }
                self.tell(run, Event::NoBits(bits));
            }
        }
    }

    pub fn heard_show(&self, news: Shown) {
        let Some(run) = self.run() else { return };
        let run = &*run;
        match news {
            Shown::First { serial, at } => {
                if serial != run.stop.serial() { return }
                let mut inside = held(&run.inside);
                let is_step = inside.stepped_to.is_some();
                (inside.state.has_picture, inside.shown_over, inside.sound_over) = (true, false, false);
                // Without sound of its own the clock is where it was told to be, and not where the picture is.
                if is_step || !inside.state.plays { inside.place = at }
                self.settle(run, &mut inside);
                self.tell(run, Event::Picture { at });
                let steps = std::mem::take(&mut inside.steps);
                if steps != 0 { self.step(run, &mut inside, steps) }
            }
            Shown::Stepped { serial, at } => {
                if serial != run.stop.serial() { return }
                let mut inside = held(&run.inside);
                (inside.stepped, inside.stepped_to) = (Some(at), None);
                drop(inside);
                self.tell(run, Event::Stepped { at });
            }
            Shown::Starved(serial) => {
                let Some(tray) = run.tray.get() else { return };
                // If it is only the decoder that is too slow, the sound goes on, and pictures are left out.
                if serial != run.stop.serial() || !tray.is_dry() { return }
                let mut inside = held(&run.inside);
                if !inside.state.has_picture || inside.state.is_dry { return }
                inside.state.is_dry = true;
                inside.dry_count += 1;
                self.settle(run, &mut inside);
                drop(inside);
                // It may have come in this moment.
                self.may_flow(run, tray);
            }
            Shown::Ended(serial) => if serial == run.stop.serial() { let mut inside = held(&run.inside); inside.shown_over = true; self.look_for_end(run, &mut inside) },
            Shown::Lost => self.tell(run, Event::Lost),
            #[cfg(windows)]
            Shown::Plane(fresh) => self.tell(run, Event::Plane(fresh)),
            #[cfg(windows)]
            Shown::Picture(texture) => self.tell(run, Event::Texture(texture)),
        }
    }
    /// Both have to be through. Either can be longer than the other.
    fn look_for_end(&self, run: &Run, inside: &mut Inside) {
        let is_silent = !run.tray.get().is_some_and(|tray| matches!(tray.heard(), Heard::Stream(_)));
        if !inside.shown_over || !(inside.sound_over || is_silent) || inside.state.has_ended { return }
        (inside.state.has_ended, inside.state.plays) = (true, false);
        self.settle(run, inside);
        self.with_show(|show| show.play(false));
        self.tell(run, Event::Ended);
    }
}

/// How long the sound of a few blocks is, in milliseconds.
pub(crate) fn millis(block: &Block) -> usize { ((block.length() * 1000.0) as usize).max(1) }
/// So much decoded sound waits for the speaker.
pub(crate) const BLOCKS: usize = 300;
/// How long somebody who wants to know how loud voices are is taken to want that.
pub(crate) const LISTENS: Duration = Duration::from_secs(20);

/// Tells a core that may be gone by now.
pub(crate) fn when_there<T>(core: &Weak<Core>, what: impl FnOnce(&Core) -> T) -> Option<T> { core.upgrade().map(|core| what(&core)) }
