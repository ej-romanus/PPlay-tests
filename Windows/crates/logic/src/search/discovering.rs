//! The core has one list of Discover open. Whoever shows it opens it for themselves, and can tell by the owner whether what is there is still theirs.

use super::DiscoverTrail;
use crate::core::{Core, CoreCommand};
use crate::shell::Places;
use pplay_base::exec;
use std::cell::Cell;

impl Places {
    /// For somebody who shows the core's one list. No two have the same.
    pub fn new_discover_owner() -> u64 {
        thread_local! { static LAST: Cell<u64> = const { Cell::new(0) }; }
        LAST.set(LAST.get() + 1);
        LAST.get()
    }

    /// - `trail`: the choices that lead to the list. Empty for the first list there is.
    pub async fn open_discover_for(&self, owner: u64, trail: &[String], core: &Core) {
        // Whoever had it before must not close it once it is this one's.
        if self.discover_owner.peek() != Some(owner) { self.discover_owner.set(None) }
        // A row that Home remembers from last time is only known once the core has the rows of today.
        for _ in 0..20 {
            if trail.is_empty() || !core.board.peek_with(|rows| rows.is_empty()) { break }
            exec::millis(50).await;
        }
        DiscoverTrail::follow(trail, async |choice| core.run(CoreCommand::OpenDiscover { choice: choice.map(str::to_owned) }).await.is_ok()).await;
        self.discover_owner.set(Some(owner));
    }

    pub fn close_discover(&self, core: &Core) {
        self.discover_owner.set(None);
        core.send(CoreCommand::CloseDiscover {});
    }

    /// Its list is open in the core.
    pub fn has_discover(&self, owner: u64) -> bool { self.discover_owner.get() == Some(owner) }
}
