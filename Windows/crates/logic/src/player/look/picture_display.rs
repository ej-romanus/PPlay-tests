//! What this computer can do for a picture right now.

use super::needs::Surroundings;
use super::{HDRLift, PictureLook, PicturePreset, PictureSettings, PictureShape, SoundLook, picture_plan::Display};
use pplay_draw::geom::{Size, size};

/// Ask on the window's thread. Where it comes from, see `Surroundings`.
pub struct PictureDisplay;

impl PictureDisplay {
    pub fn now() -> Display {
        let now = Surroundings::now();
        Display { speed: now.speed, is_charging: now.is_plugged, saves_power: now.saves_power, ..Display::default() }
    }

    pub fn has_television() -> bool { Surroundings::now().has_television }

    /// The whole screen in its own dots, the long side first, as a film is watched.
    pub fn size() -> Size {
        let all = Surroundings::now().screen;
        size(all.w.max(all.h), all.w.min(all.h))
    }

    /// How many pictures a second the screen can show.
    pub fn rate() -> f64 { Surroundings::now().rate }

    /// Whether the system itself shows ordinary films as on a studio's screen. Only an iPad does.
    pub fn is_reference() -> bool { false }

    /// Whether the screen can ever get brighter than the white of ordinary pictures.
    pub fn shows_hdr() -> bool { Surroundings::now().most_light > 1.1 }

    /// How bright this device can show HDR just now, for the log: what an HDR film looks like depends on it as much as on the film.
    /// - `room`: how many times as bright as that white it can get right now. It changes with the brightness that the viewer sets.
    pub fn light_words(room: f64) -> String { format!("HDR {:.1} of {:.1} times white", room, Surroundings::now().most_light) }
}

/// What a film has to be able to do for what the viewer chose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FilmWish {
    /// Shaders or colours that can be drawn over Apple's player.
    pub draws: bool,
    /// A shader that Apple's player doesn't know.
    pub needs_mpv: bool,
    /// The sound sooner or later than the picture.
    pub moves_sound: bool,
    pub saves_power: bool,
    /// PPlay's network for anime, which is only in Apple's player.
    pub upscales: bool,
    /// The whole screen in its own dots, the long side first, or zero where nobody said.
    pub screen: Size,
}

impl FilmWish {
    pub fn now(look: &PictureLook, sound: &SoundLook, is_anime: bool) -> FilmWish {
        let (preset, saves_power) = (look.preset.unwrap_or_else(PictureSettings::preset), Surroundings::now().saves_power);
        let lifts = look.lifted(saves_power) != HDRLift::Off && PictureDisplay::shows_hdr();
        let has_preset = if preset == PicturePreset::Own { look.own_shaders().is_some_and(|files| !files.is_empty()) } else { preset != PicturePreset::Plain };
        FilmWish {
            draws: has_preset || lifts || !look.colours.are_plain() || look.shape != PictureShape::Own || look.reduces_noise,
            needs_mpv: look.needs_mpv(is_anime, None), moves_sound: sound.delay != 0.0, saves_power, upscales: look.wants_upscaling(is_anime),
            screen: PictureDisplay::size(),
        }
    }
}

