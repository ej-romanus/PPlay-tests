//! A sound track or subtitle as the player lists it.

use crate::player::TrackSound;
use crate::player::tracks::TrackLabel;

/// What subtitles are made of, which decides what can be changed about them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SubtitleKind {
    #[default]
    Plain,
    /// ASS and SSA, with a look of their own.
    Styled,
    Pictures,
}

impl SubtitleKind {
    /// - `codec`: as a player says it, or what a file's name ends with.
    pub fn of(codec: &str) -> SubtitleKind {
        let codec = codec.to_lowercase();
        if codec.ends_with("ass") || codec.ends_with("ssa") { return SubtitleKind::Styled }
        if ["pgs", "sup", "vobsub", "dvd", "dvb"].iter().any(|one| codec.contains(one)) { SubtitleKind::Pictures } else { SubtitleKind::Plain }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerTrack {
    /// Its place among the film's sound tracks or subtitles, from 1. After the film's own subtitles come the item's files
    /// and then the added ones, each in their order, also those that can't be read.
    pub id: i64,
    pub name: String,
    pub selected: bool,
    /// The same in words that fit other films too.
    pub label: TrackLabel,
    /// Shown below the selected subtitles, as a second language.
    pub is_second: bool,
    pub kind: SubtitleKind,
    /// Only of a sound track.
    pub sound: TrackSound,
    /// It is chosen, and its file isn't here yet.
    pub is_loading: bool,
}
