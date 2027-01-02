//! The titles of one list, a page at a time.

use super::{ListKind, ListOrder, ListedTitle, MdbFailure, MdbList};
use pplay_base::{Signal, blocking};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListState { Loading, Showing, Empty, Failed(MdbFailure) }

#[derive(Clone, Debug, PartialEq)]
pub struct ListWish { pub path: String, pub kind: ListKind, pub order: ListOrder }

/// The titles of one list, a page at a time as they are needed. Window's thread only.
pub struct ListReader {
    state: Signal<ListState>,
    titles: Signal<Arc<Vec<ListedTitle>>>,
    is_stuck: Signal<bool>,
    next: Signal<Option<String>>,
    wish: RefCell<Option<ListWish>>,
    is_asking: Cell<bool>,
    /// A late answer to an older wish counts no more.
    round: Cell<u64>,
    base: MdbList,
}

impl Default for ListReader { fn default() -> ListReader { ListReader::new(MdbList::shared().clone()) } }

/// Nobody asks any more once this is gone, also when the page was left in the middle of it.
struct Asking<'a> { reader: &'a ListReader, round: u64 }

impl Drop for Asking<'_> { fn drop(&mut self) { if self.round == self.reader.round.get() { self.reader.is_asking.set(false) } } }

impl ListReader {
    /// Whole pages can have nothing that can be opened. Not more than so many are gone through at once.
    const MOST_EMPTY: usize = 5;

    pub fn new(base: MdbList) -> ListReader {
        ListReader { state: Signal::new(ListState::Loading), titles: Signal::default(), is_stuck: Signal::new(false), next: Signal::default(), wish: RefCell::default(),
                     is_asking: Cell::new(false), round: Cell::new(0), base }
    }

    pub fn state(&self) -> ListState { self.state.get() }
    /// Those of the last wish. They are gone as soon as there is another one.
    pub fn titles(&self) -> Arc<Vec<ListedTitle>> { self.titles.get() }
    /// The next ones didn't come.
    pub fn is_stuck(&self) -> bool { self.is_stuck.get() }
    pub fn has_more(&self) -> bool { self.next.with(Option::is_some) }

    /// Reads it from its beginning. What is there already stays, unless it isn't what was wished for.
    pub async fn open(&self, wish: ListWish) {
        if self.wish.borrow().as_ref() == Some(&wish) && matches!(self.state.peek(), ListState::Showing | ListState::Empty) { return }
        *self.wish.borrow_mut() = Some(wish.clone());
        self.state.set(ListState::Loading);
        self.titles.set(Arc::default());
        self.next.set(None);
        self.is_stuck.set(false);
        self.round.set(self.round.get() + 1);
        self.read(wish, None).await;
    }

    pub async fn more(&self) {
        let (Some(wish), ListState::Showing, Some(next), false) = (self.wish.borrow().clone(), self.state.peek(), self.next.peek(), self.is_asking.get()) else { return };
        self.is_stuck.set(false);
        self.read(wish, Some(next)).await;
    }

    async fn read(&self, wish: ListWish, mut cursor: Option<String>) {
        let round = self.round.get();
        self.is_asking.set(true);
        let _asking = Asking { reader: self, round };
        let path = format!("{}/items", wish.path);
        for _ in 0..ListReader::MOST_EMPTY {
            let found = match self.base.page(&path, &questions(&wish, cursor.as_deref())).await {
                Ok(page) => blocking(move || ListedTitle::read(&page.answer)).await.ok_or(MdbFailure::Unreachable),
                Err(why) => Err(why),
            };
            if round != self.round.get() { return }
            match found {
                Ok(page) => {
                    let has_new = {
                        let known = self.titles.peek();
                        let ids: FxHashSet<&str> = known.iter().map(|title| title.id.as_str()).collect();
                        let new: Vec<ListedTitle> = page.titles.into_iter().filter(|title| title.r#type == wish.kind.r#type() && !ids.contains(title.id.as_str())).collect();
                        let has_new = !new.is_empty();
                        drop(ids);
                        drop(known);
                        if has_new { self.titles.update(|titles| Arc::make_mut(titles).extend(new)) }
                        has_new
                    };
                    // One that leads to itself would never end.
                    let next = page.next.filter(|next| Some(next) != cursor.as_ref());
                    self.next.set(next.clone());
                    cursor = next;
                    if has_new || cursor.is_none() { break }
                }
                Err(why) => {
                    if self.titles.peek_with(|titles| titles.is_empty()) { self.state.set(ListState::Failed(why)) } else { self.is_stuck.set(true) }
                    return;
                }
            }
        }
        self.state.set(if self.titles.peek_with(|titles| titles.is_empty()) { ListState::Empty } else { ListState::Showing });
    }
}

fn questions<'a>(wish: &ListWish, cursor: Option<&'a str>) -> Vec<(&'static str, &'a str)> {
    let mut all = vec![("limit", "100"), ("mediatype", wish.kind.word()), ("append_to_response", "poster,ratings_all")];
    if let Some(sort) = wish.order.sort() { all.extend([("sort", sort), ("order", "asc")]) }
    if let Some(cursor) = cursor { all.push(("cursor", cursor)) }
    all
}
