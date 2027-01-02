//! Clips that come in the place of a film.

use std::sync::LazyLock;

use pplay_base::tr;

use crate::player::pattern::Pattern;

/// Services that fetch a film first answer with a short clip that says so. It isn't the film, so nobody has watched anything.
pub struct StandInClip;

impl StandInClip {
    /// - `name`: the file's, as far as its address says.
    /// - `is_known`: a film or episode with a number in the lists, and none of those is as short as a clip.
    pub fn is_one(name: &str, length: f64, is_known: bool) -> bool {
        static WORDS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(
            r"^(?:torrent[ ._-]*)?(?:downloading|being[ ._-]*downloaded|not[ ._-]*cached|uncached|download[ ._-]*to[ ._-]*debrid|debrid[ ._-]*error)$"));
        if !(length > 0.0 && length <= 60.0) { return false }
        if is_known && length <= 30.0 { return true }
        let last = name.rsplit('/').next().unwrap_or(name);
        WORDS.is_in(last.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map_or(last, |(stem, _)| stem))
    }

    /// A trailer or a hoax under the film's name. Catalogues are a few minutes off, and never by this much.
    pub fn is_too_short(length: f64, expected: f64) -> bool { length > 0.0 && expected >= 40.0 * 60.0 && length < expected * 0.15 }

    /// A film or an episode is larger than this, and such a clip is smaller.
    pub const MOST: i64 = 60_000_000;

    /// Hardly anything came, where the add-on promised a film.
    pub fn is_too_small(size: i64, promised: Option<i64>) -> bool { size < StandInClip::MOST && promised.unwrap_or(0) > 600_000_000 }

    pub fn reason() -> String { tr!("This is only a clip that says the film isn’t ready at your service yet.") }
    pub fn short_reason() -> String { tr!("This file is far too short to be the film.") }
}

#[cfg(test)]
mod tests {
    use super::StandInClip;

    #[test]
    fn what_is_only_a_clip() {
        assert!(StandInClip::is_one("downloading_v2.mp4", 20.0, true));
        assert!(StandInClip::is_one("Torrent_Downloading.mp4", 50.0, false));
        assert!(StandInClip::is_one("not-cached.mp4", 45.0, true));
        assert!(!StandInClip::is_one("The Downloading Game.mkv", 50.0, false));
        assert!(!StandInClip::is_one("downloading.mp4", 5400.0, true));
        assert!(!StandInClip::is_one("trailer.mp4", 20.0, false));
        assert!(!StandInClip::is_one("downloading.mp4", 0.0, true));
    }

    #[test]
    fn what_is_far_too_short() {
        assert!(StandInClip::is_too_short(61.0, 120.0 * 60.0));
        assert!(!StandInClip::is_too_short(95.0 * 60.0, 120.0 * 60.0) && !StandInClip::is_too_short(0.0, 120.0 * 60.0));
        // A short film, and one whose length nobody knows.
        assert!(!StandInClip::is_too_short(60.0, 9.0 * 60.0) && !StandInClip::is_too_short(60.0, 0.0));
    }
}
