//! What the app has of the player.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Instant;

use pplay_decode::{Card, PictureWish, Way};
use pplay_film::{About, Link, Source};
use pplay_reel::ff::Kind;
use pplay_reel::{Lane, Seconds, Stop, held};
use pplay_show::{News as Shown, Report, Screen, Show};
use pplay_sound::{Format, Look, Memory, Output, Speaker};
use pplay_words::{News as Said, Words};

use crate::core::{BLOCKS, Core, Event, Inside, LISTENS, Route, Run, Shows, State, millis};
use crate::threads;
use crate::tray::Heard;

/// How a film is opened. What the viewer changes later has a function of its own.
#[derive(Clone)]
pub struct Opening {
    /// `near` is where it begins.
    pub source: Source,
    pub plays: bool,
    /// It is opened and decoded up to its first pictures, but not shown or heard before [`Player::release`]: for a film that somebody may come to soon.
    pub is_held: bool,
    pub speed: f64, pub keeps_voices: bool,
    pub volume: f64, pub is_muted: bool,
    pub sound: Look, pub delay: Seconds,
    pub route: Route,
    /// Atmos and DTS:X are decoded with what is overhead.
    pub height: bool,
    pub pictures: PictureWish,
}
impl Opening {
    pub fn of(source: Source) -> Opening {
        Opening { source, plays: true, is_held: false, speed: 1.0, keeps_voices: true, volume: 1.0, is_muted: false, sound: Look::default(), delay: 0.0, route: Route::Decoded, height: true,
            pictures: PictureWish::default() }
    }
}

/// How exactly a jump has to land.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Jump { /// On this picture, or a few seconds before it where that saves a long wait.
    #[default] Exact, /// Somewhere near, and soon.
    Near, /// On this very picture, however long that takes.
    Picture }

/// How far before the place it may land. Finding the exact picture in what isn't loaded can take 20 seconds, as many films have one that stands by itself only
/// every 10.4 seconds. Never after the place, as that would miss what somebody went there for.
fn before(from: Seconds, to: Seconds, how: Jump, is_loaded: bool) -> Seconds {
    match how { Jump::Picture => 0.0, _ if is_loaded => 0.0, Jump::Exact => 5f64.min((to - from).abs() / 2.0), Jump::Near => 11f64.min((to - from).abs() / 2.0) }
}

type MakeOutput = Box<dyn Fn() -> Box<dyn Output> + Send>;

/// Plays one film after the other. All functions only note what is wanted and return at once. Dropping it ends the film and the thread that shows it.
pub struct Player<S: Screen + 'static> where Show<S>: Shows {
    core: Arc<Core>, show: Arc<Show<S>>, output: MakeOutput,
    number: AtomicU32, card: Mutex<Option<Card>>,
}

impl<S: Screen + 'static> Player<S> where Show<S>: Shows {
    /// - `show`: makes who shows the pictures, and is given whom that tells how it goes.
    /// - `output`: a way out for each film's sound.
    /// - `fonts`: folders with fonts of the app's own and of the viewer's.
    /// - `tell`: is called on any thread, so it must not wait for anything, nor call this.
    pub fn new(show: impl FnOnce(Box<dyn FnMut(Shown) + Send>) -> std::io::Result<Show<S>>, output: impl Fn() -> Box<dyn Output> + Send + 'static, fonts: Vec<PathBuf>,
               tell: impl Fn(u32, Event) + Send + Sync + 'static) -> std::io::Result<Player<S>> {
        let core = Arc::new_cyclic(|core: &std::sync::Weak<Core>| {
            let core = core.clone();
            let words = Words::new(fonts, move |news| {
                let Some(core) = core.upgrade() else { return };
                if news == Said::Changed { return core.with_show(|show| show.words_changed()) }
                if let Some(run) = core.run() { core.tell(&run, Event::Words(news)) }
            });
            Core { show: RwLock::new(None), run: Mutex::new(None), words, tell: Arc::new(tell) }
        });
        let weak = Arc::downgrade(&core);
        let show = Arc::new(show(Box::new(move |news| if let Some(core) = weak.upgrade() { core.heard_show(news) }))?);
        *core.show.write().unwrap_or_else(PoisonError::into_inner) = Some(show.clone());
        Ok(Player { core, show, output: Box::new(output), number: AtomicU32::new(0), card: Mutex::new(None) })
    }

    /// For what only that kind of screen can do.
    pub fn show(&self) -> &Show<S> { &self.show }
    /// The subtitles of the film that is open, and how they look.
    pub fn words(&self) -> &Words { &self.core.words }

    // Opening and closing

    /// Opens a film in place of the one before. Returns its number, which comes with each [`Event`] of it.
    pub fn open(&self, opening: Opening) -> u32 {
        self.close();
        let number = self.number.fetch_add(1, Ordering::Relaxed) + 1;
        let (stop, core) = (Stop::new(), Arc::downgrade(&self.core));
        let blocks = Lane::new(&stop, BLOCKS, millis);
        let run = Arc::new_cyclic(|me: &std::sync::Weak<Run>| {
            let (theirs, mine) = (core.clone(), me.clone());
            let speaker = Speaker::new(blocks.clone(), &stop, (self.output)(), move |news| if let (Some(core), Some(run)) = (theirs.upgrade(), mine.upgrade()) { core.heard_speaker(&run, news) });
            Run {
                number, link: Link::new(&opening.source), tray: Default::default(), about: Default::default(), clock: speaker.clock(), speaker, blocks: blocks.clone(), frames: Default::default(),
                inside: Mutex::new(Inside {
                    state: State { plays: opening.plays, is_held: opening.is_held, ..State::default() }, place: opening.source.near, ..Inside::default()
                }),
                heard: Mutex::new(None), chosen: Default::default(), route: Mutex::new(opening.route), simpler: Mutex::new(None), reads_all: Default::default(), is_reading: Default::default(),
                height: opening.height, wish: Mutex::new(opening.pictures.clone()), card: Mutex::new(held(&self.card).clone()), card_turn: AtomicU32::new(0), heights: Default::default(),
                sound: Mutex::new(None), way: Mutex::new(None), adds_layer: Default::default(), ear: Default::default(), me: Mutex::new(core.clone()), stop: stop.clone(),
            }
        });
        run.speaker.set_speed(opening.speed, opening.keeps_voices);
        run.speaker.set_volume(opening.volume);
        run.speaker.set_muted(opening.is_muted);
        run.speaker.set_look(opening.sound);
        run.speaker.set_delay(opening.delay);
        *held(&self.core.run) = Some(run.clone());
        self.core.settle(&run, &mut held(&run.inside));
        threads::start(&self.core, &run, opening.source);
        number
    }
    pub fn close(&self) {
        let Some(run) = held(&self.core.run).take() else { return };
        run.stop.turn_on();
        run.speaker.pause();
        self.show.set_film(None);
    }
    /// Somebody came to a film that was held until now.
    pub fn release(&self) {
        self.with(|run| {
            if !std::mem::take(&mut held(&run.inside).state.is_held) { return }
            threads::release(&self.core, run);
        });
    }
    /// The same film at an address of now.
    pub fn renew(&self, source: &Source) { self.with(|run| run.link.renew(source)); }

    fn with<T>(&self, what: impl FnOnce(&Arc<Run>) -> T) -> Option<T> { self.core.run().map(|run| what(&run)) }

    // Playing

    pub fn play(&self) {
        self.with(|run| {
            let mut inside = held(&run.inside);
            (inside.state.plays, inside.state.has_ended) = (true, false);
            self.core.catch_up(run, &mut inside);
            self.show.play(true);
            self.core.settle(run, &mut inside);
        });
    }
    pub fn pause(&self) {
        self.with(|run| {
            let mut inside = held(&run.inside);
            inside.state.plays = false;
            self.show.play(false);
            self.core.settle(run, &mut inside);
        });
    }
    /// Somewhere else, whether it plays or not. [`Event::Picture`] says when it is there.
    pub fn jump(&self, to: Seconds, how: Jump) {
        if !to.is_finite() { return }
        self.with(|run| {
            let length = self.length();
            // Right at the end there is no picture to land on, and no end to reach.
            let to = if length > 1.0 && how != Jump::Picture { to.min(length - 0.5) } else { to }.max(0.0);
            let from = self.core.place(run);
            let is_loaded = !run.link.repeats() && run.link.arriving() || to >= from && to <= from + run.link.buffered(from);
            let mut inside = held(&run.inside);
            (inside.stepped_to, inside.steps) = (None, 0);
            self.core.jump(run, &mut inside, to, before(from, to, how, is_loaded));
        });
    }
    /// So many pictures on, or back below 0. Only while it is paused.
    pub fn step(&self, pictures: i32) { self.with(|run| self.core.step(run, &mut held(&run.inside), pictures)); }
    /// The window can't be seen by anybody.
    pub fn hide(&self, hides: bool) { self.show.hide(hides) }

    // Sound

    /// Which of the film's streams is heard. Until somebody says so after [`Event::Opened`], none is.
    pub fn hear(&self, stream: Option<usize>) {
        self.with(|run| {
            let heard = match stream.filter(|stream| run.about.get().is_some_and(|about| about.streams.get(*stream).is_some_and(|one| one.kind == Kind::Sound))) { Some(stream) => Heard::Stream(stream), None => Heard::None };
            let Some(tray) = run.tray.get() else { return };
            if held(&run.heard).replace(heard) == Some(heard) { return }
            run.speaker.set_has_sound(heard != Heard::None);
            let at = self.core.place(run);
            self.core.hear(run, tray, heard, at);
            if heard == Heard::None || run.reads_all.load(Ordering::Acquire) || !run.is_reading.load(Ordering::Acquire) { return }
            // It wasn't read until now, so the film begins once more where it is.
            run.chosen.store(true, Ordering::Release);
            self.core.jump(run, &mut held(&run.inside), at, 0.0);
        });
    }
    /// Whether the film's sound goes to a receiver as it is.
    pub fn set_route(&self, route: Route) {
        self.with(|run| {
            if std::mem::replace(&mut *held(&run.route), route) == route { return }
            *held(&run.simpler) = None;
            if let Some(tray) = run.tray.get() && matches!(tray.heard(), Heard::Stream(_)) { let at = self.core.place(run); self.core.hear(run, tray, tray.heard(), at) }
        });
    }
    pub fn set_speed(&self, speed: f64, keeps_voices: bool) { self.with(|run| run.speaker.set_speed(speed, keeps_voices)); }
    pub fn set_volume(&self, volume: f64) { self.with(|run| run.speaker.set_volume(volume)); }
    pub fn set_muted(&self, is_muted: bool) { self.with(|run| run.speaker.set_muted(is_muted)); }
    pub fn fade(&self, to: f64) { self.with(|run| run.speaker.fade(to)); }
    pub fn set_sound(&self, look: Look) { self.with(|run| run.speaker.set_look(look)); }
    pub fn set_delay(&self, delay: Seconds) { self.with(|run| run.speaker.set_delay(delay)); }
    /// How loud voices were so far, and that somebody wants to know. It listens for a while from then on.
    pub fn listen(&self) -> Option<Arc<Memory>> { self.with(|run| { *held(&run.ear.until) = Some(Instant::now() + LISTENS); run.ear.memory.clone() }) }
    pub fn stop_listening(&self) { self.with(|run| *held(&run.ear.until) = None); }

    // Pictures

    /// Which graphics card decodes. After [`Event::Lost`] another one, and `None` for the processor.
    pub fn set_card(&self, card: Option<Card>) {
        *held(&self.card) = card.clone();
        self.with(|run| {
            *held(&run.card) = card;
            run.card_turn.fetch_add(1, Ordering::AcqRel);
            let at = self.core.place(run);
            let mut inside = held(&run.inside);
            if inside.state.is_open { self.core.jump(run, &mut inside, at, 0.0) }
        });
    }

    // How it stands

    pub fn state(&self) -> State { self.with(|run| held(&run.inside).state).unwrap_or_default() }
    pub fn place(&self) -> Seconds { self.with(|run| self.core.place(run)).unwrap_or(0.0) }
    pub fn length(&self) -> Seconds { self.about().map_or(0.0, |about| about.length) }
    /// Until where it can play on from here.
    pub fn loaded(&self) -> Seconds {
        self.with(|run| {
            let at = self.core.place(run);
            let end = at + run.link.buffered(at);
            let length = run.about.get().map_or(0.0, |about| about.length);
            if length > 0.0 { end.min(length) } else { end }
        }).unwrap_or(0.0)
    }
    pub fn about(&self) -> Option<Arc<About>> { self.with(|run| run.about.get().cloned()).flatten() }
    pub fn link(&self) -> Option<Link> { self.with(|run| run.link.clone()) }
    pub fn report(&self) -> Report { self.show.report() }
    pub fn way(&self) -> Option<Way> { self.with(|run| *held(&run.way)).flatten() }
    /// Dolby Vision's second layer is a part of the picture.
    pub fn adds_layer(&self) -> bool { self.with(|run| run.adds_layer.load(Ordering::Relaxed)).unwrap_or(false) }
    pub fn format(&self) -> Option<Format> { self.with(|run| held(&run.sound).clone()).flatten() }
    pub fn has_height(&self, stream: usize) -> bool { self.with(|run| held(&run.heights).get(&stream).copied().unwrap_or(false)).unwrap_or(false) }
}
impl<S: Screen + 'static> Drop for Player<S> where Show<S>: Shows {
    fn drop(&mut self) {
        self.close();
        // From here on only this has it, so the thread that shows ends with this, and not on itself.
        self.core.show.write().unwrap_or_else(PoisonError::into_inner).take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_lands_exactly_where_that_costs_nothing() {
        for (from, to, how, is_loaded, wanted) in [(0.0, 100.0, Jump::Exact, true, 0.0), (0.0, 100.0, Jump::Exact, false, 5.0), (0.0, 100.0, Jump::Near, false, 11.0),
            (100.0, 90.0, Jump::Exact, false, 5.0), (100.0, 96.0, Jump::Exact, false, 2.0), (100.0, 96.0, Jump::Near, true, 0.0), (100.0, 96.0, Jump::Picture, false, 0.0)] {
            assert_eq!(before(from, to, how, is_loaded), wanted);
        }
    }
}
