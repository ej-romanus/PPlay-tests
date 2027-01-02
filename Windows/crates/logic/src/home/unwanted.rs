//! The titles that the viewer isn't interested in.

use crate::core::{Poster, PosterShape};
use pplay_base::tidy::Saved;
use pplay_base::{Settings, Signal, shared};
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// The titles that the viewer isn't interested in. Nothing suggests them any more: not Home, and not "More like this". Search still
/// finds them. Saved on this device.
pub struct Unwanted {
    /// The newest first.
    titles: Signal<Arc<Vec<Poster>>>,
    pub(super) ids: Signal<Arc<FxHashSet<String>>>,
}

shared!(Unwanted);

impl Unwanted {
    pub const KEY: &'static str = "Unwanted";
    /// A list for good would only grow, so the oldest go.
    pub const MOST: usize = 1000;

    pub fn new() -> Unwanted {
        let example = Poster { r#type: "movie".into(), shape: PosterShape::Poster, ..Poster::default() };
        let titles = Saved::list(Settings::data(Unwanted::KEY).as_deref(), &example, &["id"]).0;
        let ids = titles.iter().map(|title| title.id.clone()).collect();
        Unwanted { titles: Signal::new(Arc::new(titles)), ids: Signal::new(Arc::new(ids)) }
    }

    pub fn titles(&self) -> Arc<Vec<Poster>> { self.titles.get() }
    pub fn ids(&self) -> Arc<FxHashSet<String>> { self.ids.get() }
    pub fn has(&self, id: &str) -> bool { self.ids.with(|ids| ids.contains(id)) }

    pub fn add(&self, title: &Poster) {
        if self.ids.peek_with(|ids| ids.contains(&title.id)) { return }
        // Only what the list in the settings shows.
        let short = Poster {
            id: title.id.clone(),
            r#type: title.r#type.clone(),
            name: title.name.clone(),
            poster: title.poster.clone(),
            shape: title.shape,
            release: title.release.clone(),
            ..Poster::default()
        };
        let before = self.titles.peek();
        self.keep(std::iter::once(short).chain(before.iter().take(Unwanted::MOST - 1).cloned()).collect());
    }

    pub fn remove(&self, id: &str) { self.keep(self.titles.peek().iter().filter(|title| title.id != id).cloned().collect()) }

    fn keep(&self, next: Vec<Poster>) {
        if next.is_empty() { Settings::remove(Unwanted::KEY) } else { Settings::set_json(Unwanted::KEY, &next) }
        self.ids.set(Arc::new(next.iter().map(|title| title.id.clone()).collect()));
        self.titles.set(Arc::new(next));
    }
}

impl Default for Unwanted { fn default() -> Unwanted { Unwanted::new() } }
