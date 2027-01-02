//! The series' episodes over the film, to go to another one.

use std::sync::LazyLock;

use crate::core::Episode;
use crate::languages::folded;
use crate::player::pattern::Pattern;

pub struct EpisodesPanel;

impl EpisodesPanel {
    /// A short list is quicker to look through.
    pub fn has_field(episodes: &[Episode]) -> bool { episodes.len() > 20 }

    /// By name, or by number as in "12", "S2 E5" and "2x05". Anime also by its number in the whole series. `None` while nothing is looked for.
    /// A hidden name isn't given away.
    pub fn found<'a>(words: &str, episodes: &'a [Episode], hides_spoilers: bool) -> Option<Vec<&'a Episode>> {
        static BOTH: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^s?\s*(\d+)\s*[ex]\s*(\d+)$"));
        let words = words.trim();
        if words.is_empty() { return None }
        if let Some(both) = BOTH.find(words) {
            let number = |group: usize| both.group(group, words).and_then(|number| number.parse::<i64>().ok());
            if let (Some(season), Some(number)) = (number(1), number(2)) {
                return Some(episodes.iter().filter(|episode| episode.season == Some(season) && episode.episode == Some(number)).collect());
            }
        }
        if let Ok(number) = words.parse::<i64>() {
            let same: Vec<&Episode> = episodes.iter().filter(|episode| episode.episode == Some(number) || episode.overall == Some(number)).collect();
            if !same.is_empty() { return Some(same) }
        }
        let words = folded(words);
        Some(episodes.iter().filter(|episode| folded(&episode.covered_if(hides_spoilers).title).contains(&words)).take(60).collect())
    }
}
