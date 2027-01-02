//! The sentences in the player that depend on what it does.

use std::sync::LazyLock;

use crate::player::look::{HDRLift, PictureLook, PicturePreset, PictureSettings, PictureShape};
use crate::player::pattern::Pattern;
use crate::player::PlayerPick;
use crate::player::tracks::{Spoken, TrackKind, TrackLabel};
use crate::player::{Clock, PlayerTrack};
use pplay_base::{dates, tr};

pub struct PlayerWords;

impl PlayerWords {
    pub fn speed(value: f64) -> String { format!("{}×", dates::number(value)) }

    /// "S1:E2 “Night Shift”" from "S1 E2, Night Shift". What isn't an episode stays as it is.
    pub fn episode(detail: &str) -> String {
        let Some((number, name)) = numbered(detail) else { return detail.to_owned() };
        let number = number.replace(" E", ":E");
        if name.is_empty() { number } else { format!("{number} “{name}”") }
    }

    /// "Season 1, episode 2: Night Shift"
    pub fn spelled(detail: &str) -> String {
        let Some((number, name)) = numbered(detail) else { return detail.to_owned() };
        // "S1 E2", or "E2" and "E2 (14)".
        let words = match number.split_once(' ') {
            Some((season, episode)) if number.starts_with('S') => tr!("Season %@, episode %@", without_first(season), without_first(episode)),
            _ => tr!("Episode %@", without_first(number)),
        };
        if name.is_empty() { words } else { format!("{words}: {name}") }
    }

    /// The name of a track, and what else is known of it.
    pub fn parts(track: &str) -> (&str, &str) { track.split_at(track.find(", ").unwrap_or(track.len())) }

    /// A track in a word or two, for its button.
    pub fn short(track: &PlayerTrack) -> String {
        let name = Spoken::name_of(&track.label.language, track.label.variant.as_deref()).unwrap_or_else(|| PlayerWords::parts(&track.name).0.to_owned());
        match track.label.kind {
            TrackKind::Signs => tr!("%@, signs", name),
            TrackKind::Commentary => if TrackLabel::is_extra(&track.label.title) { track.label.title.clone() } else { tr!("Commentary") },
            TrackKind::Described => tr!("%@, described", name),
            TrackKind::Dialogue | TrackKind::Deaf => name,
        }
    }

    /// How the picture is shown, for its button.
    pub fn picture(look: &PictureLook) -> String { PlayerWords::picture_usually(look, PictureSettings::preset()) }
    pub fn picture_usually(look: &PictureLook, usual: PicturePreset) -> String {
        let preset = look.preset.unwrap_or(usual);
        if preset != PicturePreset::Plain { return preset.name() }
        let is_plain = look.colours.are_plain() && look.lift.unwrap_or(HDRLift::Off) == HDRLift::Off && look.shape == PictureShape::Own && !look.reduces_noise;
        if is_plain { tr!("Original") } else { tr!("Adjusted") }
    }

    /// Which player has the film and why, from what it says about itself. `None` while it says nothing.
    pub fn now(player: Option<&str>, range: Option<&str>, sound: Option<&str>, pick: PlayerPick, is_lent: bool) -> Option<String> {
        let player = player?;
        if player == "mpv" {
            return Some(match pick {
                PlayerPick::Automatic if is_lent => tr!("Playing in mpv, for a shader or a sound option that Apple’s player can’t do."),
                PlayerPick::Automatic | PlayerPick::Apple => tr!("Playing in mpv, because Apple’s player can’t play this one."),
                PlayerPick::Mpv => tr!("Playing in mpv, because you chose it."),
            });
        }
        if pick == PlayerPick::Apple { return Some(tr!("Playing in Apple’s player, because you chose it.")) }
        let mut reasons: Vec<&str> = Vec::new();
        if let Some(range) = range {
            if range.starts_with("Dolby Vision") { reasons.push("Dolby Vision") } else if range.starts_with('H') { reasons.push("HDR") }
        }
        if let Some(sound) = sound && ["Dolby Atmos", "DTS:X"].contains(&sound) { reasons.push(sound) }
        Some(if reasons.is_empty() { tr!("Playing in Apple’s player.") } else { tr!("Playing in Apple’s player, for %@.", dates::list(&reasons)) })
    }

    pub fn failure(has_shown: bool, has_more: bool) -> String {
        match (has_more, has_shown) {
            (true, true) => tr!("This source stopped working"),
            (true, false) => tr!("This source doesn’t work"),
            (false, true) => tr!("Playback stopped"),
            (false, false) => tr!("It didn’t open"),
        }
    }

    /// The first seconds of a film aren't kept, so there is no place to speak of yet.
    pub fn failure_at(reason: &str, time: f64, has_more: bool) -> String {
        let place = (time >= 10.0).then(|| tr!("Your place at %@ is saved.", Clock::text(time)));
        let other = has_more.then(|| if place.is_none() { tr!("Another source may work.") } else { tr!("Another source can continue from there.") });
        [Some(reason.to_owned()), place, other].into_iter().flatten().collect::<Vec<_>>().join(" ")
    }

    pub fn opening(source: Option<&str>) -> String { source.map_or_else(|| tr!("Opening"; "loading"), |source| tr!("Opening %@", source)) }
}

/// Its number, such as "S1 E2" or "E2", and its name.
fn numbered(detail: &str) -> Option<(&str, &str)> {
    static NUMBER: LazyLock<Pattern> = LazyLock::new(|| Pattern::exact(r"^(?:S\d+ )?E\d+"));
    if !NUMBER.is_in(detail) { return None }
    Some(detail.split_once(", ").unwrap_or((detail, "")))
}

fn without_first(text: &str) -> &str { text.char_indices().nth(1).map_or("", |(at, _)| &text[at..]) }
