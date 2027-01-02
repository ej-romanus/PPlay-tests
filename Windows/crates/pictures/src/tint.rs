//! The colour that a title gives its page: the commonest strong hue of its poster, set to one brightness, so that text on it
//! is always as easy to read. Worked out once for each poster, and then kept.

use std::f64::consts::TAU;

use crate::fit::{Part, fit};
use crate::source::{Pixels, Source};
use pplay_logic::look::Tone;

pub struct Tint;

const HUES: usize = 24;
const OF_PAGES: f64 = 0.0095;
const STRONGEST: f64 = 0.55;

impl Tint {
    /// Posters are counted at this size.
    pub const WIDTH: u32 = 32;
    pub const HEIGHT: u32 = 48;

    /// - `pixels`: red, green, blue and one unused byte for each.
    ///
    /// Returns `None` for a poster without colour.
    pub fn of(pixels: &[u8]) -> Option<Tone> {
        let (mut weight, mut across, mut up, mut strong) = ([0.0; HUES], [0.0; HUES], [0.0; HUES], [0.0; HUES]);
        let pixels = pixels.as_chunks::<4>().0;
        for pixel in pixels {
            let (red, green, blue) = (pixel[0] as f64 / 255.0, pixel[1] as f64 / 255.0, pixel[2] as f64 / 255.0);
            let (high, low) = (red.max(green).max(blue), red.min(green).min(blue));
            let colour = high - low;
            if high < 0.08 || colour < 0.04 { continue }
            let hue = if high == red { (green - blue) / colour } else if high == green { 2.0 + (blue - red) / colour } else { 4.0 + (red - green) / colour };
            let mut hue = (hue / 6.0) % 1.0;
            if hue < 0.0 { hue += 1.0 }
            let (place, sum) = ((hue * HUES as f64) as usize % HUES, high + low);
            weight[place] += colour;
            across[place] += colour * (hue * TAU).cos();
            up[place] += colour * (hue * TAU).sin();
            strong[place] += colour * colour / if sum <= 1.0 { sum } else { 2.0 - sum };
        }
        let count: f64 = weight.iter().sum();
        if count <= 0.0 || count < pixels.len() as f64 * 0.02 { return None }
        // A hue between two places counts for both.
        let around = |values: &[f64; HUES], place: usize| values[(place + HUES - 1) % HUES] / 2.0 + values[place] + values[(place + 1) % HUES] / 2.0;
        let mut place = 0;
        for other in 1..HUES { if around(&weight, other) > around(&weight, place) { place = other } }
        let mut hue = around(&up, place).atan2(around(&across, place)) / TAU;
        if hue < 0.0 { hue += 1.0 }
        Some(Tint::tone(hue, STRONGEST.min(around(&strong, place) / around(&weight, place)), OF_PAGES))
    }

    /// - `hue`: from 0 to 1. So is the strength.
    /// - `brightness`: as `Tone::luminance` counts it.
    pub fn tone(hue: f64, strength: f64, brightness: f64) -> Tone {
        let (mut low, mut high, mut found) = (0.0, 0.5, Tone::BLACK);
        for _ in 0..16 {
            let middle = (low + high) / 2.0;
            found = lit(hue, strength, middle);
            if found.luminance() < brightness { low = middle } else { high = middle }
        }
        found
    }

    /// Of a picture as it came.
    pub(crate) fn of_data(data: &[u8]) -> Option<Tone> {
        let source = Source::open(data)?;
        let (wide, high) = source.size();
        Tint::of(&Tint::small(&source.decode((Tint::HEIGHT as f64 * 2.0 / wide.max(high)).min(1.0))?)?)
    }

    /// A whole picture in the size in which it is counted.
    pub(crate) fn small(pixels: &Pixels) -> Option<Vec<u8>> { fit(pixels, Part::all(pixels), Tint::WIDTH, Tint::HEIGHT, true) }
}

fn lit(hue: f64, strength: f64, lightness: f64) -> Tone {
    // Lightness is under a half.
    let (high, low) = (lightness * (1.0 + strength), lightness * (1.0 - strength));
    let part = |shift: f64| {
        let place = (hue + shift + 1.0) % 1.0 * 6.0;
        let value = if place < 1.0 { low + (high - low) * place } else if place < 3.0 { high } else if place < 4.0 { low + (high - low) * (4.0 - place) }
            else { low };
        (value * 255.0).round() as u8
    };
    Tone::new(part(1.0 / 3.0), part(0.0), part(-1.0 / 3.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poster(parts: &[(&str, usize)]) -> Vec<u8> {
        parts.iter().flat_map(|(hex, count)| { let tone = Tone::read(hex).unwrap(); [tone.red, tone.green, tone.blue, 255].repeat(*count) }).collect()
    }

    #[test]
    fn the_commonest_strong_hue_wins() {
        let tint = Tint::of(&poster(&[("#2F6FB0", 800), ("#D05020", 300), ("#808080", 436)])).unwrap();
        assert!(tint.blue > tint.green && tint.green > tint.red);
    }

    #[test]
    fn every_tint_is_as_dark() {
        for hue in ["#FF0000", "#FFFF00", "#00FF00", "#00FFFF", "#0000FF", "#FF00FF", "#C08040"] {
            let tint = Tint::of(&poster(&[(hue, 1536)])).unwrap();
            assert!((tint.luminance() - 0.0095).abs() < 0.0015, "{hue} gave {}", tint.hex());
        }
    }

    #[test]
    fn a_poster_without_colour_has_none() {
        assert_eq!(Tint::of(&poster(&[("#202020", 700), ("#F0F0F0", 836)])), None);
        assert_eq!(Tint::of(&poster(&[("#000000", 1520), ("#FF0000", 16)])), None);
        assert_eq!(Tint::of(&[]), None);
    }

    /// Reds lie on both sides of where the hues begin.
    #[test]
    fn reds_on_both_sides_count_together() {
        let tint = Tint::of(&poster(&[("#C01020", 500), ("#C02010", 500), ("#1030C0", 536)])).unwrap();
        assert!(tint.red > tint.green && tint.red > tint.blue);
    }
}
