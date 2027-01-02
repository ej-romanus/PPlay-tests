//! The lists that the viewer has kept.

use super::TitleList;
use pplay_base::tidy::Saved;
use pplay_base::{Settings, Signal};
use std::sync::Arc;

/// The lists that the viewer has kept, the newest first. Saved on this device.
pub struct KeptLists { lists: Signal<Arc<Vec<TitleList>>> }

pplay_base::shared!(KeptLists);

impl KeptLists {
    pub const KEY: &'static str = "KeptLists";
    pub const MOST: usize = 30;

    pub fn new() -> KeptLists {
        KeptLists { lists: Signal::new(Arc::new(Saved::list(Settings::data(KeptLists::KEY).as_deref(), &TitleList::default(), &["path"]).0)) }
    }

    pub fn lists(&self) -> Arc<Vec<TitleList>> { self.lists.get() }

    pub fn holds(&self, list: &TitleList) -> bool { self.lists.with(|lists| lists.iter().any(|one| one.path == list.path)) }

    /// In or out.
    pub fn toggle(&self, list: &TitleList) {
        let before = self.lists.peek();
        let mut lists: Vec<TitleList> = before.iter().filter(|one| one.path != list.path).cloned().collect();
        if lists.len() == before.len() {
            lists.insert(0, list.clone());
            lists.truncate(KeptLists::MOST);
        }
        if lists.is_empty() { Settings::remove(KeptLists::KEY) } else { Settings::set_json(KeptLists::KEY, &lists) }
        self.lists.set(Arc::new(lists));
    }
}

impl Default for KeptLists { fn default() -> KeptLists { KeptLists::new() } }
