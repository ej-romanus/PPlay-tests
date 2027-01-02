//! What the viewer chose by hand in one film or series.

use pplay_base::Settings;
use pplay_base::tidy::Saved;
use serde::{Deserialize, Serialize};

use crate::player::PictureLook;
use crate::player::tracks::TrackLabel;

/// What the viewer chose by hand in one film or series, and how they want to see it. It stays with that title, whatever the settings say.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeptTracks {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<TrackLabel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<TrackLabel>,
    /// They turned the subtitles off.
    pub hides_subtitles: bool,
    /// A second language below the first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub second: Option<TrackLabel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureLook>,
    /// Subtitles from the same place are mostly as much too soon or too late in every episode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay: Option<KeptDelay>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct KeptDelay {
    /// How much later they are shown.
    pub seconds: f64,
    /// The subtitles that it was set for.
    pub subtitles: TrackLabel,
}

impl KeptDelay {
    pub fn fits(&self, other: &TrackLabel) -> bool {
        self.subtitles.is_added == other.is_added && self.subtitles.addon == other.addon && self.subtitles.fit(other) > 0
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Entry { title: String, tracks: KeptTracks }

const KEY: &str = "KeptTracks";
const MOST: usize = 300;

impl KeptTracks {
    pub fn of(title: &str) -> KeptTracks { KeptTracks::of_any(&[title]).unwrap_or_default() }

    /// - `titles`: the numbers of one series at different sites. What was chosen last counts.
    pub fn of_any(titles: &[impl AsRef<str>]) -> Option<KeptTracks> {
        entries().into_iter().rfind(|entry| titles.iter().any(|title| title.as_ref() == entry.title)).map(|entry| entry.tracks)
    }

    /// The titles that were chosen in longest ago make room.
    pub fn keep(tracks: &KeptTracks, title: &str) { KeptTracks::keep_for_all(tracks, &[title]) }

    pub fn keep_for_all(tracks: &KeptTracks, titles: &[impl AsRef<str>]) {
        let mut all = entries();
        all.retain(|entry| !titles.iter().any(|title| title.as_ref() == entry.title));
        all.drain(..all.len().saturating_sub(MOST.saturating_sub(titles.len())));
        all.extend(titles.iter().map(|title| Entry { title: title.as_ref().to_owned(), tracks: tracks.clone() }));
        Settings::set_json(KEY, &all);
    }

    /// The whole list as it is stored, to see whether it is still the same.
    pub fn data() -> Option<Vec<u8>> { Settings::data(KEY) }

    /// Whether the list is still what `data` gave, without a copy of it.
    pub fn is_still(data: Option<&[u8]>) -> bool { Settings::with(KEY, |value| value.and_then(|value| value.as_data()) == data) }
}

fn entries() -> Vec<Entry> {
    let data = KeptTracks::data();
    let example = KeptTracks {
        sound: Some(TrackLabel::default()), subtitles: Some(TrackLabel::default()), second: Some(TrackLabel::default()), picture: Some(PictureLook::default()),
        ..KeptTracks::default()
    };
    Saved::list(data.as_deref(), &Entry { title: String::new(), tracks: example }, &["title", "tracks"]).0
}
