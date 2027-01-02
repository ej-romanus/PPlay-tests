//! What the viewer looks for in their library.

use crate::core::KeptTitle;
use crate::languages::standard_contains;
use crate::search::SearchName;
use pplay_base::{blocking, kept_enum};
use rustc_hash::FxHashMap;
use std::sync::Arc;

kept_enum!(
    /// Every title is in one of them.
    pub enum Seen { NotStarted = "Not started", Started = "Started", Watched = "Watched" }
);

/// Names of titles, ready to be compared.
pub type SearchNames = FxHashMap<String, Arc<SearchName>>;

/// What the viewer looks for in their library. The core knows only types and orders, so this is done here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryFilter {
    pub text: String,
    /// `None` for all.
    pub seen: Option<Seen>,
}

impl LibraryFilter {
    pub fn words(&self) -> &str { self.text.trim() }
    /// The whole library has to be here for it, and not only the first pages.
    pub fn is_on(&self) -> bool { self.seen.is_some() || !self.words().is_empty() }

    /// - `names`: the names of the titles, ready to be compared. While one is missing its words are looked for as they are.
    pub fn of(&self, titles: &[KeptTitle], names: &SearchNames) -> Vec<KeptTitle> {
        let titles = titles.iter().filter(|title| self.seen.is_none_or(|seen| title.seen() == seen)).collect();
        LibraryFilter::fitting(titles, self.words(), names, |title| &title.name).into_iter().cloned().collect()
    }

    /// Whole names first, then those that begin like this, then those with the words, and at last those that only have the letters somewhere.
    /// Those that fit as well stay in their order.
    pub fn fitting<T: Copy>(titles: Vec<T>, text: &str, names: &SearchNames, name: impl Fn(&T) -> &str) -> Vec<T> {
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.is_empty() { return titles }
        let typed = SearchName::new(text);
        let mut found: [Vec<T>; 4] = Default::default();
        for title in titles {
            let name = name(&title);
            if let Some(known) = names.get(name).filter(|_| !typed.is_empty()) {
                // One or two letters are in the middle of nearly everything.
                if let Some(fit) = known.fit(&typed) { found[2 - fit as usize].push(title) }
                    else if typed.letter_count() > 2 && known.plain().contains(typed.plain()) { found[3].push(title) }
            } else if words.iter().all(|word| standard_contains(name, word)) { found[2].push(title) }
        }
        found.concat()
    }

    /// Takes a moment for thousands, so it doesn't happen on the page.
    /// - `known`: those that needn't be read again.
    pub async fn names(all: Vec<String>, known: Arc<SearchNames>) -> SearchNames {
        blocking(move || {
            let mut names = SearchNames::with_capacity_and_hasher(all.len(), Default::default());
            for name in all {
                if names.contains_key(&name) { continue }
                let ready = known.get(&name).cloned().unwrap_or_else(|| Arc::new(SearchName::new(&name)));
                names.insert(name, ready);
            }
            names
        }).await
    }
}
