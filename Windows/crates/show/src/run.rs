//! What happens from one picture to the next. It decides everything and waits for nothing: whoever calls [`Stand::step`] is told when to call again. So all of it
//! is tested with made-up time, and the same runs on Windows with a graphics card and elsewhere with a [`Screen`] that only counts.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pplay_reel::{Fault, Frame, Lane, Seconds, Serial, Stop, Taken, held};
use pplay_words::Sheet;
use smallvec::SmallVec;

use crate::bell::Bell;
use crate::pace::{Clock, Epoch, Pace, Plan, SECOND, Tick, Turn};
use crate::seen::Tally;

/// How many pictures the showing thread keeps besides those in the lane: the one that is seen and the next ones. The decoder has to have room for them.
pub const HOLDS: usize = AHEAD + 1;
const AHEAD: usize = 2;
/// How long to wait before looking again at a clock that should run, or at a lane that should have something. Usually somebody rings long before.
const LOOKS_AGAIN: Tick = (0.05 * SECOND) as Tick;
/// When to draw once more where that is worth it.
const MOMENT: Tick = (0.1 * SECOND) as Tick;
/// How long a picture may still be due before one that changed is drawn in between, such as a still one of a slide show.
const LONG: Tick = (0.1 * SECOND) as Tick;

/// What is shown on.
pub trait Screen {
    /// What can be different about it: its size, its display, how the film looks.
    type Change: Send + 'static;
    /// Does it. Returns whether the picture has to be drawn once more for that.
    fn change(&mut self, change: Self::Change) -> bool;
    /// It can't show anything until somebody changes it.
    fn is_lost(&self) -> bool { false }
    /// How often the display draws, if that is another number than the last time, or another display.
    fn display(&mut self, now: Tick) -> Option<f64>;
    /// When it has something to do by itself, and doing it. Returns whether the picture has to be drawn once more.
    fn wakes(&self) -> Option<Tick> { None }
    fn woke(&mut self, _now: Tick) -> bool { false }

    /// A film begins, with pictures of that length, or goes.
    fn film(&mut self, _length: Option<Seconds>) {}
    /// It plays, and not only for the moment. Priority and such are only there then.
    fn plays(&mut self, _plays: bool) {}
    /// It belongs to this screen. Pictures that were made on a graphics card of before can't be shown.
    fn fits(&self, _frame: &Frame) -> bool { true }

    /// Whether another picture may be drawn. Once it was `true` it stays so until one is presented.
    fn has_room(&mut self) -> bool;
    /// Work ahead on one that comes later.
    fn prepare(&mut self, _frame: &Arc<Frame>) {}
    /// Returns whether it would look different a moment later, such as with a shader that is being compiled. While the film is paused it is drawn again then.
    fn draw(&mut self, frame: &Arc<Frame>, words: Option<&Sheet>) -> Result<bool, Fault>;
    /// A picture had to be left out.
    fn dropped(&mut self) {}
    /// What was drawn goes to the display. `at_once`: in place of all that still wait. Returns its number, for [`Screen::seen`].
    fn present(&mut self, at_once: bool) -> Result<u32, Fault>;
    /// The last one that came to the display, and when, if anybody knows.
    fn seen(&mut self, _period: f64) -> Option<(u32, Tick)> { None }
    /// How long the last one that is known took to draw, in ticks, and the work ahead on one. Each only once.
    fn took(&mut self) -> Option<Tick> { None }
    fn ahead(&mut self) -> Option<Tick> { None }
    /// Whether the display takes the film as it is, if anybody knows.
    fn is_direct(&self) -> Option<bool> { None }
    /// Something that came up meanwhile, for the app.
    fn news(&mut self) -> Option<News> { None }
}

/// A film to be shown.
pub struct Film {
    /// Whoever gives pictures rings [`Show::feed`](crate::Show::feed) after each, or nobody knows of them for a moment.
    pub pictures: Lane<Arc<Frame>>,
    pub stop: Stop,
    pub clock: Box<dyn Clock>,
    /// The words at a moment of the film. `None`: the same as before.
    pub words: Option<Box<dyn FnMut(Seconds) -> Option<Arc<Sheet>> + Send>>,
    /// Of one picture, as the file says it. 0 when it doesn't.
    pub length: Seconds,
}

pub enum Order<C> {
    Film(Option<Film>),
    /// The viewer wants it to play. Whether it does is what the clock says.
    Play(bool),
    /// Nobody can see it: nothing is drawn, and the film goes on.
    Hide(bool),
    /// So many pictures on, while it is paused.
    Step(u32),
    /// The same picture once more, because something about it is different.
    Again,
    /// Who hears of each picture.
    Watch(Option<Watches>),
    /// There are other words, also for the picture that is seen.
    Words,
    Change(C),
}

#[derive(Debug)]
pub enum News {
    /// The first picture after a jump is on its way to the display.
    First { serial: Serial, at: Seconds },
    /// One came because of [`Show::step`](crate::Show::step).
    Stepped { serial: Serial, at: Seconds },
    /// The next picture isn't there, although its time came. Once, until there is one again.
    Starved(Serial),
    /// The last picture had its time.
    Ended(Serial),
    /// The graphics card is another one, or gone. Nothing is shown until there is a new one, and pictures on the old one don't count.
    Lost,
    /// The film has another plane, which belongs into the window.
    #[cfg(windows)]
    Plane(crate::windows::Fresh),
    /// The newest picture, for a window without planes.
    #[cfg(windows)]
    Picture(windows::Win32::Graphics::Direct3D11::ID3D11Texture2D),
}

/// What is known about how it goes, for the statistics page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// The picture that is seen, and the jump it belongs to.
    pub at: Option<Seconds>, pub serial: Serial,
    pub tally: Tally,
    /// How long the graphics card needs for a picture with all that belongs to it, in seconds: usually, and the longest of the last few. 0 when nobody knows.
    pub took: f64, pub longest: f64,
    /// Whether the display takes the film as it is, or Windows puts the window together first, if anybody knows.
    pub is_direct: Option<bool>,
    /// Of the display and of the film, as far as it is known.
    pub hertz: f64, pub length: Seconds,
    /// How much faster the sound runs for the display.
    pub factor: f64,
    pub is_locked: bool, pub is_variable: bool, pub lead: i32,
    /// Times when the next picture wasn't there.
    pub starved: u64,
}

/// A picture that had its turn, for whoever wants to know of each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown { pub at: Seconds, pub serial: Serial, /// When the sound wanted it, and the refresh that it was meant for.
    pub wanted: Instant, pub due: Instant, /// When it was given to Windows.
    pub handed_over: Instant, /// When it was on the display, if anybody says so.
    pub seen: Option<Instant> }
pub type Watches = Box<dyn FnMut(Shown) + Send>;

/// When to call again: at a time, when the screen has room, and always when somebody rings.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Wait { pub until: Option<Tick>, pub room: bool }
impl Wait {
    fn at(until: Tick) -> Wait { Wait { until: Some(until), room: false } }
    fn by(self, other: Option<Tick>) -> Wait { Wait { until: match (self.until, other) { (Some(one), Some(two)) => Some(one.min(two)), (one, two) => one.or(two) }, ..self } }
}

/// How long pictures take. One that took very long says nothing about the next, so it is the middle one of a few.
#[derive(Clone, Copy, Debug, Default)]
struct Took { last: [Tick; 7], count: usize }
impl Took {
    fn add(&mut self, took: Tick) { self.last[self.count % 7] = took; self.count += 1 }
    fn usual(&self) -> Tick {
        let count = self.count.min(7);
        if count == 0 { return 0 }
        let mut all = self.last;
        all[..count].sort_unstable();
        all[count / 2]
    }
    fn longest(&self) -> Tick { self.last.into_iter().max().unwrap_or(0) }
}

struct Playing {
    film: Film,
    serial: Serial,
    next: VecDeque<Arc<Frame>>,
    is_prepared: bool,
    /// Nothing of this jump was shown yet.
    is_fresh: bool,
    has_ended: bool, told_end: bool,
    words: Option<Arc<Sheet>>,
    /// The next one is drawn, and waits for its time.
    is_drawn: bool,
    moves: bool, is_starved: bool,
    factor: f64,
}

/// A picture on its way to the display.
#[derive(Clone, Copy)]
struct Sent { number: u32, turn: Turn, handed: Tick, at: Seconds, serial: Serial }

pub struct Stand<S: Screen> {
    pub screen: S,
    epoch: Epoch,
    bell: Arc<Bell>,
    tell: Box<dyn FnMut(News) + Send>,
    board: Arc<std::sync::Mutex<Report>>,
    pace: Pace,
    hertz: f64,
    playing: Option<Playing>,
    front: Option<Arc<Frame>>,
    is_dirty: bool, is_hidden: bool, is_lost: bool, wants_to_play: bool,
    /// The picture would look different by then.
    again_at: Option<Tick>,
    steps: u32,
    took: Took, ahead: Took,
    on_the_way: VecDeque<Sent>,
    watches: Option<Watches>,
    starved: u64,
}

impl<S: Screen> Stand<S> {
    pub fn new(screen: S, epoch: Epoch, bell: Arc<Bell>, board: Arc<std::sync::Mutex<Report>>, tell: Box<dyn FnMut(News) + Send>) -> Stand<S> {
        Stand {
            screen, epoch, bell, tell, board, pace: Pace::new(0, 60.0, 0.0), hertz: 60.0, playing: None, front: None, is_dirty: false, is_hidden: false, is_lost: false,
            wants_to_play: false, again_at: None, steps: 0, took: Took::default(), ahead: Took::default(), on_the_way: VecDeque::with_capacity(16), watches: None, starved: 0,
        }
    }

    pub fn order(&mut self, order: Order<S::Change>, now: Tick) {
        match order {
            Order::Film(film) => self.set_film(film, now),
            Order::Play(plays) => {
                if plays != self.wants_to_play { self.screen.plays(plays && self.playing.is_some()) }
                self.wants_to_play = plays;
                if plays { self.steps = 0 }
            }
            Order::Hide(hides) if hides != self.is_hidden => {
                self.is_hidden = hides;
                self.pace.rested();
                self.forget_sent();
                if let Some(playing) = &mut self.playing { playing.is_drawn = false }
                self.is_dirty = !hides;
            }
            Order::Hide(_) => {}
            Order::Step(steps) => self.steps = self.steps.saturating_add(steps),
            Order::Watch(watches) => self.watches = watches,
            Order::Again => self.change_again(),
            Order::Words => {
                if let (Some(playing), Some(front)) = (&mut self.playing, &self.front) && playing.ask_words(front.at) { self.is_dirty = true; playing.is_drawn = false }
            }
            Order::Change(change) => {
                let differs = self.screen.change(change);
                self.is_lost &= self.screen.is_lost();
                if differs { self.change_again() }
            }
        }
    }
    fn change_again(&mut self) {
        self.is_dirty = true;
        if let Some(playing) = &mut self.playing { (playing.is_drawn, playing.is_prepared) = (false, false) }
    }

    fn set_film(&mut self, film: Option<Film>, now: Tick) {
        if let Some(playing) = self.playing.take() && playing.factor != 1.0 { playing.film.clock.lock_to(1.0); }
        (self.front, self.is_dirty, self.again_at, self.steps) = (None, false, None, 0);
        self.forget_sent();
        self.screen.film(film.as_ref().map(|film| film.length));
        self.screen.plays(film.is_some() && self.wants_to_play);
        let Some(film) = film else { *held(&self.board) = Report::default(); return };
        if let Some(hertz) = self.screen.display(now) { self.hertz = hertz }
        self.pace = Pace::new(now, self.hertz, film.length);
        (self.took, self.ahead, self.starved) = (Took::default(), Took::default(), 0);
        film.stop.wakes(&self.bell);
        self.playing = Some(Playing {
            serial: film.stop.serial(), film, next: VecDeque::with_capacity(AHEAD + 1), is_prepared: false, is_fresh: true, has_ended: false, told_end: false, words: None, is_drawn: false,
            moves: false, is_starved: false, factor: 1.0,
        });
    }

    /// A refresh that somebody watched.
    pub fn refreshed(&mut self, at: Tick) { self.pace.refreshed(at) }

    /// Does all that is to be done now.
    pub fn step(&mut self, now: impl Fn() -> Tick) -> Wait {
        let begins = now();
        if self.screen.wakes().is_some_and(|at| at <= begins) && self.screen.woke(begins) { self.change_again() }
        if let Some(hertz) = self.screen.display(begins) { self.hertz = hertz; self.pace.set_display(begins, hertz); self.forget_sent() }
        let wait = loop { if let Some(wait) = self.turn(&now) { break wait } };
        wait.by(self.screen.wakes())
    }

    /// One thing. `None`: there may be more to do at once.
    fn turn(&mut self, now: &impl Fn() -> Tick) -> Option<Wait> {
        let Some(playing) = &self.playing else { return Some(Wait::default()) };
        if playing.film.stop.is_on() { self.set_film(None, now()); return Some(Wait::default()) }
        let serial = playing.film.stop.serial();
        if serial != playing.serial { self.forget_sent() }
        let Some(playing) = &mut self.playing else { return Some(Wait::default()) };
        if serial != playing.serial {
            playing.next.clear();
            (playing.serial, playing.is_fresh, playing.has_ended, playing.told_end, playing.is_drawn, playing.is_prepared) = (serial, true, false, false, false, false);
            self.pace.jumped();
            self.pace.set_may_lock(true);
            self.steps = 0;
        }
        playing.fill(&self.screen, &self.bell);

        let mut moves = false;
        let reading = playing.film.clock.read();
        if reading.serial == serial {
            self.pace.read(reading.at, self.epoch.tick(reading.when), reading.speed, reading.moves);
            moves = reading.moves;
        }
        if moves != playing.moves { playing.moves = moves; self.pace.rested() }
        let now_is = now();
        self.hear(now_is);
        // Somebody has to say when it goes on. For the case that nobody does, this looks again.
        let idle = Wait { until: (self.wants_to_play && !self.is_lost).then_some(now_is + LOOKS_AGAIN), room: false };
        if self.is_lost { return Some(idle) }
        if self.is_hidden { return Some(self.pass_by(now_is, moves, idle)) }

        let Some(playing) = &mut self.playing else { return Some(Wait::default()) };
        let Some(next) = playing.next.front().cloned() else {
            if playing.has_ended {
                let over = self.front.as_ref().filter(|_| moves && !playing.told_end).and_then(|front| self.pace.when(front.at + front.length));
                if let Some(over) = over && over > now_is { return self.again_or(Wait::at(over), now) }
                // Somebody who paused on the last picture isn't through with the film.
                if !playing.told_end && (moves || self.wants_to_play) { playing.told_end = true; (self.tell)(News::Ended(serial)) }
                return self.again_or(Wait::default(), now)
            }
            if moves && !playing.is_fresh && !playing.is_starved { playing.is_starved = true; self.starved += 1; (self.tell)(News::Starved(serial)) }
            return self.again_or(idle, now)
        };
        playing.is_starved = false;
        if playing.is_fresh || (self.steps > 0 && !moves) {
            // It is what the viewer waits for, so it comes as soon as it can, also while the film is paused.
            if !self.screen.has_room() { return Some(Wait { until: Some(now_is + LOOKS_AGAIN), room: true }) }
            let is_first = playing.is_fresh;
            if self.draw(&next, now) && self.hand_over(None, now) {
                if !is_first { self.steps -= 1 }
                let at = next.at;
                (self.tell)(if is_first { News::First { serial, at } } else { News::Stepped { serial, at } });
            } else if let Some(playing) = &mut self.playing && !self.is_lost { playing.forget_next(); }
            return None
        }
        // What is drawn is shown. Else a slow computer, where a newer one always comes before this one had its turn, would show hardly any.
        let after = playing.next.get(1).filter(|_| !playing.is_drawn).map(|frame| frame.at);
        let (is_drawn, took) = (playing.is_drawn, if playing.is_drawn { 0 } else { self.took.usual() });
        let turn = match self.pace.plan(now_is, next.at, after, took) {
            // Its clock stands, and this one is ready for when it goes on.
            Plan::Stands => { self.prepare(); return self.again_or(idle, now) }
            Plan::Drop => { self.pace.dropped(); self.screen.dropped(); playing.forget_next(); return None }
            Plan::Show(turn) => turn,
        };
        // A timer is never earlier than it should be, but what it counts in may be rounded.
        let soon = now_is + 1000;
        if is_drawn {
            if turn.hand_over > soon { return Some(Wait::at(turn.hand_over)) }
            self.hand_over(Some(turn), now);
            return None
        }
        let begin = turn.begin(took, self.pace.period());
        if begin > soon && !turn.is_late {
            self.prepare();
            return if begin - now_is > LONG { self.again_or(Wait::at(begin), now) } else { Some(Wait::at(begin)) }
        }
        // Until then it may be another one's turn.
        if !self.screen.has_room() { return Some(Wait { until: Some(turn.due.max(now_is + 10_000)), room: true }) }
        if !self.draw(&next, now) {
            if let Some(playing) = &mut self.playing && !self.is_lost { self.pace.dropped(); playing.forget_next(); }
            return None
        }
        // So near that another wakeup isn't worth it. Windows takes the one before long before that.
        let near = (self.pace.period() / 6.0).min(0.0025 * SECOND) as Tick;
        if turn.hand_over - now() <= near { self.hand_over(Some(turn), now); } else if let Some(playing) = &mut self.playing { playing.is_drawn = true }
        None
    }

    /// The picture that is seen, once more if something about it is different, and otherwise the wait.
    fn again_or(&mut self, mut wait: Wait, now: &impl Fn() -> Tick) -> Option<Wait> {
        if let Some(at) = self.again_at { if at <= now() { self.is_dirty = true } else { wait = wait.by(Some(at)) } }
        if !self.is_dirty { return Some(wait) }
        let Some(front) = self.front.clone().filter(|front| self.screen.fits(front)) else { self.is_dirty = false; return Some(wait) };
        if !self.screen.has_room() { return Some(Wait { until: wait.until, room: true }) }
        self.again_at = None;
        if self.draw(&front, now) { self.present(true, now); }
        self.is_dirty = false;
        None
    }

    fn prepare(&mut self) {
        if let Some(playing) = &mut self.playing && !playing.is_prepared && let Some(next) = playing.next.front() { playing.is_prepared = true; self.screen.prepare(next) }
    }

    fn draw(&mut self, frame: &Arc<Frame>, now: &impl Fn() -> Tick) -> bool {
        let Some(playing) = &mut self.playing else { return false };
        playing.ask_words(frame.at);
        let result = self.screen.draw(frame, playing.words.as_deref());
        let Some(wants_again) = self.worked(result) else { return false };
        self.again_at = wants_again.then(|| now() + MOMENT);
        true
    }
    fn present(&mut self, at_once: bool, now: &impl Fn() -> Tick) -> Option<(u32, Tick)> {
        let result = self.screen.present(at_once);
        while let Some(news) = self.screen.news() { (self.tell)(news) }
        self.worked(result).map(|number| (number, now()))
    }
    fn worked<T>(&mut self, result: Result<T, Fault>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(Fault::Lost) => { if !self.is_lost { self.is_lost = true; (self.tell)(News::Lost) } None }
            // One picture less, and the film goes on.
            Err(fault) => { log::warn!("a picture wasn't shown: {fault}"); None }
        }
    }

    /// The next picture goes to the display and becomes the one that is seen.
    fn hand_over(&mut self, turn: Option<Turn>, now: &impl Fn() -> Tick) -> bool {
        let Some((number, at)) = self.present(turn.is_none(), now) else {
            if let Some(playing) = &mut self.playing && !self.is_lost { playing.forget_next(); if turn.is_some() { self.pace.dropped() } }
            return false
        };
        if let Some(turn) = turn {
            self.pace.presented(&turn, at);
            if self.on_the_way.len() == 16 && let Some(sent) = self.on_the_way.pop_front() { self.tell_of(&sent, None) }
            if let Some(next) = self.playing.as_ref().and_then(|playing| playing.next.front()) {
                self.on_the_way.push_back(Sent { number, turn, handed: at, at: next.at, serial: next.serial });
            }
        } else { self.pace.tally.presented += 1 }
        let Some(playing) = &mut self.playing else { return true };
        self.front = playing.forget_next();
        (self.is_dirty, playing.is_fresh) = (false, false);
        let factor = self.pace.factor();
        if factor != playing.factor {
            playing.factor = factor;
            // The sound goes to a receiver as it is, or there is another reason.
            if !playing.film.clock.lock_to(factor) { self.pace.set_may_lock(false); playing.factor = 1.0; playing.film.clock.lock_to(1.0); }
        }
        self.write_down();
        true
    }

    /// What came to the display since.
    fn hear(&mut self, now: Tick) {
        if let Some(took) = self.screen.took() { self.took.add(took) }
        if let Some(ahead) = self.screen.ahead() { self.ahead.add(ahead) }
        if self.on_the_way.is_empty() { return }
        let Some((number, at)) = self.screen.seen(self.pace.period()) else { return };
        while let Some(sent) = self.on_the_way.front().copied() {
            let ahead = sent.number.wrapping_sub(number) as i32;
            if ahead > 0 { break }
            self.on_the_way.pop_front();
            if ahead == 0 { self.pace.seen(&sent.turn, sent.handed, at, now.max(at)) }
            self.tell_of(&sent, (ahead == 0).then_some(at));
        }
    }
    fn tell_of(&mut self, sent: &Sent, seen: Option<Tick>) {
        let Some(watches) = &mut self.watches else { return };
        let moment = |at: Tick| self.epoch.0 + Duration::from_nanos(at.max(0) as u64 * 100);
        watches(Shown { at: sent.at, serial: sent.serial, wanted: moment(sent.turn.wanted), due: moment(sent.turn.due), handed_over: moment(sent.handed), seen: seen.map(moment) });
    }
    /// Nothing can be said about those any more.
    fn forget_sent(&mut self) { while let Some(sent) = self.on_the_way.pop_front() { self.tell_of(&sent, None) } }

    /// Nobody sees it. Pictures go as their time comes, a few at once, so that this thread hardly wakes.
    fn pass_by(&mut self, now: Tick, moves: bool, idle: Wait) -> Wait {
        let Some(playing) = &mut self.playing else { return Wait::default() };
        if playing.is_fresh && let Some(at) = playing.next.front().map(|next| next.at) {
            // Whoever waits for the first picture before the sound begins must not wait for ever.
            self.front = playing.forget_next();
            playing.is_fresh = false;
            let serial = playing.serial;
            (self.tell)(News::First { serial, at });
        }
        if !moves {
            // The sound may be over before the pictures are.
            if playing.has_ended && playing.next.is_empty() && self.wants_to_play && !playing.told_end { playing.told_end = true; (self.tell)(News::Ended(playing.serial)) }
            return idle
        }
        let heard = self.pace.film_at(now).unwrap_or(0.0);
        while playing.next.front().is_some_and(|next| next.at <= heard) { self.front = playing.forget_next(); playing.fill(&self.screen, &self.bell) }
        if let Some(last) = playing.next.back() { return self.pace.when(last.at).map_or(idle, |when| Wait::at(when.max(now + 10_000))) }
        if !playing.has_ended { return idle }
        let over = self.front.as_ref().and_then(|front| self.pace.when(front.at + front.length)).unwrap_or(now);
        if over > now { return Wait::at(over) }
        if !playing.told_end { playing.told_end = true; (self.tell)(News::Ended(playing.serial)) }
        Wait::default()
    }

    fn write_down(&mut self) {
        let pace = &self.pace;
        *held(&self.board) = Report {
            at: self.front.as_ref().map(|front| front.at), serial: self.front.as_ref().map_or(0, |front| front.serial), tally: pace.tally,
            took: (self.took.usual() + self.ahead.usual()) as f64 / SECOND, longest: (self.took.longest() + self.ahead.longest()) as f64 / SECOND,
            is_direct: self.screen.is_direct(), hertz: pace.hertz(), length: pace.length(), factor: pace.factor(),
            is_locked: pace.is_locked(), is_variable: pace.is_variable(), lead: pace.lead(), starved: self.starved,
        };
    }
    pub fn front(&self) -> Option<&Arc<Frame>> { self.front.as_ref() }
}

impl Playing {
    fn fill(&mut self, screen: &impl Screen, bell: &Bell) {
        while self.next.len() < AHEAD && !self.has_ended {
            let mut taken = self.film.pictures.try_take();
            if matches!(taken, Ok(Taken::Nothing)) {
                // From here on whoever gives one rings. It may have come just before.
                bell.is_hungry(true);
                taken = self.film.pictures.try_take();
            }
            match taken {
                Ok(Taken::Item(frame)) => if frame.serial == self.serial && screen.fits(&frame) { self.next.push_back(frame) },
                Ok(Taken::End) => self.has_ended = true,
                _ => break,
            }
        }
        if self.next.len() >= AHEAD { bell.is_hungry(false) }
    }
    fn forget_next(&mut self) -> Option<Arc<Frame>> { (self.is_drawn, self.is_prepared) = (false, false); self.next.pop_front() }
    /// Returns whether there are others.
    fn ask_words(&mut self, at: Seconds) -> bool {
        let Some(sheet) = self.film.words.as_mut().and_then(|ask| ask(at)) else { return false };
        // None before and none now looks the same.
        let is_other = !sheet.patches.is_empty() || self.words.as_ref().is_some_and(|words| !words.patches.is_empty());
        self.words = Some(sheet);
        is_other
    }
}

/// Takes what was ordered, steps, sleeps, until the handle is gone.
pub(crate) fn stand<S: Screen>(mut stand: Stand<S>, orders: &crate::Orders<S::Change>, mut sleep: impl FnMut(&mut S, &Bell, Wait)) {
    let mut taken: SmallVec<[Order<S::Change>; 8]> = SmallVec::new();
    let epoch = stand.epoch;
    loop {
        if orders.take(&mut taken) { break }
        for order in taken.drain(..) { stand.order(order, epoch.now()) }
        for at in orders.refreshes() { stand.refreshed(epoch.tick(at)) }
        let wait = stand.step(|| epoch.now());
        sleep(&mut stand.screen, &orders.bell, wait);
    }
    stand.set_film(None, epoch.now());
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
