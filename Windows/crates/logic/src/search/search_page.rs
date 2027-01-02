//! Finds films, series and people: at once among those that PPlay knows by itself, and then in the add-ons.

use super::{RecentSearches, SearchFound, SearchIdeas, SearchName, TitleFinder, Typed};
use crate::core::{Core, CoreCommand, Poster};
use crate::home::HomePlan;
use crate::people::{Faces, PeopleFinder};
use crate::shell::{PageStep, Place, Places};
use crate::title::PopularLists;
use pplay_base::{Signal, blocking, exec, untracked};
use rustc_hash::FxHashSet;
use std::cell::Cell;
use std::sync::Arc;

/// Away from the window's thread.
pub struct Finders { id: u64, pub titles: Arc<TitleFinder>, pub people: PeopleFinder }

impl Finders {
    pub fn new(titles: TitleFinder, people: PeopleFinder) -> Finders {
        thread_local! { static LAST: Cell<u64> = const { Cell::new(0) }; }
        LAST.set(LAST.get() + 1);
        Finders { id: LAST.get(), titles: Arc::new(titles), people }
    }

    pub fn find(&self, words: &str) -> SearchFound {
        let (found, people) = (self.titles.find(words), self.people.find(words));
        SearchFound { are_people_first: people.is_sure && !found.is_named, people: people.people, ..found }
    }
}

/// What `look` goes by. With another one it begins anew.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchWish {
    is_on_screen: bool,
    words: Option<String>,
    /// What the core has searched for.
    asked: Option<String>,
    is_settled: bool,
    corrected: Option<String>,
    finders: Option<u64>,
}

/// Nobody had the first, so the add-ons were asked for the second.
#[derive(Clone, Debug, PartialEq)]
struct Corrected { words: String, name: String }

/// Finds films, series and people: at once among those that PPlay knows by itself, and then in the add-ons. Before anything is typed it offers
/// something to look around in.
pub struct SearchPage {
    pub text: Signal<String>,
    pub is_focused: Signal<bool>,
    pub recents: RecentSearches,
    pub ideas: SearchIdeas,
    /// Made anew each time the page comes on screen, because the viewer's own titles are in it.
    finders: Signal<Option<Arc<Finders>>>,
    /// For the words in the field, or for those before while these are looked for.
    found: Signal<Option<Arc<SearchFound>>>,
    /// Words that nobody is typing any more: a recent search, an example, or Return was pressed. Nothing waits for more of them.
    settled: Signal<Option<String>>,
    corrected: Signal<Option<Corrected>>,
    /// Meant as they are.
    literal: Signal<Option<String>>,
    /// The last time this page was called for that was answered with the keyboard.
    answered: Cell<i64>,
}

impl Default for SearchPage { fn default() -> SearchPage { SearchPage::new() } }

impl SearchPage {
    pub fn new() -> SearchPage {
        SearchPage {
            text: Signal::default(),
            is_focused: Signal::default(),
            recents: RecentSearches::new(),
            ideas: SearchIdeas::default(),
            finders: Signal::new(None),
            found: Signal::default(),
            settled: Signal::default(),
            corrected: Signal::default(),
            literal: Signal::default(),
            answered: Cell::new(-1),
        }
    }

    pub fn typed(&self) -> Typed { self.text.with(|text| Typed::read(text.as_str())) }

    pub fn found(&self) -> Option<Arc<SearchFound>> { self.found.get() }
    pub fn finder(&self) -> Option<Arc<TitleFinder>> { self.finders.with(|finders| finders.as_ref().map(|finders| finders.titles.clone())) }
    /// The viewer may still be typing.
    pub fn is_typed(&self, words: &str) -> bool { self.settled.with(|settled| settled.as_deref() != Some(words)) }
    /// The add-ons were asked for this name, because nobody has the words.
    pub fn corrected(&self, words: &str) -> Option<String> {
        self.corrected.with(|corrected| corrected.as_ref().filter(|corrected| corrected.words == words).map(|corrected| corrected.name.clone()))
    }

    /// One letter fits half of everything. It counts when a title is called that, or when the viewer insists.
    pub fn is_enough(&self, words: &str) -> bool {
        SearchName::new(words).is_enough() || !self.is_typed(words)
            || self.found.with(|found| found.as_ref().is_some_and(|found| found.words == words && !found.is_empty()))
    }

    /// What the add-ons are asked for in place of the words.
    pub fn asks(&self, words: &str) -> String {
        if let Some(name) = self.corrected(words) { return name }
        self.found.with(|found| found.as_ref().filter(|found| found.words == words).map_or(words, |found| &found.asks).to_owned())
    }

    pub fn wish(&self, is_on_screen: bool, core: &Core) -> SearchWish {
        let words = self.typed().words().map(str::to_owned);
        SearchWish {
            is_on_screen,
            asked: core.search.with(|search| search.as_ref().map(|search| search.text.clone())),
            is_settled: words.as_deref().is_some_and(|words| !self.is_typed(words)),
            corrected: self.corrected.with(|corrected| corrected.as_ref().map(|corrected| corrected.name.clone())),
            finders: self.finders.with(|finders| finders.as_ref().map(|finders| finders.id)),
            words,
        }
    }

    /// Reads what the device has, each time the page comes on screen. That is much, so it happens away from the page.
    pub async fn prepare(&self, core: &Core) {
        // An add-on's rows are popular too, but some are about anything else.
        let mut rows: Vec<Arc<Vec<Poster>>> = core.board.peek_with(|board| board.iter().map(|row| row.items.clone()).collect());
        rows.push(untracked(|| self.ideas.items()));
        let (kept, people) = (core.known().await.unwrap_or_default(), Faces::shared().everyone().await);
        let popular = PopularLists::shared().known(&HomePlan::usual(None)).await;
        let made = blocking(move || {
            let mut all: Vec<(Poster, usize)> = rows.iter().flat_map(|items| items.iter().enumerate()).map(|(place, poster)| (poster.clone(), place + 20)).collect();
            all.extend(popular.into_iter().map(|(title, place)| (title.as_poster(), place)));
            (TitleFinder::new(all, kept), PeopleFinder::new(people))
        }).await;
        let made = Arc::new(Finders::new(made.0, made.1));
        self.finders.put(Some(made.clone()));
        // Back from a title's page: what the viewer sees stays where it is, and their own are up to date.
        let Some(words) = self.found.peek().map(|found| found.words.clone()) else { return };
        let now = blocking(move || made.find(&words)).await;
        let Some(found) = self.found.peek().filter(|found| found.words == now.words) else { return };
        let top: FxHashSet<&str> = found.top.iter().map(|poster| poster.id.as_str()).collect();
        let yours = now.yours.into_iter().filter(|title| !top.contains(title.id.as_str())).collect();
        self.found.set(Some(Arc::new(SearchFound { yours, ..SearchFound::clone(&found) })));
    }

    /// What the device has comes at once, and the add-ons are asked after a pause in the typing. Another wish ends this.
    pub async fn look(&self, wish: SearchWish, core: &Core) {
        if !wish.is_on_screen { return }
        let Some(words) = wish.words else {
            self.found.set(None);
            self.settled.set(None);
            self.corrected.set(None);
            self.literal.set(None);
            if core.search.peek_with(|search| search.is_some()) { core.send(CoreCommand::CloseSearch {}) }
            return
        };
        let Some(finders) = self.finders.peek() else { return };
        if !self.found.peek_with(|found| found.as_ref().is_some_and(|found| found.words == words)) {
            let typed = words.clone();
            let now = blocking(move || Arc::new(finders.find(&typed))).await;
            self.found.set(Some(now));
        }
        let (asks, is_enough, is_typed) = untracked(|| (self.asks(&words), self.is_enough(&words), self.is_typed(&words)));
        if !is_enough || core.search.peek_with(|search| search.as_ref().is_some_and(|search| search.text == asks)) { return }
        if is_typed { exec::millis(300).await }
        core.send(CoreCommand::Search { text: asks });
    }

    /// The page was called for. True when all that stands in the field is to be chosen, so that other words take its place.
    pub async fn called(&self, places: &Places) -> bool {
        // The page has to be there before its field can have the focus.
        exec::millis(60).await;
        let (calls, is_at_start, again) = untracked(|| (places.search_calls(), places.is_at_start(Place::Search), places.search_again()));
        if self.answered.get() == calls || !is_at_start { return false }
        self.answered.set(calls);
        let is_empty = self.text.peek_with(String::is_empty);
        if !is_empty && !again { return false }
        self.is_focused.set(true);
        if is_empty { return false }
        exec::millis(50).await;
        self.is_focused.peek()
    }

    /// Another page wants something to be searched for. At the beginning, and whenever `search_text` changes.
    pub fn take_text(&self, places: &Places) { if let Some(wanted) = places.search_text.get() { places.search_text.set(None); self.search(&wanted) } }

    /// For something that nobody typed.
    pub fn search(&self, words: &str) {
        self.text.set(words.to_owned());
        self.settled.set(untracked(|| self.typed()).words().map(str::to_owned));
        self.is_focused.set(false);
    }

    /// Return was pressed.
    /// - `play`: the link in the field.
    pub fn submit(&self, places: &Places, play: impl FnOnce()) {
        match untracked(|| self.typed()) {
            Typed::Link { .. } => play(),
            Typed::Words(words) => {
                self.recents.add(&words);
                self.settled.set(Some(words));
            }
            Typed::List(list) => places.push(PageStep::List(list)),
            Typed::Addon(link) => self.look_at(link, places),
            Typed::Nothing | Typed::BadLink(_) => {}
        }
    }

    /// Asks for a name instead of the words.
    pub fn correct(&self, words: &str, name: String) {
        if self.literal.peek_with(|literal| literal.as_deref() != Some(words)) { self.corrected.set(Some(Corrected { words: words.to_owned(), name })) }
    }

    /// Asks for the words as they are after all.
    pub fn keep_words(&self, words: &str) {
        self.literal.set(Some(words.to_owned()));
        self.corrected.set(None);
    }

    /// A title or a person with this name was opened.
    pub fn opened(&self, name: &str, words: &str) {
        let is_found = self.found.peek_with(|found| found.as_ref().is_some_and(|found| {
            found.words == words && (found.top.iter().any(|poster| poster.name == name) || found.yours.iter().any(|title| title.name == name))
        }));
        self.recents.opened(name, words, is_found || SearchName::new(name).matching(&SearchName::new(words), true).is_some());
    }

    /// The link of an add-on.
    pub fn look_at(&self, link: String, places: &Places) {
        self.leave();
        places.add_addon(Some(link));
    }

    /// The link in the field is played or looked at, and nothing stays there.
    pub fn leave(&self) {
        self.text.set(String::new());
        self.is_focused.set(false);
    }
}
