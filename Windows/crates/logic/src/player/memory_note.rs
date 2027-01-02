//! Writes into the log what the app's memory is made of: when a film closes, and once when a film makes it much. Only numbers, and in English, as all of
//! the log.

use crate::player::PlayerLog;
use pplay_base::clock;
use std::cell::Cell;
use std::time::{Duration, Instant};

/// What the app's memory is made of, in bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryParts {
    /// All of it, as the system judges the app by. `None` if it doesn't say.
    pub all: Option<u64>,
    /// What lies in the graphics card's.
    pub graphics: u64,
    pub posters: u64,
    /// How many pictures there are for the timeline.
    pub previews: usize,
    /// What the player holds of the film.
    pub film: Option<String>,
}

pub struct MemoryNote {
    parts: Box<dyn Fn() -> MemoryParts>,
    most: Cell<u64>,
    said_much: Cell<bool>,
    /// `None` before the film moves for the first time, and once it is closed.
    looked: Cell<Option<Instant>>,
}

impl MemoryNote {
    const LOOKS: Duration = Duration::from_secs(10);
    const MUCH: u64 = 700 << 20;

    pub fn new(parts: impl Fn() -> MemoryParts + 'static) -> MemoryNote {
        MemoryNote { parts: Box::new(parts), most: Cell::new(0), said_much: Cell::new(false), looked: Cell::new(None) }
    }

    /// Call it as often as you like while the film is open.
    pub fn look(&self) {
        let now = clock::now();
        if self.looked.get().is_some_and(|looked| now - looked < MemoryNote::LOOKS) { return }
        self.looked.set(Some(now));
        let parts = (self.parts)();
        let Some(all) = parts.all else { return };
        self.most.set(self.most.get().max(all));
        if all > MemoryNote::MUCH && !self.said_much.replace(true) { self.say("it became much", &parts) }
    }

    pub fn close(&self) { if self.looked.take().is_some() { self.say("the film closes", &(self.parts)()) } }

    fn say(&self, why: &str, parts: &MemoryParts) { if let Some(words) = self.words(why, parts) { PlayerLog::note(&words) } }

    fn words(&self, why: &str, parts: &MemoryParts) -> Option<String> {
        let all = parts.all?;
        self.most.set(self.most.get().max(all));
        let film = parts.film.as_ref().map(|film| format!("{film}, ")).unwrap_or_default();
        Some(format!("Memory {} MB, as {why}: graphics {}, posters up to {}, {} previews, {film}at most {} in this film",
            all >> 20, parts.graphics >> 20, parts.posters >> 20, parts.previews, self.most.get() >> 20))
    }
}
