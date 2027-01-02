//! What is over, once a film or an episode has ended and nothing follows it.

use pplay_base::{Calendar, Date, tr};

use crate::core::{Details, Episode};
use crate::title::TitleWords;

/// What is over, once a film or an episode has ended and nothing follows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Ending {
    /// A film, or an episode in the midst of others.
    Watched,
    /// All there is of a series.
    Series { seasons: i64, episodes: i64 },
    /// The series goes on, and this says when: "Season 3 begins on March 2".
    Waits(String),
}

impl Ending {
    pub fn is_finished(&self) -> bool { matches!(self, Ending::Series { .. }) }

    /// - `video`: the episode that has just ended. The core may not count it as watched yet.
    pub fn of(details: Option<&Details>, video: Option<&str>) -> Ending { Ending::of_then(details, video, Date::now(), &Calendar::viewers()) }

    pub fn of_then(details: Option<&Details>, video: Option<&str>, now: Date, calendar: &Calendar) -> Ending {
        let (Some(details), Some(video)) = (details, video) else { return Ending::Watched };
        // Specials don't count, and neither does anything without a number: nobody knows what follows it.
        let all: Vec<&Episode> = details.videos.iter().filter(|one| one.season.is_some() && one.episode.is_some() && one.season != Some(0)).collect();
        if !all.iter().any(|one| one.id == video) { return Ending::Watched }
        if let Some(coming) = TitleWords::next_episode(all.iter().copied(), now, calendar) { return Ending::Waits(coming) }
        if !(details.is_last(video) && all.iter().all(|one| one.watched || one.id == video)) { return Ending::Watched }
        let mut seasons: Vec<Option<i64>> = all.iter().map(|one| one.season).collect();
        seasons.sort_unstable();
        seasons.dedup();
        Ending::Series { seasons: seasons.len() as i64, episodes: all.len() as i64 }
    }

    /// The small line above the name.
    pub fn words(&self) -> String { if self.is_finished() { tr!("You finished") } else { tr!("You watched") } }

    /// Below the name. `None` for a film.
    pub fn facts(&self) -> Option<String> {
        match self {
            Ending::Watched => None,
            Ending::Series { seasons, episodes } => Some([tr!("%lld seasons", count = *seasons), tr!("%lld episodes", count = *episodes)].join(", ")),
            Ending::Waits(coming) => Some(coming.clone()),
        }
    }

    /// One for each season, unless it is the only one. A row of more than that would be a line.
    pub fn dots(&self) -> i64 { match self { Ending::Series { seasons, .. } if *seasons > 1 => (*seasons).min(12), _ => 0 } }

    pub fn spoken(&self, name: &str) -> String { if self.is_finished() { tr!("You finished %@", name) } else { tr!("You watched %@", name) } }
}
