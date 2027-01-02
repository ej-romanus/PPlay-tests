//! The media keys, and the computer going to sleep.

use super::device::{MediaState, NowPlaying, device};
use super::player_model::{Phase, PlayerModel};
use super::{PlaybackSettings, SoundHold, SoundLeft, uptime};
use crate::core::Url;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What Windows gets from around the player.
#[derive(Clone, Default)]
pub struct LockScreen {
    /// Under the title, such as "S1 E2, Night Shift".
    pub detail: Option<String>,
    pub art: Option<Url>,
    /// `None` when nothing comes after this.
    pub on_next: Option<Rc<dyn Fn()>>,
}

/// A media key, a button of headphones, or what someone pressed beside the volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaKey { Play, Pause, Toggle, Forward, Back, Next, MoveTo(f64) }

pub struct SystemPlayback {
    model: Weak<PlayerModel>,
    /// What Windows was told last, and when. It counts on from there.
    told: Cell<Option<Told>>,
}

#[derive(Clone, Copy)]
struct Told { time: f64, speed: f64, at: f64 }

thread_local! {
    static HOLD: RefCell<SoundHold> = RefCell::new(SoundHold::default());
    /// Every film that is open, the last one at the end.
    static OPEN: RefCell<Vec<Weak<SystemPlayback>>> = const { RefCell::new(Vec::new()) };
}

fn films() -> Vec<Rc<SystemPlayback>> {
    OPEN.with_borrow_mut(|open| {
        open.retain(|one| one.strong_count() > 0);
        open.iter().filter_map(Weak::upgrade).collect()
    })
}

impl SystemPlayback {
    /// Another film or source takes over in a moment.
    pub fn expect_more() { HOLD.with_borrow_mut(|hold| hold.expects_more = true) }

    /// Nothing comes after all.
    pub fn let_go() { if HOLD.with_borrow_mut(SoundHold::let_go) { SystemPlayback::give_back() } }

    fn give_back() { device().show_playing(&MediaState::Stopped) }

    /// The computer goes to sleep.
    pub fn sleeps() {
        for model in films().iter().filter_map(|film| film.model.upgrade()) {
            model.pause();
            model.left();
        }
    }

    pub fn wakes() { films().iter().filter_map(|film| film.model.upgrade()).for_each(|model| model.returned()) }

    /// Another device has the sound, or may have.
    pub fn sound_moved() { films().iter().filter_map(|film| film.model.upgrade()).for_each(|model| model.look_at_output()) }

    /// - Returns: false if there is no film for it, or it can't do that now.
    pub fn pressed(key: MediaKey) -> bool {
        let Some(model) = films().last().and_then(|film| film.model.upgrade()) else { return false };
        if key == MediaKey::Next && !SystemPlayback::can_go_on(&model) { return false }
        if let Some(touched) = model.on_touch.get() { touched() }
        let step = PlaybackSettings::skip_step() as f64;
        match key {
            MediaKey::Play => model.play(),
            MediaKey::Pause => model.pause(),
            MediaKey::Toggle => model.toggle_play(),
            MediaKey::Forward => model.skip(step),
            MediaKey::Back => model.skip(-step),
            MediaKey::Next => if let Some(next) = model.lock_screen().on_next { next() },
            MediaKey::MoveTo(place) => model.drag(place, false),
        }
        true
    }

    /// Out of sight no film can start, so the one that plays would only end. On a television the next one is in sight.
    pub fn can_go_on(model: &PlayerModel) -> bool { !model.is_away() || model.on_television.peek() }

    pub(super) fn new(model: &Rc<PlayerModel>) -> Rc<SystemPlayback> {
        let this = Rc::new(SystemPlayback { model: Rc::downgrade(model), told: Cell::new(None) });
        HOLD.with_borrow_mut(|hold| hold.opens(&this));
        OPEN.with_borrow_mut(|open| open.push(Rc::downgrade(&this)));
        this.update();
        this
    }

    pub(super) fn stop(self: &Rc<Self>) {
        OPEN.with_borrow_mut(|open| open.retain(|one| !std::ptr::addr_eq(one.as_ptr(), Rc::as_ptr(self))));
        match HOLD.with_borrow_mut(|hold| hold.closes(self)) {
            // All this belongs to the next film, if that is there already.
            SoundLeft::NextHasIt => {}
            SoundLeft::Held => device().show_playing(&MediaState::Held),
            SoundLeft::Free => SystemPlayback::give_back(),
        }
    }

    /// Call whenever the film moved. Windows hears of it only if it has counted to somewhere else, such as after a wait for more of the film.
    pub(super) fn follow(&self) {
        let (Some(model), Some(told)) = (self.model.upgrade(), self.told.get()) else { return };
        if (told.time + told.speed * (uptime() - told.at) - model.time.peek()).abs() > 1.0 { self.update() }
    }

    /// Windows counts on by itself, so it only hears about changes.
    pub(super) fn update(&self) {
        let Some(model) = self.model.upgrade() else { return };
        // The next film has it already.
        if films().last().is_some_and(|last| !std::ptr::eq(Rc::as_ptr(last), self)) { return }
        let is_moving = !model.paused.peek() && model.phase.peek_with(|phase| *phase == Phase::Ready);
        let (around, time, speed) = (model.lock_screen(), model.time.peek(), model.choices.peek_with(|choices| choices.speed));
        self.told.set(Some(Told { time, speed: if is_moving { speed } else { 0.0 }, at: uptime() }));
        device().show_playing(&MediaState::Film(NowPlaying {
            title: model.item.peek_with(|item| item.title.clone()), detail: around.detail, art: around.art, time, duration: model.duration.peek(), speed, is_moving,
            has_next: around.on_next.is_some() && SystemPlayback::can_go_on(&model),
        }));
    }
}
