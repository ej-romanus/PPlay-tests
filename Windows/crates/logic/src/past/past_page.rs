//! What the viewer has watched: how much of it, what took most of the time, and all of it by month.

use super::{PastMonth, PastWords, Years};
use crate::core::{Core, PastEntry, WatchedPast};
use pplay_base::{Calendar, Date, Signal, blocking};
use std::sync::Arc;

/// With its months, which take a while to sort out of thousands of titles.
#[derive(Clone, Debug, PartialEq)]
pub struct PastShown { pub past: Arc<WatchedPast>, pub months: Arc<Vec<PastMonth>> }

#[derive(Default)]
pub struct PastPage { shown: Signal<Option<PastShown>> }

impl PastPage {
    /// `None` until it is read.
    pub fn shown(&self) -> Option<PastShown> { self.shown.get() }

    /// Each time the page comes on screen or the core gets ready. It may be another one by the time the viewer comes back from a title.
    pub async fn read(&self, core: &Core) {
        let Some(now) = core.past().await else { return };
        if self.shown.peek_with(|shown| shown.as_ref().is_some_and(|shown| *shown.past == now)) { return }
        let past = Arc::new(now);
        Years::shared().look_at(past.clone(), &core.account.peek(), Date::now()).await;
        let sorted = past.clone();
        let months = blocking(move || Arc::new(PastWords::months(&sorted.titles, &Calendar::viewers()))).await;
        self.shown.set(Some(PastShown { past, months }));
    }

    /// The diary can come later than the page. Whenever Letterboxd's films are others.
    pub async fn has_new_diary(&self, core: &Core) {
        let Some(shown) = self.shown.peek() else { return };
        Years::shared().look_at(shown.past, &core.account.peek(), Date::now()).await;
    }

    /// What is read out for a card.
    /// - `shows_time`: how long they watched it stands below it.
    pub fn spoken(entry: &PastEntry, shows_time: bool) -> String {
        match PastWords::time(entry.seconds).filter(|_| shows_time) { Some(time) => format!("{}, {time}", entry.title.name), None => entry.title.name.clone() }
    }
}
