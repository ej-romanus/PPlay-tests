//! What was found: at once what the device knows, and below it what the add-ons say.

use super::panel_search::score_of;
use super::{DescribedFinder, DescribedRow, SearchFound, SearchGroup, SearchLack, SearchShown, SearchStep, SearchWords, TitleFinder, Wished};
use crate::core::{Core, CoreCommand, Search};
use crate::letterboxd::SeenTitles;
use pplay_base::{Calendar, Date, Signal, blocking, exec, tr, untracked};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// What the page tells them.
#[derive(Clone)]
pub struct SearchAsked {
    pub words: String,
    /// `None` for the moment that the first words take. It can still be for the words before.
    pub found: Option<Arc<SearchFound>>,
    pub finder: Option<Arc<TitleFinder>>,
    /// What the add-ons are asked for in place of the words.
    pub asks: String,
    /// The viewer may still be typing.
    pub is_typed: bool,
    /// The add-ons were asked for this name, because nobody has the words.
    pub corrected: Option<String>,
    /// The words are a question that has an answer: `Asking.question != nil`.
    pub is_question: bool,
}

/// What else could be meant.
#[derive(Clone, Debug, PartialEq)]
pub enum SearchHead { Corrected(String), Meant(Vec<String>) }

pub enum DescribedView {
    /// In the place of what fits, while the lists are looked through.
    Blanks,
    Rows { rows: Rc<Vec<DescribedRow>>, is_dim: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LackView {
    /// What the device knows is no reason to say nothing about the rest.
    Missing,
    /// - `is_below_others`: something that the device has stands above it.
    /// - `has_ideas`: something else stands below it, when there is anything.
    Notice { lack: SearchLack, is_below_others: bool, has_ideas: bool },
}

/// What stands on the page, from top to bottom.
pub struct SearchPlan {
    pub has_questions_first: bool,
    pub head: Option<SearchHead>,
    pub described_first: Option<DescribedView>,
    /// The people, the viewer's own titles and the top results. Nothing comes that the description would push down again a moment later.
    pub has_device: bool,
    /// To whom a question only looks like a strange name.
    pub has_addons: bool,
    pub lack: Option<LackView>,
    pub has_questions_last: bool,
    pub described_last: Option<Rc<Vec<DescribedRow>>>,
}

/// What happens once everyone has answered.
#[derive(Clone, Debug, PartialEq)]
pub enum SearchEnd { Nothing, Correct(String), Say(String) }

struct Wish { words: String, wish: Option<Rc<Wished>> }
struct Described { words: String, rows: Rc<Vec<DescribedRow>> }

/// What was found: at once what the device knows, and below it what the add-ons say. Rows only change when there is something new for them.
pub struct SearchResults {
    describes: DescribedFinder,
    shown: Signal<Option<Arc<SearchShown>>>,
    /// The add-ons had six seconds for this. Whoever hasn't answered isn't waited for.
    late: Signal<Option<String>>,
    tries: Signal<u64>,
    /// The rows are from the words before, and have been for a while.
    is_dim: Signal<bool>,
    wish: Signal<Option<Wish>>,
    /// What fits a description. It stays while the next one is looked up.
    described: Signal<Option<Described>>,
    /// The lists take so long that something has to stand in their place.
    is_slow: Signal<bool>,
    /// The description stood above everything else for these words, and stays there.
    first_for: Signal<Option<String>>,
    announced: RefCell<Option<String>>,
}

impl Default for SearchResults { fn default() -> SearchResults { SearchResults::new(DescribedFinder::default()) } }

impl SearchResults {
    pub fn new(describes: DescribedFinder) -> SearchResults {
        SearchResults {
            describes,
            shown: Signal::default(),
            late: Signal::default(),
            tries: Signal::default(),
            is_dim: Signal::default(),
            wish: Signal::new(None),
            described: Signal::new(None),
            is_slow: Signal::default(),
            first_for: Signal::default(),
            announced: RefCell::default(),
        }
    }

    pub fn shown(&self) -> Option<Arc<SearchShown>> { self.shown.get() }
    pub fn is_dim(&self) -> bool { self.is_dim.get() }

    /// What the words describe, if they do.
    pub fn wish(&self) -> Option<Rc<Wished>> { self.wish.with(|wish| wish.as_ref()?.wish.clone()) }

    /// What the add-ons have said to these words so far.
    fn answer(asks: &str, core: &Core) -> Option<Arc<Search>> { core.search.get().filter(|search| search.text == asks) }

    fn is_describing(&self, words: &str) -> bool {
        self.wish.with(|wish| wish.as_ref().is_some_and(|wish| wish.words == words && wish.wish.is_some()))
            && self.described.with(|described| described.as_ref().is_none_or(|described| described.words != words))
    }

    fn is_sure(&self) -> bool { self.wish.with(|wish| wish.as_ref().and_then(|wish| wish.wish.as_ref()).is_some_and(|wish| wish.is_sure)) }

    /// The rows that fit the description, or those before while the next ones are looked up.
    fn fitting(&self, words: &str) -> Rc<Vec<DescribedRow>> {
        let is_held = self.is_describing(words) && self.is_sure();
        self.described.with(|described| described.as_ref().filter(|one| one.words == words || is_held).map(|one| one.rows.clone())).unwrap_or_default()
    }

    // What stands on the page

    pub fn plan(&self, asked: &SearchAsked) -> SearchPlan {
        let words = asked.words.as_str();
        let (found, shown, fitting) = (asked.found.as_deref(), self.shown.get(), self.fitting(words));
        // Whoever typed a film's whole name means the film.
        let is_named = found.is_some_and(|found| found.is_named) || shown.as_ref().is_some_and(|shown| shown.is_named);
        let is_describing = self.is_describing(words);
        let is_sure = !asked.is_question && self.is_sure() && self.wish.with(|wish| wish.as_ref().is_some_and(|wish| wish.words == words));
        let is_first = is_sure && (!is_named || self.first_for.with(|first| first.as_deref() == Some(words)));
        let is_waiting = is_first && is_describing && fitting.is_empty();
        let is_slow = self.is_slow.get();
        let has_device = !is_waiting || is_slow;
        let has_addons = has_device && (!asked.is_question || is_named);
        let current = shown.as_deref().filter(|shown| shown.words == words && found.is_some_and(|found| found.words == words));
        let head = match &asked.corrected {
            Some(name) => Some(SearchHead::Corrected(name.clone())),
            None => current.zip(found)
                .filter(|(shown, found)| {
                    shown.is_done && !shown.has_name && !found.meant.is_empty() && fitting.is_empty() && !is_describing && !asked.is_question
                })
                .map(|(_, found)| SearchHead::Meant(found.meant.clone())),
        };
        SearchPlan {
            has_questions_first: asked.is_question && !is_named,
            head,
            described_first: match (is_first, is_waiting) {
                (false, _) => None,
                (true, true) => is_slow.then_some(DescribedView::Blanks),
                (true, false) => Some(DescribedView::Rows { rows: fitting.clone(), is_dim: is_describing && is_slow }),
            },
            has_device,
            has_addons,
            lack: current.filter(|_| has_addons && !is_describing).and_then(|shown| SearchResults::lack(shown, found, !fitting.is_empty())),
            has_questions_last: asked.is_question && is_named,
            described_last: (!asked.is_question && !is_first && !fitting.is_empty()).then_some(fitting),
        }
    }

    fn lack(shown: &SearchShown, found: Option<&SearchFound>, is_described: bool) -> Option<LackView> {
        let lack = shown.lack?;
        if !shown.top.is_empty() { return Some(LackView::Missing) }
        let has_people = found.is_some_and(|found| !found.people.is_empty());
        if lack == SearchLack::NothingFound && (is_described || has_people) { return None }
        let has_others = has_people || found.is_some_and(|found| !found.yours.is_empty());
        Some(LackView::Notice { lack, is_below_others: has_others || is_described, has_ideas: lack == SearchLack::NothingFound })
    }

    /// The rows of the add-ons. One without titles is still waited for.
    pub fn groups(shown: &SearchShown) -> Vec<SearchGroup> {
        if shown.is_waiting { ["movie", "series"].map(|r#type| SearchGroup { r#type: r#type.to_owned(), items: Vec::new() }).into() } else { shown.groups.clone() }
    }

    // Finding

    /// What `work` gets whenever it changes.
    pub fn step(&self, asked: &SearchAsked, core: &Core) -> SearchStep {
        SearchStep {
            found: asked.found.clone(),
            answer: SearchResults::answer(&asked.asks, core),
            is_late: self.late.with(|late| late.as_deref() == Some(asked.asks.as_str())),
        }
    }

    /// Puts everything in order, away from the page. Another step ends this.
    pub async fn work(&self, asked: &SearchAsked, step: SearchStep) {
        let (Some(found), Some(finder)) = (step.found, asked.finder.clone()) else { return };
        let (held, asks) = (self.shown.peek(), asked.asks.clone());
        let next = blocking(move || {
            Arc::new(SearchShown::next(held.as_deref(), step.answer.as_deref(), &found, step.is_late, &score_of(&finder, &found.words, &asks)))
        }).await;
        self.shown.set(Some(next));
    }

    /// What the core was asked for, and how often. `wait` begins anew with another one.
    pub fn sent(&self, asks: &str, core: &Core) -> (Option<String>, u64) { (SearchResults::answer(asks, core).map(|_| asks.to_owned()), self.tries.get()) }

    pub async fn wait(&self, sent: (Option<String>, u64)) {
        self.late.set(None);
        if sent.0.is_none() { return }
        exec::seconds(6.0).await;
        self.late.set(sent.0);
    }

    pub fn is_held(&self) -> bool { self.shown.with(|shown| shown.as_ref().is_some_and(|shown| shown.is_held)) }

    /// For each change of `is_held`.
    pub async fn dim(&self, is_held: bool) {
        if !is_held { return self.is_dim.set(false) }
        exec::millis(600).await;
        self.is_dim.set(true);
    }

    /// For each of the words.
    pub async fn slow(&self) {
        self.is_slow.set(false);
        exec::millis(150).await;
        self.is_slow.set(true);
    }

    /// For each of the words.
    /// - `is_named`: the device has a title that is called exactly this, which is asked once the lists have answered.
    pub async fn describe(&self, words: &str, is_typed: bool, seen: SeenTitles, is_named: impl Fn() -> bool) {
        // The first time it reads the lists of the viewer's languages, which takes a while.
        let typed = words.to_owned();
        let found = blocking(move || Wished::new(&typed, SearchWords::this_year())).await.map(Rc::new);
        self.wish.put(Some(Wish { words: words.to_owned(), wish: found.clone() }));
        let Some(found) = found else { return self.described.put(None) };
        if is_typed { exec::millis(250).await }
        let rows = self.describes.rows(&found, seen, &Date::now().iso_day_in(&Calendar::viewers())).await;
        let is_named = untracked(is_named) || self.shown.peek_with(|shown| shown.as_ref().is_some_and(|shown| shown.words == words && shown.is_named));
        if found.is_sure && !is_named { self.first_for.set(Some(words.to_owned())) }
        self.described.put(Some(Described { words: words.to_owned(), rows: Rc::new(rows.unwrap_or_default()) }));
    }

    /// Everyone has answered. `finish` is called once this becomes true.
    pub fn is_done(&self, asked: &SearchAsked) -> bool {
        asked.found.as_ref().is_some_and(|found| found.words == asked.words) && !self.is_describing(&asked.words)
            && self.shown.with(|shown| shown.as_ref().is_some_and(|shown| shown.words == asked.words && shown.is_done))
    }

    pub fn finish(&self, asked: &SearchAsked) -> SearchEnd {
        let (Some(found), Some(shown)) = (&asked.found, self.shown.peek()) else { return SearchEnd::Nothing };
        if asked.is_question { return SearchEnd::Nothing }
        let fitting = untracked(|| self.fitting(&asked.words));
        if shown.has_nothing && !shown.is_still_asking && asked.corrected.is_none() && found.meant.len() == 1 && found.yours.is_empty() && found.people.is_empty()
            && fitting.is_empty() {
            return SearchEnd::Correct(found.meant[0].clone())
        }
        if self.announced.borrow().as_deref() == Some(asked.words.as_str()) || !fitting.is_empty() && shown.lack.is_some() { return SearchEnd::Nothing }
        *self.announced.borrow_mut() = Some(asked.words.clone());
        SearchEnd::Say(shown.spoken())
    }

    pub fn try_again(&self, asks: &str, core: &Core) {
        self.late.set(None);
        self.tries.update(|tries| *tries += 1);
        core.send(CoreCommand::Search { text: asks.to_owned() });
    }
}

/// What is said when there is nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct LackWords {
    pub title: String,
    pub text: String,
    pub note: Option<String>,
    pub can_try_again: bool,
}

impl SearchLack {
    /// - `is_still_asking`, `has_failed`: one of several add-ons is still being asked, or didn't answer.
    pub fn words(self, words: &str, is_below_others: bool, is_still_asking: bool, has_failed: bool, is_offline: bool) -> LackWords {
        match self {
            SearchLack::NothingFound => LackWords {
                title: if is_below_others { tr!("Nothing else called “%@”", words) } else { tr!("Nothing called “%@”", words) },
                text: tr!("Check the spelling, or try the name of someone in it."),
                note: if is_still_asking { Some(tr!("Some add-ons are still being asked.")) } else { has_failed.then(|| tr!("One of your add-ons didn’t answer.")) },
                can_try_again: has_failed,
            },
            SearchLack::Failed => LackWords {
                title: if is_offline { tr!("You’re offline") } else { tr!("The search didn’t work") },
                text: SearchLack::why(is_offline),
                note: None,
                can_try_again: true,
            },
        }
    }

    pub fn why(is_offline: bool) -> String {
        if is_offline { tr!("You can search again as soon as you’re online.") }
            else { tr!("Your add-ons gave no answer. They may be busy, or your connection may be weak.") }
    }
}
