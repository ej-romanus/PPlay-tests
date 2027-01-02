//! The font of subtitles, their colours and their edge. The same in the player and in Settings.

use super::{OwnLetters, SubtitleLook, SubtitleSettings};
use crate::player::{PlaybackSettings, SubtitleKind};
use pplay_base::{dates, tr};
use std::ops::RangeInclusive;

/// Colours beside each other, and any other at the end.
#[derive(Clone, Debug)]
pub struct LetterColour {
    pub name: String,
    /// The name of each, and its six digits.
    pub colours: Vec<(String, &'static str)>,
    /// Six digits.
    pub colour: String,
    pub set: fn(&mut OwnLetters, String),
}

/// One thing about the letters that is on or off.
pub struct LetterSwitch { pub name: String, pub is_on: bool, pub set: fn(&mut OwnLetters, bool) }

/// One that goes from less to more.
pub struct LetterStep {
    pub name: String,
    pub value: f64,
    pub range: RangeInclusive<f64>,
    pub words: String,
    is_part: bool,
    set: fn(&mut OwnLetters, f64),
}

impl LetterStep {
    /// Hundredths for parts of a whole, tenths for the rest. `None` where nothing changes.
    pub fn rounded(&self, wanted: f64) -> Option<f64> {
        let next = if self.is_part { (wanted * 100.0).round() / 100.0 } else { (wanted * 10.0).round() / 10.0 };
        (next != self.value).then_some(next)
    }

    /// Whether anything has changed.
    pub fn set(&self, look: &mut SubtitleLook, wanted: f64) -> bool {
        let Some(next) = self.rounded(wanted) else { return false };
        look.set(|own| (self.set)(own, next));
        true
    }
}

pub struct LetterLines;

impl LetterLines {
    pub fn colours(look: &SubtitleLook) -> Vec<LetterColour> {
        let letters = look.letters();
        let has_box = letters.box_opacity.is_some();
        let edges = || SubtitleLook::edge_colours().into();
        let mut all = vec![
            LetterColour { name: tr!("Colour"), colours: SubtitleLook::colours().into(), colour: letters.colour, set: |own, colour| own.colour = Some(colour) },
            LetterColour {
                name: if has_box { tr!("Colour of the box") } else { tr!("Colour of the outline") },
                colours: edges(),
                colour: letters.edge_colour,
                set: |own, colour| own.edge_colour = Some(colour),
            },
        ];
        if !has_box {
            all.push(LetterColour { name: tr!("Colour of the shadow"), colours: edges(), colour: letters.shadow_colour, set: |own, colour| own.shadow_colour = Some(colour) });
        }
        all
    }

    pub fn switches(look: &SubtitleLook) -> [LetterSwitch; 2] {
        let letters = look.letters();
        [
            LetterSwitch { name: tr!("Bold"; "letters"), is_on: letters.is_bold, set: |own, is_on| own.is_bold = Some(is_on) },
            LetterSwitch { name: tr!("Italic"; "letters"), is_on: letters.is_slanted, set: |own, is_on| own.is_slanted = Some(is_on) },
        ]
    }

    /// Everything about the letters that goes from less to more.
    pub fn steps(look: &SubtitleLook) -> Vec<LetterStep> {
        let letters = look.letters();
        let part = |name, value, range, set| LetterStep { name, value, range, words: dates::percent(value), is_part: true, set };
        let size = |name, value, range, set| LetterStep { name, value, range, words: dates::decimals(value, 1, 1), is_part: false, set };
        let mut all = vec![
            part(tr!("How solid the letters are"), letters.opacity, 0.1..=1.0, |own, value| own.opacity = Some(value)),
            size(tr!("Room between letters"), letters.spacing, SubtitleLook::SPACINGS, |own, value| own.spacing = Some(value)),
        ];
        if let Some(strength) = letters.box_opacity {
            all.push(part(tr!("How solid the box is"), strength, 0.0..=1.0, |own, value| own.box_opacity = Some(value)));
        } else {
            all.extend([
                size(tr!("Thickness of the outline"), letters.edge, SubtitleLook::EDGES, |own, value| own.edge = Some(value)),
                part(tr!("How solid the outline is"), letters.edge_opacity, 0.0..=1.0, |own, value| own.edge_opacity = Some(value)),
                size(tr!("Softness of the outline"), letters.blur, SubtitleLook::BLURS, |own, value| own.blur = Some(value)),
                size(tr!("Size of the shadow"), letters.shadow, SubtitleLook::SHADOWS, |own, value| own.shadow = Some(value)),
                part(tr!("How solid the shadow is"), letters.shadow_opacity, 0.0..=1.0, |own, value| own.shadow_opacity = Some(value)),
            ]);
        }
        all
    }

    /// The button that forgets what was changed, where there is anything.
    pub fn back(look: &SubtitleLook) -> Option<String> { look.own.as_ref().map(|_| tr!("Back to %@", look.style.name())) }

    /// "Hide sounds and names" is only for what Apple's player can leave out, and not for whoever wants to read sounds.
    pub fn can_hide_sounds(kind: SubtitleKind, uses_apple: bool, has_subtitles: bool) -> bool {
        kind == SubtitleKind::Plain && uses_apple && has_subtitles && !PlaybackSettings::wants_sounds()
    }

    pub const HIDES_SOUNDS: &'static str = SubtitleSettings::HIDES_SOUNDS;
}
