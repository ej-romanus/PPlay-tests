//! The public lists and those of the viewer's add-ons that have the words of a search in their name.

use super::{AddonList, KeptLists, ListFinder, ListWords, MdbList, TitleList};
use crate::core::{BoardRow, LoadState, Search};
use pplay_base::{Calendar, Date, Signal, exec, tr};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub words: String,
    pub addons: Vec<AddonList>,
    pub lists: Vec<TitleList>,
    /// MDBList has answered, or there is no key to ask it with.
    pub is_sure: bool,
}

impl Found { pub fn is_empty(&self) -> bool { self.addons.is_empty() && self.lists.is_empty() } }

/// The public lists and those of the viewer's add-ons that have these words in their name, below the titles that were found. Above them when the
/// words ask for a list and no title is called that.
#[derive(Default)]
pub struct FoundLists {
    /// `None` until it was looked for.
    pub has_key: Signal<Option<bool>>,
    pub found: Signal<Option<Arc<Found>>>,
    base: Option<MdbList>,
}

impl FoundLists {
    /// - `base`: of the viewer's own where the pages are.
    pub fn with(base: MdbList) -> FoundLists { FoundLists { base: Some(base), ..FoundLists::default() } }

    fn base(&self) -> MdbList { self.base.clone().unwrap_or_else(|| MdbList::shared().clone()) }

    /// What was found for these words, and not for the ones before.
    pub fn now(&self, words: &str) -> Option<Arc<Found>> { self.found.with(|found| found.as_ref().filter(|found| found.words == words).cloned()) }

    /// A question has its answer among the titles, and says itself what needs a key.
    /// - `is_wished`: `Wished`, as in `ListWords::asks`.
    /// - `is_question`: `Question` reads something out of the words.
    pub fn asks(words: &str, is_wished: impl Fn(&str, i64) -> bool, is_question: impl Fn(&str, i64) -> bool) -> bool {
        let year = Calendar::viewers().year(Date::now());
        ListWords::asks(words, year, is_wished) && !is_question(words, year)
    }

    /// The lists stand above the titles.
    pub fn is_first(&self, words: &str, asks: bool, search: Option<&Search>) -> bool {
        if asks { !FoundLists::is_named(words, search) } else { FoundLists::has_nothing(words, search) && self.now(words).is_some_and(|now| !now.is_empty()) }
    }

    /// The row with lists is there but nothing is in it yet.
    pub fn is_waiting(&self, words: &str, asks: bool) -> bool { self.now(words).is_none() && asks && self.has_key.get() == Some(true) }
    /// Says where the lists of other sites come from.
    pub fn needs_key(&self, words: &str, asks: bool) -> bool { self.now(words).is_some() && asks && self.has_key.get() == Some(false) }

    /// Letterboxd lets no app search in its lists, so its own page does.
    pub fn leads_to_letterboxd(&self, words: &str, asks: bool) -> bool {
        self.now(words).is_some_and(|now| ListWords::has_letterboxd(words) || asks && now.is_empty() && now.is_sure)
    }

    /// The add-ons have a title that is called exactly this.
    pub fn is_named(words: &str, search: Option<&Search>) -> bool {
        let Some(search) = search.filter(|search| search.text == words) else { return false };
        let typed = ListWords::plain(words);
        search.rows.iter().any(|row| row.items.iter().any(|item| ListWords::plain(&item.name) == typed))
    }

    pub fn has_nothing(words: &str, search: Option<&Search>) -> bool { search.is_some_and(|search| search.text == words && search.state == LoadState::Empty) }

    /// Waits until nobody types any more, because an account has only so many questions a day. Asked for again whenever the words are others, or the
    /// viewer comes back to the page: whoever comes from Settings may have a key by now.
    /// - `is_here`: Search is at its start.
    pub async fn look(&self, words: &str, is_here: bool, board: impl FnOnce() -> Arc<Vec<BoardRow>>) {
        if !is_here || words.chars().count() < 3 { return }
        let base = self.base();
        let key = base.has_key().await;
        let is_new = key && self.has_key.peek() == Some(false);
        self.has_key.set(Some(key));
        if !is_new && self.found.peek_with(|found| found.as_ref().is_some_and(|found| found.words == words && found.is_sure)) { return }
        exec::millis(700).await;
        let mut now = Found { words: words.to_owned(), addons: AddonList::fitting(words, &board()), lists: Vec::new(), is_sure: !key };
        if key && let Ok(lists) = (ListFinder { base }).lists(words).await { (now.lists, now.is_sure) = (lists, true) }
        self.found.set(Some(Arc::new(now)));
    }
}

/// Where the lists of other sites come from.
pub struct KeyLine;

impl KeyLine {
    pub fn text() -> String { tr!("Lists from Letterboxd, IMDb and others come with a free key from MDBList.") }
    pub fn button() -> String { tr!("Add a key") }
}

/// The address of a list stands in the field.
pub struct LinkedList;

impl LinkedList {
    pub fn text(list: &TitleList) -> String { std::iter::once(list.name.clone()).chain(list.facts()).collect::<Vec<_>>().join(", ") }
}

/// On the first page of Search: the lists that the viewer has kept, and what most people like on MDBList.
#[derive(Default)]
pub struct ListIdeas { pub popular: Signal<Arc<Vec<TitleList>>> }

impl ListIdeas {
    pub fn kept(&self) -> Arc<Vec<TitleList>> { KeptLists::shared().lists() }

    /// Asked for again whenever the page comes on screen.
    pub async fn look(&self, finder: &ListFinder, is_on_screen: bool) {
        if !is_on_screen || self.popular.peek_with(|popular| !popular.is_empty()) { return }
        // Without a key it has none.
        self.popular.set(Arc::new(finder.popular(ListFinder::MOST_POPULAR).await));
    }
}
