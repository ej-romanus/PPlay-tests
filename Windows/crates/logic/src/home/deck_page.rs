//! "What shall I watch?": one title at a time as a large card that one swipes away, keeps or opens.

use super::{Deck, DeckSide, Dice, EndlessRows, HomeShelf, RowMaker};
use crate::core::{About, Core, CoreCommand, Described, LoadState, Poster, listed};
use crate::shell::TitleRef;
use crate::taste::TasteKeeper;
use crate::title::AlikeTitle;
use pplay_base::{Signal, exec, spawn, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The card that flies out while the next one can be moved already.
#[derive(Clone, Debug, PartialEq)]
pub struct Flying {
    pub title: Poster,
    pub side: DeckSide,
    /// What its word said when it was let go.
    pub was_kept: bool,
}

/// What the page knows and does. Nothing here moves by itself.
pub struct DeckPage {
    pub deck: Signal<Deck>,
    pub flying: Signal<Vec<Flying>>,
    /// Came back, and from which side.
    pub back: Signal<Option<Flying>>,
    /// More about the titles, by their ids. The core forgets what it isn't asked for any more.
    pub known: Signal<FxHashMap<String, Arc<About>>>,
    /// It was filled once, or there was nothing to fill it with.
    pub has_looked: Signal<bool>,
    core: &'static Core,
    /// All that were on this page, so that more of them are new ones.
    had: RefCell<FxHashSet<String>>,
    /// Asked about a second time, after the first failed.
    retried: RefCell<FxHashSet<String>>,
}

/// The rows of what goes with the viewer.
const OWN: [&str; 6] = [RowMaker::PICKS, "like/", "liked/", "loved/", "seen/", "mood/"];

impl DeckPage {
    pub fn new(core: &'static Core) -> Rc<DeckPage> {
        Rc::new(DeckPage {
            deck: Signal::default(), flying: Signal::default(), back: Signal::default(), known: Signal::default(), has_looked: Signal::default(), core,
            had: RefCell::default(),
            retried: RefCell::default(),
        })
    }

    // What happens

    /// True if it is new in the library.
    pub fn take(self: &Rc<Self>, side: DeckSide) -> bool {
        let Some(title) = self.deck.peek_with(|deck| deck.front().cloned()) else { return false };
        let was_kept = self.core.saved.peek_with(|saved| saved.contains(&title.id));
        let (is_new, id) = (side == DeckSide::Right && !was_kept, title.id.clone());
        self.back.set(None);
        // Without the note that the library has elsewhere, which would lie over the buttons. The way back is at the top.
        if is_new { self.core.send(CoreCommand::KeepTitle { title: listed(&TitleRef::from(&title), title.shape) }) }
        self.flying.update(|flying| {
            // It may have come back while it still flew.
            flying.retain(|one| one.title.id != title.id);
            flying.push(Flying { title, side, was_kept });
        });
        let left = self.deck.update(|deck| {
            deck.take(side, is_new);
            deck.left().len()
        });
        let page = self.clone();
        spawn(async move {
            exec::millis(320).await;
            if page.deck.peek_with(|deck| deck.front().is_none_or(|front| front.id != id)) {
                page.flying.update(|flying| flying.retain(|one| one.title.id != id))
            }
        });
        if left < Deck::SHOWN { EndlessRows::of(None).more(&self.core.seen_titles()) }
        is_new
    }

    pub fn undo(&self) {
        let Some(last) = self.deck.peek_with(|deck| deck.gone().last().cloned()) else { return };
        let flew = self.flying.update(|flying| {
            let count = flying.len();
            flying.retain(|one| one.title.id != last.title.id);
            flying.len() < count
        });
        self.back.set(if flew { None } else { Some(Flying { title: last.title.clone(), side: last.side, was_kept: false }) });
        self.deck.update(Deck::undo);
        if last.is_new { self.core.send(CoreCommand::RemoveFromLibrary { id: Some(last.title.id) }) }
    }

    // What it is made of

    /// What could come next, a whole deck of it.
    pub fn next(&self) -> Vec<Poster> {
        // A title can have been watched or kept away since the rows were made.
        let (seen, made, had) = (self.core.seen_titles(), EndlessRows::of(None).rows(), self.had.borrow());
        let to_watch: Vec<Poster> = self.core.to_watch.with(|titles| titles.iter().map(Poster::from).collect());
        // Of what an add-on has only the half that goes best with what they like.
        let taste = TasteKeeper::shared().order();
        let rows: Vec<Vec<Poster>> = HomeShelf::shared().rows().iter().filter(|row| !row.is_files()).take(4).map(|row| {
            let titles: Vec<AlikeTitle> = row.items.iter().map(AlikeTitle::of_poster).collect();
            let sorted = taste.sorted(&titles);
            let best: FxHashSet<&str> = sorted.iter().take((row.items.len() / 2).max(10)).map(|one| one.title.id.as_str()).collect();
            row.items.iter().filter(|item| best.contains(item.id.as_str())).cloned().collect()
        }).collect();
        let likes = made.iter().filter(|row| OWN.iter().any(|start| row.id.starts_with(start))).take(8).map(|row| row.items.as_slice());
        let lists: Vec<&[Poster]> = std::iter::once(to_watch.as_slice()).chain(likes).chain(rows.iter().map(Vec::as_slice)).collect();
        Deck::mixed(&lists, |title| had.contains(&title.id) || seen.contains_poster(title), &mut Dice::by_chance())
    }

    /// Call it when the page comes, and when Home has other rows. It only does something while nothing was on it.
    pub fn fill(&self) { if self.deck.peek_with(|deck| deck.left().is_empty() && deck.gone().is_empty()) { self.deal() } }

    pub fn deal(&self) {
        let titles = self.next();
        self.has_looked.set(true);
        if titles.is_empty() { return }
        self.had.borrow_mut().extend(titles.iter().map(|title| title.id.clone()));
        self.flying.set(Vec::new());
        self.back.set(None);
        self.deck.set(Deck::new(titles));
    }

    /// While the page is on screen, and whenever others lie on the table.
    pub fn ask(&self) {
        let wanted: Vec<Described> = self.known.peek_with(|known| self.deck.peek_with(|deck| {
            deck.table().filter(|title| !known.contains_key(&title.id))
                .map(|title| Described { r#type: title.r#type.clone(), id: title.id.clone(), video: None }).collect()
        }));
        if !wanted.is_empty() { HomeShelf::shared().tell_more(wanted) }
    }

    /// After each answer, and whenever others lie on the table: what is known already came for another page, and wouldn't come again.
    pub fn learn(&self, is_on_screen: bool) {
        let (about, table) = (self.core.about.get(), self.deck.with(|deck| deck.table().map(|title| (title.id.clone(), title.r#type.clone()))
            .collect::<Vec<_>>()));
        let of = |id: &str, r#type: &str, state: LoadState| about.iter().find(|one| one.id == id && one.r#type == r#type && one.state == state);
        let new: Vec<&About> = table.iter().filter_map(|(id, r#type)| of(id, r#type, LoadState::Ready))
            .filter(|about| self.known.peek_with(|known| known.get(&about.id).is_none_or(|known| **known != **about))).collect();
        if !new.is_empty() { self.known.update(|known| for about in new { known.insert(about.id.clone(), Arc::new(about.clone())); }) }
        // A bad connection loses an answer now and then. Without any, Home asks again by itself.
        if !is_on_screen || self.core.is_offline.get() { return }
        let mut retried = self.retried.borrow_mut();
        let again: FxHashSet<String> = table.iter().filter(|(id, r#type)| of(id, r#type, LoadState::Failed).is_some() && !retried.contains(id))
            .map(|one| one.0.clone()).collect();
        if again.is_empty() { return }
        retried.extend(again.iter().cloned());
        spawn(async move {
            exec::millis(600).await;
            HomeShelf::shared().ask_again(&again);
        });
    }

    // What it says

    /// Once there is no card any more: a title, what stands below it, and if there are more to show.
    pub fn nothing(&self) -> (String, String, bool) {
        if self.deck.with(|deck| deck.gone().is_empty()) {
            return (tr!("Nothing to choose from yet"), tr!("As soon as Home has a few rows, there are titles here to go through."), false)
        }
        let more = !self.next().is_empty();
        let words = if more { tr!("Nothing for tonight? There is more where they came from.") } else { tr!("What you kept waits in your library.") };
        (tr!("That was all of them"), words, more)
    }

    /// What letting go will do. The button on that side says the same.
    pub fn word(side: DeckSide, is_kept: bool) -> String {
        match side {
            DeckSide::Left => tr!("Not tonight"),
            DeckSide::Right => if is_kept { tr!("In your library") } else { tr!("Add to library") },
        }
    }

    /// How far a card stands below the one in front, and how large it is.
    pub fn behind(depth: usize) -> (f64, f64) { (14.0 * depth as f64, 1.0 - 0.05 * depth as f64) }

    /// What hardly moved was a tap.
    pub const TAP: f64 = 6.0;
}
