//! What Play would start, opened while the viewer still reads about it.

use super::{Coming, Showing, TitleRef};
use crate::core::{Core, CoreCommand, Phase, Resolved};
use crate::downloads::{DownloadGetter, Downloads};
use crate::player::tracks::TrackWishes;
use crate::player::{Heat, PlaybackSettings, PlayerItem, PlayerModel, Resume, device};
use crate::title::{DearData, SourceChoice, SourceChooser};
use pplay_base::{TaskSlot, clock, exec};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How a film is opened. Tests have a player of their own.
pub type OpenFilm = Box<dyn Fn(PlayerItem, Rc<TrackWishes>) -> Rc<PlayerModel>>;

/// Opens what Play would start while the viewer still reads about it, so that it starts at once. Only its first bytes are read: the player
/// waits with the rest. One film at a time, for a few minutes, and never where data or power are scarce.
pub struct FilmAhead {
    me: Weak<FilmAhead>,
    ready: RefCell<Option<Ready>>,
    asked: RefCell<Option<Asked>>,
    wanted: RefCell<Option<Wanted>>,
    /// The page that asked last. When two change places, nobody knows which one speaks first.
    owner: Cell<Option<u64>>,
    /// Since when the add-ons are being asked.
    asked_at: Cell<Option<Instant>>,
    /// How often the same was opened anew, because someone stays on its page for long.
    renewals: Cell<u32>,
    task: TaskSlot,
    open: OpenFilm,
    is_allowed: Box<dyn Fn() -> bool>,
}

pub struct Ready {
    pub title: TitleRef,
    pub choice: SourceChoice,
    pub resolved: Arc<Resolved>,
    pub model: Rc<PlayerModel>,
    pub wishes: Rc<TrackWishes>,
}

impl Ready {
    pub fn coming(self) -> Coming { Coming::new(self.title.played_id(), Some((self.choice, self.resolved)), Some(self.model)) }
}

#[derive(Clone, PartialEq)]
struct Asked { title: String, choice: Option<String> }

/// What the page on screen wants, also while nothing of it is open.
#[derive(Clone)]
struct Wanted { title: TitleRef, choice: Option<SourceChoice>, core: &'static Core }

impl FilmAhead {
    pub fn new() -> Rc<FilmAhead> { FilmAhead::with(Box::new(PlayerModel::usual), Box::new(FilmAhead::is_cheap)) }

    pub fn with(open: OpenFilm, is_allowed: Box<dyn Fn() -> bool>) -> Rc<FilmAhead> {
        Rc::new_cyclic(|me| FilmAhead {
            me: me.clone(), ready: RefCell::new(None), asked: RefCell::new(None), wanted: RefCell::new(None), owner: Cell::new(None), asked_at: Cell::new(None),
            renewals: Cell::new(0), task: TaskSlot::new(), open, is_allowed,
        })
    }

    pub fn is_cheap() -> bool { !DearData::shared().is_on() && !device().saves_power() && matches!(device().heat(), Heat::Nominal | Heat::Fair) }

    /// Call it as often as you like. Another title or source takes the place of the one before.
    /// - `choice`: what the title's page would play, or `None` to ask the add-ons for the best.
    /// - `owner`: the page that wants it, which is the only one that may take it back.
    pub fn prepare(&self, title: &TitleRef, choice: Option<&SourceChoice>, wait: Duration, owner: Option<u64>, core: &'static Core) {
        self.owner.set(owner);
        let next = Asked { title: title.played_id().to_owned(), choice: choice.map(|choice| choice.id().to_owned()) };
        if self.asked.borrow().as_ref() == Some(&next) { return }
        let is_same = self.wanted.borrow().as_ref()
            .is_some_and(|wanted| wanted.title.played_id() == title.played_id() && wanted.choice.as_ref().map(SourceChoice::id) == choice.map(SourceChoice::id));
        if !is_same { self.renewals.set(0) }
        self.drop_it();
        self.wanted.replace(None);
        // Which episode it is has to be known, or the player would be about something else than the film.
        if !(self.is_allowed)() || choice.is_none() && title.video.is_none() || Downloads::shared().finished(title).is_some() { return }
        self.asked.replace(Some(next));
        self.wanted.replace(Some(Wanted { title: title.clone(), choice: choice.cloned(), core }));
        let (me, title, choice) = (self.me.clone(), title.clone(), choice.cloned());
        self.task.start(async move {
            // Most pages are left again at once.
            exec::sleep(wait).await;
            if !me.upgrade().is_some_and(|ahead| (ahead.is_allowed)()) { return }
            let best = match choice {
                Some(choice) => choice,
                None => {
                    // The core has one title open at a time, and may be busy with another.
                    if DownloadGetter::shared().current.peek_with(Option::is_some) { return }
                    if !core.is_at(&title) || core.sources.peek_with(|sources| sources.as_ref().map(|sources| &sources.video) != title.video.as_ref()) {
                        core.send(CoreCommand::OpenTitle { r#type: title.r#type.clone(), id: title.id.clone(), video: title.video.clone() });
                    }
                    if let Some(ahead) = me.upgrade() { ahead.asked_at.set(Some(clock::now())) }
                    // One slow add-on isn't worth starting cold.
                    match Showing::best(&title, core, &Default::default(), 4.0).await.choice() { Some(best) => best, None => return }
                }
            };
            // Asking for one that isn't ready could make a service fetch it, which nobody wanted yet.
            if !SourceChooser::is_easy(&best) { return }
            let Ok(resolved) = core.resolve(best.id()).await else { return };
            let (Some(mut item), Some(ahead)) = (PlayerItem::of(&resolved.playback).filter(|item| item.magnet.is_none()), me.upgrade()) else { return };
            item.start = Resume::earlier(item.start, PlaybackSettings::goes_back());
            let wishes = TrackWishes::new(Some(&title.id), title.is_series());
            let model = (ahead.open)(item, wishes.clone());
            model.prepare();
            ahead.ready.replace(Some(Ready { title, choice: best, resolved, model, wishes }));
            drop(ahead);
            // Servers close what nobody reads, and links run out.
            exec::seconds(240.0).await;
            if let Some(ahead) = me.upgrade() { ahead.renew() }
        });
    }

    /// Whoever stays on the page for longer gets a new link, but not all night.
    fn renew(&self) {
        self.drop_it();
        if self.renewals.get() >= 3 { return }
        self.renewals.set(self.renewals.get() + 1);
        self.prepare_again();
    }

    fn prepare_again(&self) {
        let wanted = self.wanted.borrow().clone();
        let Some(wanted) = wanted.filter(|wanted| wanted.core.phase.peek() == Phase::Ready && !wanted.core.is_offline.peek()) else { return };
        self.prepare(&wanted.title, wanted.choice.as_ref(), Duration::from_secs(1), self.owner.get(), wanted.core);
    }

    /// What is open, if anything is.
    pub fn is_ready(&self) -> bool { self.ready.borrow().is_some() }

    /// How long the add-ons have been asked about it already. `None` for anything else.
    pub fn waited(&self, title: &TitleRef) -> Option<Duration> {
        let asked_at = self.asked_at.get()?;
        self.asked.borrow().as_ref().filter(|asked| asked.title == title.played_id()).map(|_| clock::now().saturating_duration_since(asked_at))
    }

    /// Hands it over, if it is what the viewer wants to see.
    pub fn take(&self, title: &TitleRef, choice: Option<&SourceChoice>) -> Option<Ready> {
        let ready = self.ready.borrow_mut().take_if(|ready| {
            ready.title.played_id() == title.played_id() && choice.is_none_or(|choice| choice.id() == ready.choice.id())
        })?;
        self.close();
        Some(ready)
    }

    pub fn close(&self) {
        self.drop_it();
        self.wanted.replace(None);
        self.owner.set(None);
    }

    /// For the page that asked. The next one may have been first.
    pub fn close_for(&self, owner: u64) { if self.owner.get() == Some(owner) { self.close() } }

    /// Closes it, and remembers what is wanted.
    fn drop_it(&self) {
        self.task.cancel();
        self.asked.replace(None);
        self.asked_at.set(None);
        let ready = self.ready.take();
        if let Some(ready) = ready { ready.model.close() }
    }
}
