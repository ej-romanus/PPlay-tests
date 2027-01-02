//! What the marks on a poster in the library say.

use super::Seen;
use crate::anime::AnimeCounts;
use crate::core::KeptTitle;
use pplay_base::{dates, tr};

impl KeptTitle {
    /// The core counts a series as watched after its first episode, but keeps the viewer's place in it until nothing is left. Of a film that
    /// was watched, only the credits may be left.
    pub fn seen(&self) -> Seen {
        let is_over = self.r#type == "movie" && self.watched && self.progress >= 0.9;
        if self.new_episodes > 0 || self.begun == Some(true) && !is_over { return Seen::Started }
        if self.watched { Seen::Watched } else { Seen::NotStarted }
    }

    /// What the marks and the line on its poster show, in words: "Season 2, episode 5, 42% watched".
    pub fn spoken_place(&self) -> String {
        if self.new_episodes > 0 {
            return tr!("New episodes: %@", self.new_episodes);
        }
        let part = if self.is_begun() {
            Some(tr!("%@ watched", dates::percent(self.progress)))
        } else if self.is_seen() {
            Some(tr!("Watched"; "single"))
        } else {
            None
        };
        let Some(episode) = self.episode else { return part.unwrap_or_default() };
        let place = match self.season {
            None => tr!("Episode %@", episode),
            Some(season) => {
                let place = tr!("Season %@, episode %@", season, episode);
                match AnimeCounts::shared().overall(&self.id, Some(season), Some(episode)) { Some(overall) => format!("{place} ({overall})"), None => place }
            }
        };
        match part { Some(part) => format!("{place}, {part}"), None => place }
    }

    /// "New episode", or how many there are.
    pub fn news(&self) -> Option<String> { (self.new_episodes > 0).then(|| tr!("%lld new", count = self.new_episodes)) }

    /// Past this only the credits are left.
    pub fn is_begun(&self) -> bool { self.progress > 0.01 && self.progress < 0.9 }

    /// A series counts as watched after its first episode, so only a film says it.
    pub fn is_seen(&self) -> bool { self.watched && self.r#type == "movie" && !self.is_begun() }
}
