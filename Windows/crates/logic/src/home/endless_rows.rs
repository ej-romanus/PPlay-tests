//! The rows that Home makes by itself. There are always a few more than someone has scrolled to.

use super::row_maker::{MadeRow, RowMaker, RowsFor};
use super::{Charts, HomeIdea, HomeKept, HomeKind, HomeShown, Opinions, Thumb};
use crate::core::{Core, Poster};
use crate::letterboxd::{Letterboxd, SeenTitles};
use crate::taste::{PicksRest, TasteKeeper};
use crate::title::{AlikeLibrary, AlikeTitle, PopularLists};
use pplay_base::{Date, Signal, TaskSlot};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// What they are made for. When that changes, they start again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Viewer {
    pub owner: String,
    pub watching: Vec<AlikeTitle>,
    /// The films with many stars or a heart on Letterboxd.
    pub loved: Arc<Vec<AlikeTitle>>,
    /// What they gave two thumbs or one in PPlay. That never starts the rows again: `love` adds one instead.
    pub own: Vec<AlikeTitle>,
    pub liked: Vec<AlikeTitle>,
    pub day: String,
}

impl Viewer {
    pub fn of(core: &Core, watching: &[HomeKept]) -> Viewer {
        let title = |kept: &HomeKept| AlikeTitle {
            id: kept.title.id.clone(), r#type: kept.title.r#type.clone(), name: kept.title.name.clone(), ..AlikeTitle::default()
        };
        Viewer {
            owner: core.account.with(|account| HomeShown::owner_of(account.email.as_deref())),
            // A title in several rows of "Because you watched" is enough, and the newest say the most.
            watching: watching.iter().take(8).map(title).collect(),
            loved: Letterboxd::shared().loved(), own: Opinions::shared().titles(Thumb::Love), liked: Opinions::shared().titles(Thumb::Like),
            day: Date::now().iso_day(),
        }
    }
}

type Make = Box<dyn Fn(Option<HomeKind>, &Viewer) -> RowMaker>;

pub struct EndlessRows {
    rows: Signal<Arc<Vec<MadeRow>>>,
    has_more: Signal<bool>,
    only: Option<HomeKind>,
    make: Make,
    viewer: RefCell<Option<Viewer>>,
    maker: RefCell<Option<Rc<RowMaker>>>,
    making: TaskSlot,
    /// The place of the lowest row that can be in sight. Below it one more moves nothing that the viewer sees.
    lowest: Cell<Option<usize>>,
}

/// How many come at once, and how many are left below when the next ones are asked for.
const STEP: usize = 5;
const AHEAD: usize = 4;
/// So many of these rows fit on the tallest screen, with room to spare.
const IN_SIGHT: usize = 6;

// One for each page of Home. They stay while the viewer goes to another page and back.
thread_local! { static PAGES: RefCell<Vec<&'static EndlessRows>> = const { RefCell::new(Vec::new()) }; }

impl EndlessRows {
    pub fn of(only: Option<HomeKind>) -> &'static EndlessRows {
        if let Some(rows) = PAGES.with_borrow(|pages| pages.iter().copied().find(|rows| rows.only == only)) { return rows }
        let rows: &EndlessRows = Box::leak(Box::new(EndlessRows::new(only, |only, viewer: &Viewer| RowMaker::new(RowsFor {
            only: only.map(|only| only.raw()), watching: viewer.watching.clone(), loved: viewer.own.iter().chain(viewer.loved.iter()).cloned().collect(),
            liked: viewer.liked.clone(),
            rest: PicksRest::saved(), taste: Rc::new(|| Box::pin(TasteKeeper::shared().now(Core::shared()))),
            chart: Rc::new(|| Box::pin(Charts::week().titles())),
            ..RowsFor::day(&viewer.day, PopularLists::shared().clone(), AlikeLibrary::shared())
        }))));
        PAGES.with_borrow_mut(|pages| pages.push(rows));
        rows
    }

    pub fn new(only: Option<HomeKind>, make: impl Fn(Option<HomeKind>, &Viewer) -> RowMaker + 'static) -> EndlessRows {
        EndlessRows {
            rows: Signal::default(), has_more: Signal::new(true), only, make: Box::new(make), viewer: RefCell::default(), maker: RefCell::default(),
            making: TaskSlot::new(),
            lowest: Cell::new(None),
        }
    }

    pub fn rows(&self) -> Arc<Vec<MadeRow>> { self.rows.get() }
    /// There is something to wait for below the last one.
    pub fn has_more(&self) -> bool { self.has_more.get() }

    /// What is being watched changes all the time, and rows that go away under a finger are worse than ones from this morning.
    /// So only another day or another viewer starts them again, or hearing for the first time what someone watches or loved.
    pub fn open(&'static self, viewer: Viewer, seen: &SeenTitles) {
        let count = self.rows.peek_with(|rows| rows.len());
        let starts_again = self.viewer.borrow().as_ref().is_none_or(|before| {
            let is_news = count <= STEP * 2
                && (before.watching.is_empty() && !viewer.watching.is_empty() || before.loved.is_empty() && !viewer.loved.is_empty());
            // Someone signed out of Letterboxd.
            let is_gone = !before.loved.is_empty() && viewer.loved.is_empty();
            before.owner != viewer.owner || before.day != viewer.day || is_news || is_gone
        });
        if !starts_again {
            if count == 0 { self.more(seen) }
            return;
        }
        self.making.cancel();
        *self.maker.borrow_mut() = Some(Rc::new((self.make)(self.only, &viewer)));
        *self.viewer.borrow_mut() = Some(viewer);
        self.rows.set(Arc::default());
        self.lowest.set(None);
        self.has_more.set(true);
        self.more(seen);
    }

    /// This row came on screen.
    pub fn reached(&'static self, id: &str, seen: &SeenTitles) {
        let rows = self.rows.peek();
        let Some(place) = rows.iter().position(|row| row.id == id) else { return };
        if id == RowMaker::PICKS { PicksRest::note_today(&rows[place].items.iter().take(10).map(|item| &item.id).collect::<Vec<_>>()) }
        self.lowest.set(Some(EndlessRows::lowest(self.lowest.get(), place)));
        if place + AHEAD >= rows.len() { self.more(seen) }
    }

    pub fn more(&'static self, seen: &SeenTitles) {
        if !self.has_more.peek() || self.making.is_busy() { return }
        let Some(maker) = self.maker.borrow().clone() else { return };
        let seen = seen.clone();
        self.making.start(async move {
            let answer = maker.next(STEP, &seen).await;
            // One of them can have come in by itself meanwhile.
            let there = self.rows.peek();
            let mut new = answer.rows;
            new.retain(|row| !there.iter().any(|one| one.id == row.id));
            if !new.is_empty() { self.rows.set(Arc::new(there.iter().cloned().chain(new).collect())) }
            if answer.is_over || answer.has_failed { self.has_more.set(false) }
        });
    }

    // What the viewer loves

    /// - `before`: the lowest place until now.
    pub fn lowest(before: Option<usize>, place: usize) -> usize {
        // The viewer goes back up, and there are more in sight below the one that just came.
        before.filter(|before| *before > place).map_or(place, |before| before.min(place + IN_SIGHT))
    }

    /// Adds a row for it to each page of Home that there is. False when nothing is known that is like it.
    /// - `is_still`: they haven't taken it back meanwhile.
    pub async fn love_everywhere(title: &AlikeTitle, seen: &SeenTitles, is_still: impl Fn() -> bool) -> bool {
        let pages: Vec<&EndlessRows> = PAGES.with_borrow(|pages| pages.iter().copied()
            .filter(|rows| rows.only.is_none_or(|only| only.raw() == title.r#type)).collect());
        let mut is_there = false;
        for rows in pages { is_there |= rows.love(title, seen, &is_still).await }
        is_there
    }

    pub async fn love(&self, title: &AlikeTitle, seen: &SeenTitles, is_still: impl Fn() -> bool) -> bool {
        let id = HomeIdea::loved_id(&title.id);
        let is_there = || self.rows.peek_with(|rows| rows.iter().any(|row| row.id == id));
        if is_there() { return true }
        let Some(maker) = self.maker.borrow().clone() else { return false };
        let Some(row) = maker.row_for_loved(title, seen).await else { return false };
        if !is_still() || !self.maker.borrow().as_ref().is_some_and(|now| Rc::ptr_eq(now, &maker)) { return false }
        if !is_there() {
            let mut rows = Vec::clone(&self.rows.peek());
            rows.insert(self.lowest.get().map_or(0, |lowest| (lowest + 1).min(rows.len())), row);
            self.rows.set(Arc::new(rows));
        }
        true
    }

    /// They took it back. A row that they may be looking at stays for today.
    pub fn forget_everywhere(title: &str) { for rows in PAGES.with_borrow(Vec::clone) { rows.forget(title) } }

    pub fn forget(&self, title: &str) {
        let (id, rows) = (HomeIdea::loved_id(title), self.rows.peek());
        let Some(place) = rows.iter().position(|row| row.id == id).filter(|place| self.lowest.get().is_none_or(|lowest| *place > lowest)) else { return };
        self.rows.set(Arc::new(rows[..place].iter().chain(&rows[place + 1..]).cloned().collect()));
    }

    /// There is a connection again, or the viewer asked for it.
    pub fn try_again(&'static self, seen: &SeenTitles) {
        if self.has_more.peek() { return }
        self.has_more.set(true);
        self.more(seen);
    }
}

impl Opinions {
    /// Says it, and has Home answer to a love at once, below what the viewer has seen of it. It is over once Home has such a row, or knows that
    /// it will have none.
    pub async fn answer(&'static self, thumb: Option<Thumb>, title: &Poster, core: &Core) -> bool {
        self.say(thumb, title);
        let loved = self.liked().iter().find(|one| one.id == title.id).filter(|_| thumb == Some(Thumb::Love)).map(|one| one.alike());
        let Some(loved) = loved else {
            EndlessRows::forget_everywhere(&title.id);
            return false;
        };
        EndlessRows::love_everywhere(&loved, &core.seen_titles(), || self.of(&title.id) == Some(Thumb::Love)).await
    }
}
