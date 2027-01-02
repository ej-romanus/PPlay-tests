//! Several titles of the library that are picked to do one thing with all of them.

use crate::core::KeptTitle;
use rustc_hash::FxHashSet;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryPicking { ids: FxHashSet<String> }

impl LibraryPicking {
    pub fn ids(&self) -> &FxHashSet<String> { &self.ids }

    pub fn tap(&mut self, id: &str) { if !self.ids.remove(id) { self.ids.insert(id.to_owned()); } }

    /// What is no longer in the library, or not on the page any more, isn't picked either.
    pub fn keep_only(&mut self, titles: &[KeptTitle]) {
        let there: FxHashSet<&str> = titles.iter().map(|title| title.id.as_str()).collect();
        self.ids.retain(|id| there.contains(id.as_str()));
    }

    pub fn has_all(&self, titles: &[KeptTitle]) -> bool { !titles.is_empty() && titles.iter().all(|title| self.ids.contains(&title.id)) }

    pub fn tap_all(&mut self, titles: &[KeptTitle]) {
        self.ids = if self.has_all(titles) { FxHashSet::default() } else { titles.iter().map(|title| title.id.clone()).collect() }
    }

    pub fn picked(&self, titles: &[KeptTitle]) -> Vec<KeptTitle> { titles.iter().filter(|title| self.ids.contains(&title.id)).cloned().collect() }

    /// A series is marked on its page, by its episodes.
    pub fn films(titles: &[KeptTitle]) -> Vec<KeptTitle> { titles.iter().filter(|title| title.r#type == "movie").cloned().collect() }

    /// From so many on it is asked first. Fewer come back with a tap on Undo.
    pub const ASKED: usize = 11;

    /// The page shows it when a few titles go or come. A new list isn't such a change.
    pub fn is_small(old: &[&str], new: &[&str]) -> bool {
        if old.len().abs_diff(new.len()) > 12 { return false }
        let (old, new): (FxHashSet<&str>, FxHashSet<&str>) = (old.iter().copied().collect(), new.iter().copied().collect());
        (1..=12).contains(&old.symmetric_difference(&new).count())
    }
}
