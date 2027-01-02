//! The search of a small panel over the film.

use super::{SearchFound, SearchShown, SearchWords, TitleFinder, TitleFit};
use crate::core::{Core, CoreCommand, Poster, Search};
use pplay_base::{Signal, blocking, exec};
use std::cell::RefCell;
use std::sync::Arc;

/// What the add-ons have answered, and whether they had long enough to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchStep { pub found: Option<Arc<SearchFound>>, pub answer: Option<Arc<Search>>, pub is_late: bool }

/// How well a title fits the words, or else what the add-ons were asked for in their place.
pub(super) fn score_of<'a>(finder: &'a TitleFinder, words: &str, asks: &str) -> impl Fn(&Poster, usize) -> Option<TitleFit> + use<'a> {
    let (typed, other) = (SearchWords::new(words), (asks != words).then(|| SearchWords::new(asks)));
    move |poster, place| finder.score(poster, &typed, place).or_else(|| finder.score(poster, other.as_ref()?, place))
}

/// The search of a small panel over the film. It knows and sorts titles as the page of Search does, and what is there stays while the next words are
/// looked up.
#[derive(Default)]
pub struct PanelSearch {
    shown: Signal<Option<Arc<SearchShown>>>,
    found: Signal<Option<Arc<SearchFound>>>,
    late: Signal<Option<String>>,
    finder: RefCell<Option<Arc<TitleFinder>>>,
}

impl PanelSearch {
    pub fn shown(&self) -> Option<Arc<SearchShown>> { self.shown.get() }

    /// Everything there is, the best first.
    pub fn titles(&self) -> Vec<Poster> {
        let (found, shown) = (self.found.get(), self.shown.get());
        found.iter().flat_map(|found| &found.yours).map(Poster::from).chain(shown.iter().flat_map(|shown| shown.lines()).cloned()).collect()
    }

    /// Nothing more will come for these words.
    pub fn is_done(&self, words: &str) -> bool {
        self.found.with(|found| found.as_ref().is_some_and(|found| found.words == words))
            && self.shown.with(|shown| shown.as_ref().is_some_and(|shown| shown.words == words && shown.is_done))
    }

    /// `sort` takes it whenever it changes.
    pub fn step(&self, core: &Core) -> SearchStep {
        let found = self.found.get();
        let asks = found.as_ref().map(|found| found.asks.as_str());
        let answer = core.search.get().filter(|search| Some(search.text.as_str()) == asks);
        let is_late = self.late.with(|late| late.is_some() && late.as_deref() == asks);
        SearchStep { answer, is_late, found }
    }

    /// The device's own titles at once, and the add-ons after a pause in the typing. Other words end this.
    pub async fn look(&self, words: &str, core: &Core) {
        if words.is_empty() {
            self.shown.set(None);
            self.found.set(None);
            return self.late.set(None)
        }
        let ready = self.finder.borrow().clone();
        let finder = match ready {
            Some(ready) => ready,
            None => {
                let kept = core.known().await.unwrap_or_default();
                let made = blocking(move || Arc::new(TitleFinder::new(Vec::new(), kept))).await;
                self.finder.replace(Some(made.clone()));
                made
            }
        };
        let words = words.to_owned();
        let now = blocking(move || Arc::new(finder.find(&words))).await;
        self.found.set(Some(now.clone()));
        self.late.set(None);
        if !core.search.peek_with(|search| search.as_ref().is_some_and(|search| search.text == now.asks)) {
            exec::millis(300).await;
            core.send(CoreCommand::Search { text: now.asks.clone() });
        }
        exec::seconds(6.0).await;
        self.late.set(Some(now.asks.clone()));
    }

    /// Puts it in order, away from the panel. Another step ends this.
    pub async fn sort(&self, step: SearchStep) {
        let finder = self.finder.borrow().clone();
        let (Some(found), Some(finder)) = (step.found, finder) else { return };
        let held = self.shown.peek();
        let next = blocking(move || {
            Arc::new(SearchShown::next(held.as_deref(), step.answer.as_deref(), &found, step.is_late, &score_of(&finder, &found.words, &found.asks)))
        }).await;
        self.shown.set(Some(next));
    }
}
