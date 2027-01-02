//! Anime is counted in two ways: by season, and in one go from the first episode on. The add-ons say the first, and this knows
//! the second for every series whose episodes were seen once. It stays on this device.

use super::AnimeIndex;
use crate::core::{Episode, Title};
use crate::platform::KeptFile;
use pplay_base::places;
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// How many episodes come before each season.
pub type Before = BTreeMap<i64, i64>;

/// Window's thread only, where the episodes are named.
pub struct AnimeCounts {
    file: Rc<KeptFile<FxHashMap<String, Before>>>,
    index: AnimeIndex,
    known: RefCell<Arc<FxHashMap<String, Before>>>,
}

pplay_base::shared!(AnimeCounts);

impl AnimeCounts {
    fn new() -> AnimeCounts { AnimeCounts::with(places::cache().join("AnimeCounts.json"), AnimeIndex::shared().clone()) }

    /// The file is small, and the first name of an episode needs it.
    pub fn with(file: PathBuf, index: AnimeIndex) -> AnimeCounts {
        let known = std::fs::read(&file).ok().and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default();
        AnimeCounts { file: KeptFile::new(file), index, known: RefCell::new(Arc::new(known)) }
    }

    /// The number of an episode from the first one on. `None` where that says nothing new.
    pub fn overall(&self, title: &str, season: Option<i64>, episode: Option<i64>) -> Option<i64> {
        let episode = episode.filter(|episode| *episode > 0)?;
        Some(self.known.borrow().get(title)?.get(&season?)? + episode)
    }

    /// "S2 E1 (25)", or "S2 E1" for what is counted in one way only.
    pub fn number(&self, title: &str, season: Option<i64>, episode: Option<i64>) -> Option<String> {
        Some(AnimeCounts::named(season?, episode?, self.overall(title, season, episode)))
    }

    pub fn named(season: i64, episode: i64, overall: Option<i64>) -> String {
        match overall { Some(overall) => format!("S{season} E{episode} ({overall})"), None => format!("S{season} E{episode}") }
    }

    /// The same title, with what is known in its episodes.
    pub fn counted(&self, mut title: Title) -> Title {
        let known = self.known.borrow();
        let (Some(details), Some(before)) = (&mut title.details, known.get(&title.id)) else { return title };
        for episode in &mut details.videos {
            episode.overall =
                episode.season.and_then(|season| before.get(&season)).zip(episode.episode.filter(|number| *number > 0)).map(|(before, number)| before + number);
        }
        title
    }

    /// Finds out whether a title is anime, and counts its episodes. False if nothing changed.
    pub async fn learn(&self, title: &Title) -> bool {
        let Some(details) = &title.details else { return false };
        let Some(first) = details.videos.first() else { return false };
        let before = AnimeCounts::before(&details.videos);
        if before == *self.known.borrow().get(&title.id).unwrap_or(&Before::new()) { return false }
        if !before.is_empty() && title.r#type != "anime" && !self.index.is_anime(&first.id, &details.genres).await { return false }
        let mut known = self.known.borrow_mut();
        let all = Arc::make_mut(&mut known);
        if before.is_empty() { all.remove(&title.id); } else { all.insert(title.id.clone(), before); }
        self.file.write(known.clone());
        true
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) { self.file.flush().await }

    pub fn before(videos: &[Episode]) -> Before {
        let mut numbers: FxHashMap<i64, (i64, i64)> = FxHashMap::default();
        for (season, episode) in videos.iter().filter_map(|video| video.season.zip(video.episode)).filter(|(season, episode)| *season > 0 && *episode > 0) {
            let old = numbers.entry(season).or_insert((episode, episode));
            *old = (old.0.min(episode), old.1.max(episode));
        }
        let (mut before, mut total, mut season) = (Before::new(), 0, 1);
        // After a season that isn't there, nobody knows how many came before.
        while let Some((first, last)) = numbers.get(&season) {
            if total > 0 && *first > total {
                // The add-on goes on counting by itself.
                total = *last;
            } else {
                if total > 0 { before.insert(season, total); }
                total += last;
            }
            season += 1;
        }
        before
    }
}
