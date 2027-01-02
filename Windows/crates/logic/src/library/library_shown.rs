//! What the library shows for its chips and its words.

use super::library_filter::{LibraryFilter, SearchNames};
use crate::core::KeptTitle;
use pplay_base::Signal;
use std::cell::RefCell;
use std::sync::Arc;

struct Last { filter: LibraryFilter, titles: Arc<Vec<KeptTitle>>, names: Arc<SearchNames>, shown: Arc<Vec<KeptTitle>> }

/// What the library shows for its chips and its words. The page asks for it at each redraw, and it is only worked out when something changed.
#[derive(Default)]
pub struct LibraryShown {
    names: Signal<Arc<SearchNames>>,
    last: RefCell<Option<Last>>,
}

impl LibraryShown {
    pub fn of(&self, titles: &Arc<Vec<KeptTitle>>, filter: &LibraryFilter) -> Arc<Vec<KeptTitle>> {
        if !filter.is_on() { return titles.clone() }
        let names = self.names.get();
        if let Some(last) = &*self.last.borrow()
            && last.filter == *filter
            && last.names.len() == names.len()
            && (Arc::ptr_eq(&last.titles, titles) || last.titles == *titles)
        {
            return last.shown.clone();
        }
        let shown = Arc::new(filter.of(titles, &names));
        *self.last.borrow_mut() = Some(Last { filter: filter.clone(), titles: titles.clone(), names, shown: shown.clone() });
        shown
    }

    /// Dropped before its end, it changes nothing.
    pub async fn prepare(&self, titles: &[KeptTitle]) {
        let all = titles.iter().map(|title| title.name.clone()).collect();
        let next = LibraryFilter::names(all, self.names.peek()).await;
        self.names.put(Arc::new(next));
    }
}
