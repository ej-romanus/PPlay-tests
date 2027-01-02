//! Which sound and which subtitles a film plays with, and where subtitles come from.

mod found_list;
mod kept_tracks;
mod line_net;
mod online_subtitle;
mod origin;
mod speech;
mod spoken;
mod subtitle_fit;
mod subtitle_help;
mod subtitle_search;
mod track_label;
mod track_names;
mod track_order;
mod track_wish;
mod track_wishes;

pub use found_list::{FoundGroup, FoundID, FoundLanguage, FoundLine, FoundList};
pub use kept_tracks::{KeptDelay, KeptTracks};
pub use line_net::LineNet;
pub use online_subtitle::{Guess, OnlineSubtitle, ReleaseName, SubtitleMatch};
pub use origin::Origin;
pub use speech::{Fit, Heard, PlacePair, Speech, SubtitlePlaces, SubtitleTiming};
pub use spoken::Spoken;
pub use subtitle_fit::{FitAnswer, FitClues, FitPlan, FitState, FitsSubtitles, SubtitleFit, SubtitleFitter};
pub use subtitle_help::{LendsSubtitles, SubtitleHelp};
pub use subtitle_search::{FoundSubtitle, SearchState, SearchSubject, SubtitleSearch};
pub use track_label::{TrackKind, TrackLabel, TrackMarks};
pub use track_names::{ToldTrack, TrackName};
pub use track_order::TrackOrder;
pub use track_wish::{SubtitleChoice, TrackWish};
pub use track_wishes::TrackWishes;

#[cfg(test)]
mod fit_tests;
#[cfg(test)]
mod online_tests;
#[cfg(test)]
mod tests;
