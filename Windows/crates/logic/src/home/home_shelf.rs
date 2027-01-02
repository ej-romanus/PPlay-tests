//! Decides what Home shows, from the core and from what was saved last time.

use super::{Charts, HomeFeatured, HomeKept, HomeKind, HomeNow, HomeOrder, HomeShown, Row};
use crate::core::{Core, CoreCommand, Described, LoadState, Phase, Poster};
use crate::library::Keeping;
use crate::platform::KeptFile;
use pplay_base::signal::{Effect, untracked};
use pplay_base::{Signal, TaskSlot, exec, places, shared, spawn};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// What one page of Home shows: everything, or films or series alone. Each changes only when that part of the page does.
#[derive(Default)]
pub struct HomePart {
    pub featured: Signal<Option<HomeFeatured>>,
    /// Beside it, for a finger to turn to.
    pub others: Signal<Arc<Vec<HomeFeatured>>>,
    pub kept: Signal<Arc<Vec<HomeKept>>>,
    pub rows: Signal<Arc<Vec<Row>>>,
    /// Waits in the library.
    pub to_watch: Signal<Arc<Vec<Poster>>>,
}

impl HomePart {
    pub fn is_empty(&self) -> bool { self.featured.with(Option::is_none) && self.kept.with(|kept| kept.is_empty()) && self.rows.with(|rows| rows.is_empty()) }

    fn show(&self, next: &HomeShown) {
        self.featured.set(next.featured_card());
        self.others.set(Arc::new(next.other_cards()));
        self.kept.set(Arc::new(next.kept_cards()));
        self.rows.set(Arc::new(next.rows_below()));
        self.to_watch.set(next.to_watch.clone().unwrap_or_default());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfState {
    /// For the very first time, with nothing to show yet.
    Loading,
    Showing,
    /// There is nothing to show, and nothing on the way.
    Offline,
    Failed,
    Empty,
}

pub struct HomeShelf {
    pub state: Signal<ShelfState>,
    whole: HomePart,
    films: HomePart,
    series: HomePart,
    /// An add-on gives sources. Without one there is only something to read.
    pub can_play: Signal<bool>,
    pub order: Signal<HomeOrder>,

    file: Rc<KeptFile<HomeShown>>,
    shown: RefCell<Option<Arc<HomeShown>>>,
    saved: RefCell<Option<Arc<HomeShown>>>,
    saving: TaskSlot,
    core: Cell<Option<&'static Core>>,
    looking: RefCell<Option<Effect>>,
    latest: RefCell<Option<HomeNow>>,
    alone: RefCell<Vec<HomeKind>>,
    described: RefCell<Vec<Described>>,
    /// Of the title that a pointer rests on, or of those in front of the viewer.
    more: RefCell<Vec<Described>>,
    has_opened_board: Cell<bool>,
    /// The first rows were asked for, before the page has them in sight.
    has_asked_for_rows: Cell<bool>,
    was_offline: Cell<bool>,
    is_covered: Cell<bool>,
    /// Something changed under the film.
    is_due: Cell<bool>,
}

shared!(HomeShelf);

impl HomeShelf {
    fn new() -> HomeShelf {
        #[cfg(debug_assertions)]
        if crate::core::Demo::is_on() { return HomeShelf::with(crate::core::Demo::folder().join("Home.json")) }
        HomeShelf::with(places::cache().join("Home.json"))
    }

    /// It opens with what the file has. That is read right here, as nothing can be shown before it.
    pub fn with(file: PathBuf) -> HomeShelf {
        let saved = HomeShown::read(&file).map(Arc::new);
        let shelf = HomeShelf {
            state: Signal::new(ShelfState::Loading), whole: HomePart::default(), films: HomePart::default(), series: HomePart::default(),
            can_play: Signal::new(true),
            order: Signal::new(HomeOrder::saved()), file: KeptFile::new(file), shown: RefCell::new(saved.clone()), saved: RefCell::new(saved.clone()),
            saving: TaskSlot::new(),
            core: Cell::default(), looking: RefCell::default(), latest: RefCell::default(), alone: RefCell::default(), described: RefCell::default(),
            more: RefCell::default(),
            has_opened_board: Cell::default(), has_asked_for_rows: Cell::default(), was_offline: Cell::default(), is_covered: Cell::default(),
            is_due: Cell::default(),
        };
        if let Some(saved) = &saved { shelf.show(saved) }
        if shelf.whole.featured.peek_with(Option::is_some) { shelf.state.set(ShelfState::Showing) }
        shelf
    }

    pub fn featured(&self) -> Option<HomeFeatured> { self.whole.featured.get() }
    pub fn rows(&self) -> Arc<Vec<Row>> { self.whole.rows.get() }
    /// The first few posters.
    pub fn posters(&self) -> Vec<url::Url> { self.whole.rows.with(|rows| rows.iter().flat_map(|row| row.items.iter()).filter(|poster| poster.shape == crate::core::PosterShape::Poster).filter_map(|poster| poster.poster.clone()).take(3).collect()) }

    // From the core

    pub fn follow(&'static self, core: &'static Core) {
        if self.core.get().is_some_and(|known| std::ptr::eq(known, core)) { return }
        self.core.set(Some(core));
        self.look();
    }

    /// A film lies over Home. Each pause changes the library, just when the controls should answer at once, and nobody sees Home then.
    pub fn cover(&'static self, is_covered: bool) {
        self.is_covered.set(is_covered);
        if !is_covered && self.is_due.replace(false) { self.look() }
    }

    /// Looks again after each change. Changes come in bursts, and are then read once.
    fn look(&'static self) {
        let Some(core) = self.core.get() else { return };
        let is_first = Cell::new(true);
        let effect = Effect::new(move || {
            // Then nothing is followed any more, until the film is gone.
            if !is_first.replace(false) && self.is_covered.get() { return self.is_due.set(true) }
            let now = Keeping::shared().forgetting.with(|forgetting| HomeNow::of(core, forgetting));
            if let Some(now) = now { untracked(|| self.take(now)) }
        });
        self.looking.replace(Some(effect));
    }

    pub fn part(&self, only: Option<HomeKind>) -> &HomePart {
        match only {
            None => &self.whole,
            Some(HomeKind::Films) => &self.films,
            Some(HomeKind::Series) => &self.series,
        }
    }

    /// The viewer went to films or series alone, whose featured title nobody has asked about yet.
    pub fn look_into(&'static self, kind: HomeKind) {
        if self.alone.borrow().contains(&kind) { return }
        self.alone.borrow_mut().push(kind);
        self.take_again();
    }

    fn take_again(&'static self) {
        let latest = self.latest.borrow().clone();
        if let Some(latest) = latest { self.take(latest) }
    }

    fn take(&'static self, mut now: HomeNow) {
        let Some(core) = self.core.get() else { return };
        (now.alone, now.order) = (self.alone.borrow().clone(), self.order.peek());
        let before = self.shown.borrow().clone();
        let next = Arc::new(HomeShown::new(&now, before.as_deref()));
        if before.as_ref().is_some_and(|before| before.owner != next.owner) { self.forget() }
        if before.as_ref() != Some(&next) {
            self.shown.replace(Some(next.clone()));
            self.show(&next);
        }
        self.state.set(state(&next, &now));

        if now.board.is_empty() && !self.has_opened_board.replace(true) { core.send(CoreCommand::OpenBoard {}) }
        if !self.has_asked_for_rows.get() && next.rows.iter().any(|row| row.place.is_some()) {
            self.has_asked_for_rows.set(true);
            for place in HomeShown::ahead(None, &next.rows, 3) { core.send(CoreCommand::ShowRows { from: place, to: place }) }
        }
        // The core asks for failed rows again by itself once there is a connection, but not when only a title's details failed.
        if self.was_offline.replace(now.is_offline) && !now.is_offline && now.about.iter().any(|about| about.state == LoadState::Failed)
            && !now.board.iter().any(|row| row.state == LoadState::Failed) { core.refresh() }
        self.latest.replace(Some(now));
        self.describe();
        self.save();
    }

    fn show(&self, next: &HomeShown) {
        self.whole.show(next);
        self.films.show(&next.only(HomeKind::Films));
        self.series.show(&next.only(HomeKind::Series));
        self.can_play.set(next.can_play);
    }

    /// More titles than Home itself needs to know about. The answer is among the core's `about`.
    pub fn tell_more(&self, titles: Vec<Described>) {
        self.more.replace(titles);
        self.describe();
    }

    /// Once more for those that failed. The core only asks again for what it had let go of.
    pub fn ask_again(&self, ids: &FxHashSet<String>) {
        let Some(core) = self.core.get() else { return };
        let described = self.described.borrow();
        let rest: Vec<Described> = described.iter().filter(|title| !ids.contains(&title.id)).cloned().collect();
        if rest.len() == described.len() { return }
        core.send(CoreCommand::Describe { titles: rest });
        core.send(CoreCommand::Describe { titles: described.clone() });
    }

    fn describe(&self) {
        let mut wanted = self.shown.borrow().as_ref().map(|shown| shown.wanted(&self.alone.borrow())).unwrap_or_default();
        let more: Vec<Described> = self.more.borrow().iter().filter(|title| !wanted.iter().any(|one| one.id == title.id && one.r#type == title.r#type))
            .cloned().collect();
        wanted.extend(more);
        if wanted.is_empty() || wanted == *self.described.borrow() { return }
        self.described.replace(wanted.clone());
        if let Some(core) = self.core.get() { core.send(CoreCommand::Describe { titles: wanted }) }
    }

    // Asked for by the viewer

    pub fn arrange(&'static self, order: HomeOrder) {
        order.save();
        self.order.set(order);
        self.take_again();
    }

    pub fn refresh(&self) {
        let Some(core) = self.core.get().filter(|core| core.phase.peek() == Phase::Ready) else { return };
        core.refresh();
        spawn(Charts::shared().look(true));
    }

    /// Waits for the rows too, for as long as someone likes to look at a spinner.
    pub async fn refresh_and_wait(&self) {
        self.refresh();
        for _ in 0..30 {
            exec::millis(200).await;
            if !self.core.get().is_some_and(|core| core.board.peek_with(|rows| rows.iter().any(|row| row.state == LoadState::Loading))) { return }
        }
    }

    // Saving

    fn save(&'static self) {
        let Some(next) = self.shown.borrow().as_ref().map(|shown| shown.lasting()) else { return };
        if self.saved.borrow().as_deref() == Some(&next) { return }
        self.saving.start(async move {
            exec::seconds(1.0).await;
            let next = Arc::new(next);
            self.saved.replace(Some(next.clone()));
            self.file.write(next);
        });
    }

    /// What the last account watched is nobody else's to see.
    fn forget(&self) {
        self.saving.cancel();
        self.saved.replace(None);
        self.has_asked_for_rows.set(false);
        self.file.remove();
    }
}

fn state(shown: &HomeShown, now: &HomeNow) -> ShelfState {
    if shown.featured.is_some() { return ShelfState::Showing }
    if !shown.rows.is_empty() || now.board.is_empty() && now.gives_rows { return ShelfState::Loading }
    if now.is_offline { return ShelfState::Offline }
    if now.board.iter().any(|row| row.state == LoadState::Failed) { ShelfState::Failed } else { ShelfState::Empty }
}
