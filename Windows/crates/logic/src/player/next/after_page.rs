//! What to watch once a film is over that nothing follows.

use std::cell::{Cell, RefCell};

use pplay_base::Signal;

use crate::core::Poster;

/// What to watch once a film is over that nothing follows: others like it, without those the viewer has seen.
#[derive(Default)]
pub struct AfterFilm {
    pub titles: Signal<Vec<Poster>>,
    asked: RefCell<Option<String>>,
}

impl AfterFilm {
    pub fn new() -> AfterFilm { AfterFilm::default() }

    /// The lists take a moment to come, so they are asked before the film is over.
    pub fn is_soon(time: f64, length: f64) -> bool { length > 0.0 && time > (length * 0.8).max(length - 600.0) }

    /// - `find`: goes to the lists.
    pub async fn look(&self, title: &str, find: impl AsyncFnOnce() -> Vec<Poster>) {
        if self.asked.borrow().as_deref() == Some(title) { return }
        *self.asked.borrow_mut() = Some(title.to_owned());
        self.titles.set(Vec::new());
        // Closed before the lists came, it can ask again.
        let asking = Asking { after: self, title, is_over: Cell::new(false) };
        let mut found = find().await;
        asking.is_over.set(true);
        found.retain(|poster| poster.id != title);
        if self.asked.borrow().as_deref() == Some(title) { self.titles.set(found) }
    }
}

/// Work that is cancelled is dropped where it waits, and then this is all that hears of it.
struct Asking<'a> { after: &'a AfterFilm, title: &'a str, is_over: Cell<bool> }

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        let mut asked = self.after.asked.borrow_mut();
        if !self.is_over.get() && asked.as_deref() == Some(self.title) { *asked = None }
    }
}
