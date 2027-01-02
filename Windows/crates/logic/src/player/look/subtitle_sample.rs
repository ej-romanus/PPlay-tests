//! A line in the viewer's own style, for choosing it. The film's real ones come from the renderer, so this only comes close.

use super::{SubtitleLook, SubtitleStyle};
use crate::look::Tone;
use pplay_base::tr;
use std::f64::consts::PI;

pub struct SubtitleSample;

/// What is drawn around the letters, in points.
#[derive(Clone, Debug, PartialEq)]
pub enum SampleEdge {
    /// How far off each is, how soft and how strong.
    Shadows(Vec<SampleShadow>),
    /// A hard edge all around: the letters again in this colour, so far off in so many directions. Shadows would each throw one of the others too.
    Ring(SampleRing),
    /// Behind all of it, with room to the sides and above and below.
    Box { tone: Tone, across: f64, down: f64 },
    /// Single words share one box, which is drawn behind all of them.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleShadow { pub tone: Tone, pub blur: f64, pub x: f64, pub y: f64 }

#[derive(Clone, Debug, PartialEq)]
pub struct SampleRing { pub tone: Tone, pub width: f64, pub copies: usize, pub blur: f64, pub shadow: Option<SampleShadow> }

impl SampleRing {
    /// Where each copy lies.
    pub fn places(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        let count = if self.width > 0.0 { self.copies } else { 0 };
        (0..count).map(|step| (step as f64 * 2.0 * PI / self.copies as f64).sin_cos()).map(|(sin, cos)| (cos * self.width, sin * self.width))
    }
}

impl SubtitleSample {
    pub fn usual() -> String { tr!("That’s not an echo.\nIt’s asking who we are.") }

    /// The renderer's letters are 52 for a picture of 720, counted with the room above and below them.
    /// - `picture`: how high the picture is that it stands on, or would.
    pub fn letters(picture: f64, scale: f64) -> f64 { picture * 52.0 / 720.0 * 0.84 * scale }

    /// Between two letters, more than the font has.
    pub fn spacing(look: &SubtitleLook, picture: f64, scale: f64) -> f64 { look.letters().spacing * picture / 720.0 * scale }

    /// The colour of the letters.
    pub fn tone(look: &SubtitleLook) -> Tone {
        let letters = look.letters();
        let tone = colour(&letters.colour);
        if look.own.is_none() { tone } else { tone.opacity(letters.opacity) }
    }

    /// - `size`: from `letters`.
    /// - `has_box`: not for single words, which share one.
    pub fn edge(look: &SubtitleLook, size: f64, has_box: bool) -> SampleEdge {
        let black = |opacity: f64| Tone::BLACK.opacity(opacity);
        let boxed = |tone: Tone| if has_box { SampleEdge::Box { tone, across: size * 0.3, down: size * 0.1 } } else { SampleEdge::Nothing };
        if look.own.is_none() {
            return match look.style {
                SubtitleStyle::Clean | SubtitleStyle::Yellow => SampleEdge::Shadows(vec![
                    SampleShadow { tone: black(0.9), blur: size * 0.05, x: 0.0, y: 0.0 }, SampleShadow { tone: black(0.8), blur: 1.0, x: 0.0, y: size * 0.03 },
                ]),
                SubtitleStyle::Soft => SampleEdge::Shadows(vec![SampleShadow { tone: black(0.7), blur: size * 0.09, x: 0.0, y: 0.0 }]),
                SubtitleStyle::Bold => SampleEdge::Ring(SampleRing { tone: Tone::BLACK, width: (size * 0.055).max(1.0), copies: 12, blur: 0.0, shadow: None }),
                SubtitleStyle::Boxed => boxed(black(0.76)),
            };
        }
        // With an edge of any colour and width.
        let letters = look.letters();
        let edge = colour(&letters.edge_colour);
        if let Some(strength) = letters.box_opacity { return boxed(edge.opacity(strength)) }
        let width = letters.edge * size * 0.016;
        SampleEdge::Ring(SampleRing {
            tone: edge.opacity(letters.edge_opacity),
            width,
            // A wide edge needs more of them to be round.
            copies: if width > 5.0 { 32 } else { 16 },
            blur: letters.blur * size * 0.012,
            shadow: (letters.shadow > 0.0).then(|| SampleShadow {
                tone: colour(&letters.shadow_colour).opacity(letters.shadow_opacity), blur: size * 0.02, x: letters.shadow * size * 0.02, y: letters.shadow * size * 0.02,
            }),
        })
    }

    /// Behind the samples in the lists.
    pub const BEHIND: &'static str = "4A5560";
}

/// From six digits. White for anything else.
pub fn colour(hex: &str) -> Tone {
    let value = u32::from_str_radix(hex, 16).unwrap_or(0xFF_FFFF);
    Tone::new((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// The same six digits again, without what an ordinary screen can't show.
pub fn digits(red: f64, green: f64, blue: f64) -> String {
    [red, green, blue].map(|part| format!("{:02X}", (part.clamp(0.0, 1.0) * 255.0).round() as u8)).concat()
}
