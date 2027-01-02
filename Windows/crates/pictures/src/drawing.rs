//! What is drawn for a title that has no picture anywhere.

use pplay_draw::{Point, Size, point};
use pplay_logic::look::Tone;
use pplay_logic::shell::TitleRef;

use crate::icons::Icon;
use crate::tint::Tint;

/// What is drawn for a title that has no picture anywhere. Each title keeps colours of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub name: String,
    pub is_series: bool,
    /// Off where the name stands over the picture or beside it.
    pub writes_name: bool,
    /// Of the episode it stands in for, in place of the name.
    pub number: Option<String>,
}

impl Drawing {
    pub fn new(title: &TitleRef) -> Drawing { Drawing { name: title.name.clone(), is_series: title.is_series(), writes_name: true, number: None } }

    /// - `number`: takes the place of the name.
    pub fn with(self, writes_name: bool, number: Option<String>) -> Drawing { Drawing { writes_name: writes_name && number.is_none(), number, ..self } }

    /// From 0 to 1. The same at each launch.
    pub fn hue(&self) -> f64 {
        let sum = self.name.to_lowercase().bytes().fold(2_166_136_261u32, |sum, byte| (sum ^ byte as u32).wrapping_mul(16_777_619));
        (sum % 360) as f64 / 360.0
    }

    /// From the upper left to the lower right, dark enough for white words.
    pub fn tones(&self) -> [Tone; 2] { let hue = self.hue(); [Tint::tone(hue, 0.5, 0.1), Tint::tone((hue + 0.09) % 1.0, 0.55, 0.014)] }

    // MARK: The measures of `DrawnArt`

    /// Around the words. Below them are 8 points more, clear of the line that says how far someone is.
    pub fn margin(size: Size) -> f64 { (size.w.min(size.h) * 0.09).round() }

    /// The widest that the name may be.
    pub fn room(size: Size) -> f64 { size.w * if size.h > size.w { 1.0 } else { 0.8 } - 2.0 * Drawing::margin(size) }

    /// Of the name. Long names are smaller, so that all of them fits.
    pub fn lettering(&self, size: Size) -> f64 {
        let (usual, count) = ((size.w * 0.19).min(size.h * 0.24), self.name.chars().count());
        if count > 36 { usual * 0.7 } else if count > 20 { usual * 0.85 } else { usual }
    }

    /// A large film or television half out of sight, in white at 0.09 and turned by 12 degrees against the clock: how large it is, and where its middle is.
    pub fn sign(&self, size: Size) -> (Icon, f64, Point) {
        (if self.is_series { Icon::Tv } else { Icon::Film }, size.w.max(size.h) * 0.66, point(size.w * 0.8, size.h * 0.26))
    }

    /// Of an episode's number in the middle of a picture that isn't its own.
    pub fn number_lettering(size: Size) -> f64 { if size.w > 150.0 { 60.0 } else { 34.0 } }
}
