//! Everything in a public list, in its own order or by what a site thinks of it.

use super::{KeptLists, ListFinder, ListKind, ListOrder, ListReader, ListState, ListWish, ListedTitle, MdbFailure, MdbList, TitleList};
use crate::core::{TypeName, Url};
use crate::letterboxd::SeenTitles;
use pplay_base::{Signal, tr};

/// What the page of a list knows.
pub struct ListPage {
    pub list: Signal<TitleList>,
    pub reader: ListReader,
    /// `None` until the viewer chose one.
    pub chosen: Signal<Option<ListKind>>,
    pub order: Signal<ListOrder>,
    pub hides_seen: Signal<bool>,
    /// Goes up with each "Try again".
    pub tries: Signal<i64>,
    finder: ListFinder,
}

/// Why there is no list, and what helps.
#[derive(Clone, Debug, PartialEq)]
pub struct ListLack {
    pub title: String,
    pub text: String,
    /// The name of the way to the key. `None` where trying again is all that helps.
    pub to_key: Option<String>,
}

impl ListPage {
    pub fn new(list: TitleList) -> ListPage { ListPage::with(list, MdbList::shared().clone()) }

    pub fn with(list: TitleList, base: MdbList) -> ListPage {
        ListPage { list: Signal::new(list), reader: ListReader::new(base.clone()), chosen: Signal::default(), order: Signal::default(), hides_seen: Signal::new(false),
                   tries: Signal::new(0), finder: ListFinder { base } }
    }

    pub fn kind(&self) -> ListKind { self.chosen.get().or_else(|| self.list.with(|list| list.kinds().first().copied())).unwrap_or(ListKind::Films) }
    pub fn wish(&self) -> ListWish { ListWish { path: self.list.with(|list| list.path.clone()), kind: self.kind(), order: self.order.get() } }
    /// MDBList has lists of one kind and of both, and hasn't always counted them.
    pub fn kinds(&self) -> Vec<ListKind> { let kinds = self.list.with(TitleList::kinds); ListKind::ALL.iter().copied().filter(|kind| kinds.contains(kind)).collect() }
    pub fn kind_name(kind: ListKind) -> String { TypeName::of(kind.r#type()) }
    pub fn orders(&self) -> Vec<ListOrder> { ListOrder::all(self.list.with(TitleList::is_anime)) }

    pub fn is_numbered(&self) -> bool {
        match self.order.get() { ListOrder::Rated(_) => true, order => order == ListOrder::Own && self.list.with(TitleList::is_ranked) }
    }

    /// Something stands under every poster.
    pub fn has_notes(&self) -> bool { self.is_numbered() || self.order.get() == ListOrder::Newest }

    /// Its picture gives the page its colour.
    pub fn first_poster(&self) -> Option<Url> {
        self.reader.titles().first().and_then(|title| title.poster().poster).or_else(|| self.list.with(|list| list.posters.as_ref()?.first().cloned()))
    }

    /// Asked for again whenever the page comes on screen, the connection comes or goes, the wish is another one, or the viewer tries again.
    pub async fn read(&self, is_on_screen: bool) {
        if !is_on_screen { return }
        let list = self.list.peek();
        if list.size().is_none() && let Ok(Some(known)) = self.finder.about(&list).await {
            // This goes on from the start when it changes the address.
            let is_other = known.path != list.path;
            self.list.set(known);
            if is_other { return }
        }
        let (wish, kind) = pplay_base::untracked(|| (self.wish(), self.kind()));
        self.reader.open(wish).await;
        // It only has the other kind, and nobody had counted.
        if pplay_base::untracked(|| self.reader.state()) == ListState::Empty && self.chosen.peek().is_none()
            && let Some(other) = self.list.peek_with(|list| list.kinds().into_iter().find(|one| *one != kind)) { self.chosen.set(Some(other)) }
    }

    /// Once all of them are here, they are counted. Some can't be opened.
    pub fn facts(&self) -> String {
        let mut known = self.list.get();
        if self.reader.state() == ListState::Showing && !self.reader.has_more() && self.kinds().len() == 1 {
            (known.films, known.series, known.count) = (None, None, Some(self.reader.titles().len() as i64));
        }
        known.facts().join(" · ")
    }

    pub fn is_kept(&self) -> bool { self.list.with(|list| KeptLists::shared().holds(list)) }

    pub fn toggle_kept(&self) {
        let mut kept = self.list.peek();
        // Its card on Search's first page has pictures too.
        if kept.posters.is_none() {
            kept.posters = Some(pplay_base::untracked(|| self.reader.titles()).iter().take(3).filter_map(|title| title.poster().poster).collect());
        }
        KeptLists::shared().toggle(&kept);
    }

    /// Where those stand that are shown, from 0 on. One keeps its place when others are hidden.
    /// - `seen`: what the viewer has seen.
    pub fn lines(&self, seen: impl FnOnce() -> SeenTitles) -> Vec<usize> {
        let titles = self.reader.titles();
        if !self.hides_seen.get() { return (0..titles.len()).collect() }
        let seen = seen();
        titles.iter().enumerate().filter(|(_, title)| !seen.contains_title(&title.id, &title.r#type, &title.name, title.year)).map(|(place, _)| place).collect()
    }

    /// Everything there was is hidden.
    pub fn has_seen_all(&self, lines: &[usize]) -> bool { lines.is_empty() && !self.reader.has_more() }

    pub fn lack(why: MdbFailure, is_offline: bool) -> ListLack {
        let lack = |title: String, text: String, to_key: Option<String>| ListLack { title, text, to_key };
        match why {
            MdbFailure::NoKey => {
                lack(tr!("This list needs a key"), tr!("Lists from Letterboxd, IMDb and others come with a free key from MDBList."), Some(tr!("Add a key")))
            }
            MdbFailure::Refused => lack(tr!("MDBList doesn’t accept your key"), tr!("Copy it again from your page there."), Some(tr!("Open Ratings"))),
            MdbFailure::UsedUp => {
                lack(tr!("MDBList has no more answers for today"), tr!("Your key has only so many questions a day. This list opens again tomorrow."), None)
            }
            MdbFailure::Unreachable if is_offline => lack(tr!("You’re offline"), tr!("It comes in as soon as you’re online again."), None),
            MdbFailure::Unreachable => lack(tr!("This list didn’t load"), tr!("MDBList may be busy, or your connection may be weak."), None),
        }
    }

    /// What is read out for a title.
    /// - `place`: as it is written, from 1 on.
    pub fn spoken(&self, place: usize, title: &ListedTitle) -> String {
        let name = if self.is_numbered() { tr!("Number %@, %@", place, title.name) } else { title.name.clone() };
        let order = self.order.get();
        let Some(note) = order.note(title) else { return name };
        if let ListOrder::Rated(rater) = order { format!("{name}, {} {note}", rater.name()) } else { format!("{name}, {note}") }
    }

    /// The next ones are asked for two lines before the end.
    /// - `count`: of those that are shown.
    pub fn mark(count: usize, columns: usize, has_more: bool) -> Option<usize> {
        if !has_more || count == 0 { return None }
        Some(if count > columns * 2 { count - columns * 2 - 1 } else { count - 1 })
    }
}
