//! What was watched in the year that can be looked back on, as it was last known.

use super::YearTitle;
use crate::shell::TitleRef;
use pplay_base::places;
use pplay_base::seal::{Problem, Seal};
use pplay_base::tidy::Saved;
use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What was watched in the year that can be looked back on, as it was last known.
///
/// The account only has the last time of each title, so in January every one that is gone on with would leave the year. What is kept here stays in it.
/// The file is sealed, because it says what the viewer watches.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct KeptYear {
    pub number: i64,
    /// Without those that only the diary from Letterboxd knows.
    pub titles: Vec<YearTitle>,
}

const NEEDED: [&str; 5] = ["number", "titles.title", "titles.title.id", "titles.title.type", "titles.day"];

impl KeptYear {
    /// Adds what the account says of the year now, which counts more where it still dates a title in it. Nothing ever goes.
    pub fn with(&self, now: Vec<YearTitle>) -> KeptYear {
        let there: FxHashSet<(&str, &str)> = now.iter().map(|title| ids(&title.title)).collect();
        let others: Vec<YearTitle> = self.titles.iter().filter(|title| !there.contains(&ids(&title.title))).cloned().collect();
        KeptYear { number: self.number, titles: now.into_iter().chain(others).collect() }
    }

    // On the device

    fn name(number: i64, owner: &str) -> String { format!("Year-{number}-{owner}.json") }

    /// What was kept of this year for this account. `None` while the key can't be read, and then nothing may be written either.
    pub fn read(number: i64, owner: &str, folder: &Path, seal: impl FnOnce() -> Result<Seal, Problem>) -> Option<KeptYear> {
        let (seal, name) = (seal().ok()?, KeptYear::name(number, owner));
        let data = std::fs::read(folder.join(&name)).ok().and_then(|data| seal.open(&data, &name));
        let example = KeptYear { number: 0, titles: vec![YearTitle { title: TitleRef::default(), ..YearTitle::default() }] };
        let found: Option<KeptYear> = Saved::read(data.as_deref(), &example, &NEEDED);
        Some(found.filter(|found| found.number == number).unwrap_or(KeptYear { number, titles: Vec::new() }))
    }

    pub fn write(&self, owner: &str, folder: &Path, seal: impl FnOnce() -> Result<Seal, Problem>) {
        let name = KeptYear::name(self.number, owner);
        let closed = serde_json::to_vec(self).ok().zip(seal().ok()).and_then(|(data, seal)| seal.close(&data, &name).ok());
        if let Some(closed) = closed { let _ = places::write_whole(&folder.join(name), &closed); }
    }

    /// Nobody looks back any more.
    pub fn remove_all(folder: &Path) {
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = file.file_name();
            if name.to_str().is_some_and(|name| name.starts_with("Year-") && name.ends_with(".json")) { let _ = std::fs::remove_file(file.path()); }
        }
    }
}

fn ids(title: &TitleRef) -> (&str, &str) { (&title.r#type, &title.id) }
