//! In which order a long list of tracks is shown. A file from a streaming service has thirty subtitles from Arabic to Vietnamese, and
//! the viewer's shouldn't have to be looked for.

use rustc_hash::FxHashMap;

use crate::languages::standard_compare;
use crate::player::PlayerTrack;
use crate::player::tracks::Spoken;

pub struct TrackOrder;

impl TrackOrder {
    /// So many are seen at once.
    pub const FEW: usize = 6;

    /// The numbers of the tracks: the languages that `wanted` names first, then the rest by name. Tracks of one language stay as the file has them.
    pub fn shown(tracks: &[&PlayerTrack], wanted: &[impl AsRef<str>]) -> Vec<i64> { TrackOrder::shown_beyond(tracks, wanted, TrackOrder::FEW) }

    /// - `most`: up to so many stay as they are.
    pub fn shown_beyond(tracks: &[&PlayerTrack], wanted: &[impl AsRef<str>], most: usize) -> Vec<i64> {
        if tracks.len() <= most { return tracks.iter().map(|track| track.id).collect() }
        let mut ranks: FxHashMap<&str, usize> = FxHashMap::default();
        for language in wanted.iter().map(AsRef::as_ref).filter(|language: &&str| !language.is_empty()) {
            let next = ranks.len();
            ranks.entry(language).or_insert(next);
        }
        let mut others: Vec<&str> = tracks.iter().map(|track| track.label.language.as_str()).filter(|language| !ranks.contains_key(language)).collect();
        others.sort_unstable();
        others.dedup();
        let mut others: Vec<(String, &str)> = others.into_iter().map(|one| (Spoken::name(one).unwrap_or_else(|| one.to_owned()), one)).collect();
        others.sort_by(|one, other| one.1.is_empty().cmp(&other.1.is_empty()).then_with(|| standard_compare(&one.0, &other.0)));
        for (_, language) in others { let next = ranks.len(); ranks.insert(language, next); }
        let mut sorted: Vec<&PlayerTrack> = tracks.to_vec();
        sorted.sort_by_key(|track| ranks.get(track.label.language.as_str()).copied().unwrap_or(0));
        sorted.into_iter().map(|track| track.id).collect()
    }

    /// The tracks in that order. Those that came later stand at the end.
    pub fn sorted<'a>(tracks: &[&'a PlayerTrack], order: &[i64]) -> Vec<&'a PlayerTrack> {
        let mut places: FxHashMap<i64, usize> = FxHashMap::default();
        for (place, id) in order.iter().enumerate() { places.entry(*id).or_insert(place); }
        let mut sorted = tracks.to_vec();
        sorted.sort_by_key(|track| places.get(&track.id).copied().unwrap_or(usize::MAX));
        sorted
    }

    // What the player's model asks for its lists.

    /// The film's own subtitles and the viewer's files, with the one that is shown. Add-ons can find hundreds, so theirs have a panel of their own.
    pub fn listed(subtitles: &[PlayerTrack]) -> Vec<&PlayerTrack> { subtitles.iter().filter(|track| track.label.addon.is_none() || track.selected).collect() }

    /// - `starts_at_chosen`: the language that is shown goes before all others. Whoever goes from one to the next needs them to stay.
    /// - `wished`: the language that subtitles are wanted in.
    /// - `heard`: that of the sound.
    pub fn of_subtitles(subtitles: &[PlayerTrack], starts_at_chosen: bool, wished: &str, heard: &str) -> Vec<i64> {
        let chosen = subtitles.iter().find(|track| track.selected).filter(|_| starts_at_chosen).map_or("", |track| track.label.language.as_str());
        let mine = Spoken::mine();
        let wanted: Vec<&str> = [chosen, wished].into_iter().chain(mine.iter().map(String::as_str)).chain([heard]).collect();
        TrackOrder::shown(&TrackOrder::listed(subtitles), &wanted)
    }

    /// For a second language, which is another one than those that are read and heard.
    pub fn for_second<'a>(tracks: &[&'a PlayerTrack], wished: &str, most: usize) -> Vec<&'a PlayerTrack> {
        let second = tracks.iter().find(|track| track.is_second).map_or("", |track| track.label.language.as_str());
        let mine = Spoken::mine();
        let wanted: Vec<&str> = [second, wished].into_iter().chain(mine.iter().map(String::as_str)).collect();
        TrackOrder::sorted(tracks, &TrackOrder::shown_beyond(tracks, &wanted, most))
    }

    /// - `wished`: the language that the sound is wanted in, or nothing for the film's own.
    pub fn of_sounds(audio: &[PlayerTrack], heard: &str, wished: Option<&str>) -> Vec<i64> {
        let mine = Spoken::mine();
        let wanted: Vec<&str> = [heard, wished.unwrap_or_default()].into_iter().chain(mine.iter().map(String::as_str)).collect();
        TrackOrder::shown(&audio.iter().collect::<Vec<_>>(), &wanted)
    }
}
