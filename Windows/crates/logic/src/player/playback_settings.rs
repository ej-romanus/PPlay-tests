//! What happens at an opening, a recap or the credits, and what the Playback page of Settings keeps.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use pplay_base::settings::Settings;
use pplay_base::{kept_enum, tr};

use crate::player::skips::SkipKind;
use crate::player::tracks::{Spoken, SubtitleChoice};

kept_enum!(
    /// What happens at an opening, a recap or the credits.
    pub enum SkipChoice {
        /// There for as long as the part lasts.
        Button = "button",
        /// Goes by itself, and comes back with the controls.
        Brief = "brief",
        AtOnce = "atOnce",
        Never = "never",
    }
);

impl SkipChoice {
    pub fn name(self) -> String {
        match self {
            SkipChoice::Button => tr!("Show a button"),
            SkipChoice::Brief => tr!("Button for 3 seconds"),
            SkipChoice::AtOnce => tr!("Skip at once"),
            SkipChoice::Never => tr!("Leave alone"),
        }
    }
}

/// What the Playback page of Settings keeps.
pub struct PlaybackSettings;

static DEVICE_ASKS: AtomicBool = AtomicBool::new(false);

impl PlaybackSettings {
    // The names it has on the device. The pages bind to them, and the player reads them.
    pub const SKIP_STEP: &'static str = "SkipStep";
    pub const GOES_BACK: &'static str = "GoesBackOnResuming";
    pub const OPENINGS: &'static str = "SkipsOpenings";
    pub const RECAPS: &'static str = "SkipsRecaps";
    pub const CREDITS: &'static str = "SkipsCredits";
    pub const PLAYS_NEXT: &'static str = "PlaysNextEpisode";
    pub const ASKS_AFTER: &'static str = "AsksAfterEpisodes";
    pub const HIDES_SPOILERS: &'static str = "HidesSpoilers";
    pub const SOUND: &'static str = "SoundLanguage";
    pub const JAPANESE_ANIME: &'static str = "JapaneseSoundForAnime";
    pub const PREFERS_ORIGINAL: &'static str = "OriginalSoundBeforeDubs";
    pub const SUBTITLES: &'static str = "SubtitleLanguage";
    pub const SHOWS_SUBTITLES: &'static str = "ShowsSubtitles";
    pub const FINDS_SUBTITLES: &'static str = "FindsMissingSubtitles";
    pub const WANTS_SOUNDS: &'static str = "SubtitlesWithSounds";
    pub const PICTURES: &'static str = "ShowsPicturesOnTimeline";
    pub const SUBTITLES_AFTER_SKIP: &'static str = "SubtitlesAfterSkippingBack";
    pub const SUBTITLE_SECONDS: &'static str = "SubtitleSecondsAfterSkippingBack";
    pub const SUBTITLES_WHILE_MUTED: &'static str = "SubtitlesWhileMuted";
    pub const CHANGES_SOURCE: &'static str = "ChangesSlowSource";
    pub const SWIPES_FOR_LEVELS: &'static str = "SwipesForLevels";
    pub const HOLDS_FOR_SPEED: &'static str = "HoldsForSpeed";
    pub const OPENS_SIDEWAYS: &'static str = "OpensSideways";

    pub const SKIP_STEPS: [i64; 4] = [5, 10, 15, 30];
    pub const USUAL_SKIP_STEP: i64 = 10;
    pub const STEPS_BACK: [i64; 3] = [0, 5, 10];
    pub const USUAL_STEP_BACK: i64 = 5;
    /// After how many episodes without a touch it asks if anyone is still there. 0 for never.
    pub const ASKINGS: [i64; 3] = [3, 5, 0];
    pub const USUAL_ASKING: i64 = 3;

    /// How far the skip buttons, two taps and the arrow keys go, in seconds.
    pub fn skip_step() -> i64 { kept(PlaybackSettings::SKIP_STEP, &PlaybackSettings::SKIP_STEPS).unwrap_or(PlaybackSettings::USUAL_SKIP_STEP) }

    /// A film that is taken up again starts this much earlier.
    pub fn goes_back() -> i64 { kept(PlaybackSettings::GOES_BACK, &PlaybackSettings::STEPS_BACK).unwrap_or(PlaybackSettings::USUAL_STEP_BACK) }

    pub fn plays_next() -> bool { Settings::bool(PlaybackSettings::PLAYS_NEXT).unwrap_or(true) }
    pub fn asks_after() -> i64 { kept(PlaybackSettings::ASKS_AFTER, &PlaybackSettings::ASKINGS).unwrap_or(PlaybackSettings::USUAL_ASKING) }
    /// Small pictures while the timeline is dragged, for which the film is opened a second time.
    pub fn shows_pictures() -> bool { Settings::bool(PlaybackSettings::PICTURES).unwrap_or(true) }
    /// Keeps the names and pictures of episodes that weren't watched out of sight.
    pub fn hides_spoilers() -> bool { Settings::bool(PlaybackSettings::HIDES_SPOILERS).unwrap_or(false) }

    /// A source that stalls gives way to the next one without asking.
    pub fn changes_source() -> bool { Settings::bool(PlaybackSettings::CHANGES_SOURCE).unwrap_or(false) }

    /// One finger up or down changes the brightness and the volume.
    pub fn swipes_for_levels() -> bool { Settings::bool(PlaybackSettings::SWIPES_FOR_LEVELS).unwrap_or(true) }
    /// A finger that stays on the film doubles its speed.
    pub fn holds_for_speed() -> bool { Settings::bool(PlaybackSettings::HOLDS_FOR_SPEED).unwrap_or(true) }

    pub fn choice(kind: SkipKind) -> SkipChoice {
        let key = match kind {
            SkipKind::Opening => PlaybackSettings::OPENINGS,
            SkipKind::Recap => PlaybackSettings::RECAPS,
            SkipKind::Credits | SkipKind::Preview => PlaybackSettings::CREDITS,
        };
        Settings::with(key, |value| value.and_then(|value| SkipChoice::from_raw(value.as_text()?))).unwrap_or(SkipChoice::Button)
    }

    // MARK: Languages

    /// Stands for the sound that a film starts with by itself.
    pub const FILMS_OWN: &'static str = "own";

    /// The language that films start in, or `None` for the film's own.
    pub fn sound() -> Option<String> {
        let kept = Settings::text(PlaybackSettings::SOUND).unwrap_or_else(Spoken::own);
        if kept == PlaybackSettings::FILMS_OWN { None } else { Some(kept) }
    }

    pub fn subtitles() -> String { Settings::text(PlaybackSettings::SUBTITLES).unwrap_or_else(Spoken::own) }

    pub fn shows_subtitles() -> SubtitleChoice {
        Settings::with(PlaybackSettings::SHOWS_SUBTITLES, |value| value.and_then(|value| SubtitleChoice::from_raw(value.as_text()?)))
            .unwrap_or(SubtitleChoice::Always)
    }

    pub fn wants_japanese_anime() -> bool { Settings::bool(PlaybackSettings::JAPANESE_ANIME).unwrap_or(true) }
    pub fn prefers_original() -> bool { Settings::bool(PlaybackSettings::PREFERS_ORIGINAL).unwrap_or(true) }
    pub fn finds_subtitles() -> bool { Settings::bool(PlaybackSettings::FINDS_SUBTITLES).unwrap_or(true) }
    /// Subtitles that also say what can be heard, for someone who can't. Until they choose here, what they chose for the whole device counts.
    pub fn wants_sounds() -> bool { Settings::bool(PlaybackSettings::WANTS_SOUNDS).unwrap_or_else(PlaybackSettings::device_wants_sounds) }
    pub fn device_wants_sounds() -> bool { DEVICE_ASKS.load(Relaxed) }
    pub fn set_device_wants_sounds(asks: bool) { DEVICE_ASKS.store(asks, Relaxed) }
    /// Only for those who ask for it: to everyone else, subtitles that come by themselves look like a mistake.
    pub fn subtitles_after_skip() -> bool { Settings::bool(PlaybackSettings::SUBTITLES_AFTER_SKIP).unwrap_or(false) }
    pub const SUBTITLE_TIMES: [i64; 6] = [5, 10, 15, 20, 30, 60];
    pub const USUAL_SUBTITLE_TIME: i64 = 10;
    /// How long those stay.
    pub fn subtitle_seconds() -> i64 {
        kept(PlaybackSettings::SUBTITLE_SECONDS, &PlaybackSettings::SUBTITLE_TIMES).unwrap_or(PlaybackSettings::USUAL_SUBTITLE_TIME)
    }
    pub fn subtitles_while_muted() -> bool { Settings::bool(PlaybackSettings::SUBTITLES_WHILE_MUTED).unwrap_or(true) }
}

fn kept(key: &str, among: &[i64]) -> Option<i64> { Settings::int(key).filter(|value| among.contains(value)) }
