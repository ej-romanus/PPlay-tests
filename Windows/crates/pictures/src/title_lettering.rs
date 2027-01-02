//! A film's or series' own lettering. Add-ons send it as a picture in which only the letters are there, often with much empty
//! room around them.

use pplay_draw::{Rect, rect};

use crate::colours::Kind;
use crate::fit::{Part, fit};
use crate::source::{Pixels, Source};

pub struct TitleLettering;

/// What the pixels tell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Where the letters are, from 0 to 1, counted from the upper left.
    pub area: Rect,
    /// They would be lost on the dark side of the artwork.
    pub is_dark: bool,
}

/// It is looked at in this size.
const GLANCE: f64 = 320.0;
/// A small one gets no larger than this, because it would look worn beside the sharp text.
const GROWTH: f64 = 1.6;
/// No larger than this, on its longer side.
const WHOLE: f64 = 1600.0;

impl TitleLettering {
    /// The letters alone, as large as they go in a box of so many pixels. `None` for a picture that isn't lettering, such as
    /// one with a background of its own.
    pub(crate) fn make(source: &Source, width: f64, height: f64) -> Option<(u32, u32, Vec<u8>)> {
        let (wide, high) = source.size();
        let scale = WHOLE / wide.max(high);
        // A drawing is as sharp in any size.
        let scale = if source.is_drawing() { scale } else { scale.min(1.0) };
        let whole = source.decode(scale)?;
        // A picture without opacity is a whole box.
        if whole.kind == Kind::Rgb { return None }
        let look = TitleLettering::look(&whole)?;
        let (wide, high) = ((wide * scale).round().max(1.0), (high * scale).round().max(1.0));
        let (left, top) = ((look.area.x * wide).floor(), (look.area.y * high).floor());
        let (part_wide, part_high) = ((look.area.max_x() * wide).ceil().min(wide) - left, (look.area.max_y() * high).ceil().min(high) - top);
        if part_wide < 40.0 || part_high < 8.0 { return None }
        let fits = (width / part_wide).min(height / part_high).min(GROWTH);
        let (width, height) = ((part_wide * fits).round().max(1.0) as u32, (part_high * fits).round().max(1.0) as u32);
        let (across, down) = (whole.width as f64 / wide, whole.height as f64 / high);
        let part = Part { left: left * across, top: top * down, width: part_wide * across, height: part_high * down };
        let mut letters = fit(&whole, part, width, height, false)?;
        if look.is_dark { for pixel in letters.as_chunks_mut::<4>().0 { *pixel = [pixel[3]; 4] } }
        Some((width, height, letters))
    }

    fn look(picture: &Pixels) -> Option<Look> {
        let small = (GLANCE / picture.width.max(picture.height) as f64).min(1.0);
        if small == 1.0 { return TitleLettering::look_at(&picture.bytes, picture.width as usize) }
        let (width, height) = (((picture.width as f64 * small) as u32).max(1), ((picture.height as f64 * small) as u32).max(1));
        TitleLettering::look_at(&fit(picture, Part::all(picture), width, height, true)?, width as usize)
    }

    /// - `pixels`: red, green and blue times how much is there, and how much is there, from the upper left.
    pub fn look_at(pixels: &[u8], width: usize) -> Option<Look> {
        let pixels = pixels.as_chunks::<4>().0;
        let height = pixels.len() / width.max(1);
        let (mut left, mut right, mut top, mut bottom, mut there, mut bright) = (width, 0, height, 0, 0u32, 0u32);
        for (y, line) in pixels.chunks_exact(width.max(1)).enumerate() {
            for (x, pixel) in line.iter().enumerate() {
                let cover = pixel[3];
                if cover <= 24 { continue }
                (left, right, top, bottom) = (left.min(x), right.max(x), top.min(y), bottom.max(y));
                if cover <= 127 { continue }
                there += 1;
                let light = |part: usize| { let value = pixel[part] as f64 / cover as f64; value * value };
                if 0.2126 * light(0) + 0.7152 * light(1) + 0.0722 * light(2) > 0.07 { bright += 1 }
            }
        }
        if there == 0 { return None }
        let filled = there as f64 / ((right - left + 1) * (bottom - top + 1)) as f64;
        // A whole box has a background of its own.
        if filled >= 0.96 { return None }
        // One pixel more on each side, because the edges are soft.
        (left, right, top, bottom) = (left.saturating_sub(1), (right + 1).min(width - 1), top.saturating_sub(1), (bottom + 1).min(height - 1));
        let (wide, high) = (width as f64, height as f64);
        Some(Look {
            area: rect(left as f64 / wide, top as f64 / high, (right - left + 1) as f64 / wide, (bottom - top + 1) as f64 / high),
            // Letters on a dark box would turn into a white box.
            is_dark: (bright as f64) < there as f64 * 0.15 && filled < 0.8,
        })
    }
}
