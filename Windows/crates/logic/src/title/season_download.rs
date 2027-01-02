//! Which episodes of a season can be downloaded together.

use super::Season;
use crate::core::Episode;
use pplay_base::tr;
use rustc_hash::FxHashSet;

/// Which episodes of a season can be downloaded together.
#[derive(Clone, Debug, PartialEq)]
pub struct SeasonOffer { pub name: String, pub episodes: Vec<Episode> }

const FEW: usize = 3;

impl SeasonOffer {
    /// - `next`: the one that Play starts.
    /// - `is_here`: it is on the device or on its way there.
    pub fn all(season: &Season, next: Option<&str>, is_here: impl Fn(&Episode) -> bool) -> Vec<SeasonOffer> {
        let missing: Vec<&Episode> = season.episodes.iter().filter(|episode| !episode.upcoming && !is_here(episode)).collect();
        let new: Vec<&Episode> = missing.iter().copied().filter(|episode| !episode.watched).collect();
        if missing.is_empty() { return vec![] }
        // From where the viewer is. In a season they aren't at, from its beginning.
        let place = season.episodes.iter().position(|episode| Some(episode.id.as_str()) == next).unwrap_or(0);
        let ahead: FxHashSet<&str> = season.episodes[place..].iter().map(|episode| episode.id.as_str()).collect();
        let coming: Vec<&Episode> = new.iter().copied().filter(|episode| ahead.contains(episode.id.as_str())).collect();
        let offer = |name: String, episodes: &[&Episode]| SeasonOffer { name, episodes: episodes.iter().copied().cloned().collect() };
        let mut offers = vec![];
        if coming.len() > FEW { offers.push(offer(tr!("The next %@", FEW), &coming[..FEW])) }
        if !new.is_empty() && new.len() < missing.len() { offers.push(offer(tr!("The %lld you haven’t watched", count = new.len() as i64), &new)) }
        let (is_whole, count) = (missing.len() == season.episodes.len(), missing.len() as i64);
        offers.push(offer(if is_whole && count > 1 { tr!("All %lld episodes", count = count) } else { tr!("%lld episodes", count = count) }, &missing));
        offers
    }

    /// Something of the season is out, so there is a button for it.
    pub fn is_offered(season: &Season) -> bool { season.episodes.iter().any(|episode| !episode.upcoming) }

    /// What the question above the offers says: its title, and the words under it.
    pub fn question(season: &Season, offers: &[SeasonOffer]) -> (String, String) {
        if offers.is_empty() { return (tr!("All of them are here"), tr!("Every episode that is out is on this device or on its way.")) }
        (tr!("Download %@", season.name()), tr!("They come in one after the other, also when you leave this page."))
    }

    /// The button that only closes the question.
    pub fn leave(offers: &[SeasonOffer]) -> String { if offers.is_empty() { tr!("OK") } else { tr!("Cancel") } }
}
