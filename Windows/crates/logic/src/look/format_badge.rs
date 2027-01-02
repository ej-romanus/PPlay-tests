//! What a badge for a format of picture or sound says.

use crate::player::{Codec, Height, SoundFormat};
use pplay_base::{tr, tr_known, tr_str};
use pplay_draw::{Point, Rect, Size, point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BadgeShape {
    /// A picture among the icons, before the text.
    Mark(&'static str),
    Line,
    Plain,
}

impl BadgeShape {
    /// Of a mark, in parts of the text's, so that all of them look equally large beside each other.
    pub fn height(self) -> f64 {
        match self {
            BadgeShape::Mark("mark-dolby") => 0.72,
            BadgeShape::Mark("mark-dtsx") => 0.7,
            BadgeShape::Mark("mark-dvd") => 1.0,
            _ => 0.86,
        }
    }
}

/// A format of picture or sound as its makers show it: with its own mark, such as Dolby's, or its name in a fine line where it
/// has none. Where nothing is lost it says so, instead of how it is stored.
#[derive(Clone, Debug, PartialEq)]
pub struct FormatBadge {
    /// Its full name, "Dolby Vision" or "DTS-HD Master Audio, 5.1, lossless". For the screen reader, and for a pointer that stands on it.
    pub words: String,
    pub shape: BadgeShape,
    /// What stands beside the mark, "Vision".
    pub text: String,
}

impl FormatBadge {
    /// - `words`: as `SourceFacts::tags` and `FilmLabels` have them.
    pub fn new(words: &str) -> FormatBadge {
        let name = match words {
            "Remux" => tr!("Lossless, Blu-ray remux"),
            "Full disc" => tr!("Lossless, Blu-ray full disc"),
            "DVD remux" => tr!("Lossless, DVD remux"),
            "Blu-ray" | "DVD" => tr!("%@ encode", words),
            "WEB-DL" => tr!("WEB-DL, as the service streams it"),
            "WEBRip" => tr!("WEBRip, recorded from a stream"),
            "TV" => tr!("TV recording"),
            "Re-encode" => tr!("Re-encode, compressed twice"),
            "HDR" => tr!("HDR, high dynamic range"),
            "HEVC" => "HEVC, H.265".to_owned(),
            "H.264" => "H.264, AVC".to_owned(),
            _ => tr_known(words),
        };
        let (shape, text) = match words {
            "Dolby Vision" => (BadgeShape::Mark("mark-dolby"), "Vision".to_owned()),
            "Blu-ray" => (BadgeShape::Mark("mark-bluray"), tr!("Encode")),
            "Remux" | "Full disc" => (BadgeShape::Mark("mark-bluray"), tr!("Lossless")),
            "DVD" => (BadgeShape::Mark("mark-dvd"), tr!("Encode")),
            "DVD remux" => (BadgeShape::Mark("mark-dvd"), tr!("Lossless")),
            "HDR" | "HDR10" | "HDR10+" | "H.264" | "HEVC" | "VVC" | "AV1" | "VP9" | "VC-1" | "MPEG-2" | "XviD" | "DivX" => (BadgeShape::Line, words.to_owned()),
            _ => (BadgeShape::Plain, tr_known(words)),
        };
        FormatBadge { words: name, shape, text }
    }

    pub fn of_sound(sound: &SoundFormat) -> FormatBadge {
        let full = sound.words().replace("DTS-HD MA", "DTS-HD Master Audio").replace("DTS-HD HRA", "DTS-HD High Resolution Audio");
        let (is_lossless, channels) = (sound.is_lossless(), sound.shape());
        let (shape, name) = match (sound.height, sound.codec) {
            (Some(Height::DtsX), _) => (BadgeShape::Mark("mark-dtsx"), ""),
            (Some(Height::Atmos), _) => (BadgeShape::Mark("mark-dolby"), "Atmos"),
            (None, Some(Codec::TrueHD)) => (BadgeShape::Mark("mark-dolby"), ""),
            (None, Some(Codec::DolbyDigitalPlus)) => (BadgeShape::Mark("mark-dolby"), "Digital Plus"),
            (None, Some(Codec::DolbyDigital)) => (BadgeShape::Mark("mark-dolby"), "Digital"),
            (None, Some(Codec::DolbyAC4)) => (BadgeShape::Mark("mark-dolby"), "AC-4"),
            (None, Some(Codec::DtsHDMA | Codec::Dts)) => (BadgeShape::Mark("mark-dts"), ""),
            (None, Some(Codec::DtsHDHRA)) => (BadgeShape::Mark("mark-dts"), "HD HRA"),
            (None, Some(codec)) if codec.is_lossless() => (BadgeShape::Plain, if channels.is_empty() { tr_str!("sound") } else { "" }),
            (None, Some(codec)) => (BadgeShape::Line, codec.name()),
            (None, None) => (BadgeShape::Plain, ""),
        };
        let joined = |parts: [&str; 3], with: &str| parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(with);
        FormatBadge {
            words: joined([&full, if is_lossless { tr_str!("lossless") } else { "" }, ""], ", "), shape,
            text: joined([if is_lossless { tr_str!("Lossless") } else { "" }, name, &channels], " "),
        }
    }

    /// Where there is little room: "Atmos" or "5.1" beside the mark, without the codec's name.
    pub fn short(sound: &SoundFormat) -> FormatBadge {
        FormatBadge { text: if sound.height == Some(Height::Atmos) { "Atmos".to_owned() } else { sound.shape() }, ..FormatBadge::of_sound(sound) }
    }

    /// For over the film, where small words stand in no box.
    pub fn without_line(self) -> FormatBadge { FormatBadge { shape: if self.shape == BadgeShape::Line { BadgeShape::Plain } else { self.shape }, ..self } }
}

/// Where the name of a badge stands that a pointer is on.
pub struct BadgeNamePlace;

impl BadgeNamePlace {
    /// Above the middle of the badge, or below it where there is no room above, and never past the sides.
    pub fn corner(size: Size, badge: Rect, width: f64, stands_outside: bool) -> Point {
        let x = (badge.mid_x() - size.w / 2.0).max(8.0).min((width - size.w - 8.0).max(8.0));
        let above = badge.min_y() - size.h - 6.0;
        point(x, if stands_outside || above >= 0.0 { above } else { badge.max_y() + 6.0 })
    }
}
