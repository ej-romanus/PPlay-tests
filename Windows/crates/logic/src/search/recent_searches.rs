//! What was searched for lately.

use super::SearchName;
use pplay_base::{Settings, Signal};

/// What was searched for lately, newest first. It stays on this device.
pub struct RecentSearches { texts: Signal<Vec<String>> }

impl Default for RecentSearches { fn default() -> RecentSearches { RecentSearches::new() } }

fn is_same(one: &str, other: &str) -> bool { one.to_lowercase() == other.to_lowercase() }

impl RecentSearches {
    pub const LIMIT: usize = 8;
    const KEY: &'static str = "RecentSearches";

    pub fn new() -> RecentSearches {
        let mut texts = Settings::texts(RecentSearches::KEY).unwrap_or_default();
        texts.truncate(RecentSearches::LIMIT);
        RecentSearches { texts: Signal::new(texts) }
    }

    pub fn texts(&self) -> Vec<String> { self.texts.get() }

    pub fn add(&self, text: &str) {
        if text.is_empty() { return }
        let mut next = self.without(text);
        next.insert(0, text.to_owned());
        next.truncate(RecentSearches::LIMIT);
        self.store(next);
    }

    /// A title or a person was opened. Their name says more than the letters that led to it, unless something else did, such as a description.
    /// - `fits`: it is what was typed, or what was meant by it.
    pub fn opened(&self, name: &str, words: &str, fits: bool) {
        if !fits || name.is_empty() { return self.add(words) }
        // What was typed on the way there, also when Return has put it here already.
        if let Some(last) = self.texts.peek_with(|texts| texts.first().cloned())
            && (is_same(&last, words) || SearchName::new(name).plain().starts_with(SearchName::new(&last).plain())) {
            self.remove(&last);
        }
        self.add(name);
    }

    pub fn clear(&self) { self.store(Vec::new()) }
    pub fn remove(&self, text: &str) { self.store(self.without(text)) }

    /// Capitals make no difference.
    fn without(&self, text: &str) -> Vec<String> { self.texts.peek_with(|texts| texts.iter().filter(|one| !is_same(one, text)).cloned().collect()) }

    fn store(&self, next: Vec<String>) {
        Settings::set(RecentSearches::KEY, next.clone());
        self.texts.set(next);
    }
}
