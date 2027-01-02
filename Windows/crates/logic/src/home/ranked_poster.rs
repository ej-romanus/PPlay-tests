//! A poster with its place in the list, in large outlines half behind it.

use pplay_base::tr;
use pplay_draw::{Rect, Size};

pub struct RankedPoster;

impl RankedPoster {
    /// The widest that a number gets, and how much of that is beside the poster, both in widths of the poster. One digit can go far behind it,
    /// but of 10 the second one would be gone.
    pub fn numeral(number: i64) -> (f64, f64) { if number < 10 { (1.25, 0.64) } else { (1.1, 0.95) } }

    /// Of the number and the poster together.
    pub fn width(number: i64, poster: Size) -> f64 { (poster.w * (1.0 + RankedPoster::numeral(number).1)).round() }

    pub fn spoken(number: i64, name: &str) -> String { tr!("Number %@, %@", number, name) }
}

/// A number in the theme's big lettering, as high as its frame, from the frame's left edge on.
pub struct Numeral;

impl Numeral {
    /// How far its digits stand from each other at the size of 200. Closer together than words are written.
    pub const BETWEEN: f64 = 6.0;

    /// How much wider and higher the digits are made than the font has them.
    /// - `digits`: the smallest box around them.
    pub fn scale(digits: Rect, area: Size) -> Option<(f64, f64)> {
        if digits.w <= 0.0 || digits.h <= 0.0 { return None }
        // A little narrower than the font has it, and both digits of 10 have to fit.
        let high = area.h / digits.h;
        Some(((high * 0.84).min((area.w - 2.0) / digits.w), high))
    }
}
