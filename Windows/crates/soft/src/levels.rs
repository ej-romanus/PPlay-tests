//! Smaller copies of a picture, for posters that are shown much smaller than they are.

use std::sync::OnceLock;

use pplay_draw::Picture;

/// Each half as large as the one before. Made when first needed.
#[derive(Default)]
pub(crate) struct Levels { all: [OnceLock<Level>; 12] }

pub(crate) struct Level { pub width: usize, pub height: usize, pub pixels: Vec<u8> }

#[derive(Clone, Copy)]
pub(crate) struct Pixels<'a> { pub width: usize, pub height: usize, pub pixels: &'a [u8] }

impl Levels {
    /// - `number`: 0 for the picture itself.
    pub fn get<'a>(&'a self, picture: &'a Picture, number: usize) -> Pixels<'a> {
        if number == 0 { return Pixels { width: picture.width as usize, height: picture.height as usize, pixels: &picture.pixels } }
        let number = number.min(self.all.len());
        let level = self.all[number - 1].get_or_init(|| half(self.get(picture, number - 1)));
        Pixels { width: level.width, height: level.height, pixels: &level.pixels }
    }
}

/// The level for something that is made smaller by this much: pixels of the picture for each pixel of the screen.
pub(crate) fn number(smaller: f64) -> usize { if smaller <= 2.0 || !smaller.is_finite() { 0 } else { smaller.log2().floor() as usize } }

/// Every new pixel is the mean of exactly the part of the old picture that it covers, also where a side is odd.
fn half(from: Pixels) -> Level {
    let (width, height) = ((from.width / 2).max(1), (from.height / 2).max(1));
    let (columns, rows) = (shares(from.width, width), shares(from.height, height));
    let mut pixels = Vec::with_capacity(width * height * 4);
    for (top, down) in rows {
        for (left, across) in &columns {
            let mut sum = [0.5f32; 4];
            for (row, down) in down.iter().enumerate().filter(|(_, share)| **share > 0.0) {
                for (column, across) in across.iter().enumerate().filter(|(_, share)| **share > 0.0) {
                    let pixel = &from.pixels[((top + row) * from.width + left + column) * 4..][..4];
                    for channel in 0..4 { sum[channel] += pixel[channel] as f32 * down * across }
                }
            }
            pixels.extend(sum.map(|value| value as u8));
        }
    }
    Level { width, height, pixels }
}

/// For each new pixel the first old one, and how much it and the next two count.
fn shares(from: usize, to: usize) -> Vec<(usize, [f32; 3])> {
    let by = from as f64 / to as f64;
    (0..to).map(|number| {
        let (start, end) = (number as f64 * by, (number + 1) as f64 * by);
        let first = (start + 1e-9) as usize;
        let share = |at: usize| if at >= from { 0.0 } else { ((end.min((at + 1) as f64) - start.max(at as f64)).max(0.0) / by) as f32 };
        (first, [share(first), share(first + 1), share(first + 2)].map(|share| if share < 1e-6 { 0.0 } else { share }))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_keep_the_mean() {
        let pixels: Vec<u8> = (0..7 * 5).flat_map(|at| [(at * 7) as u8, 100, 255 - (at * 7) as u8, 255]).collect();
        let mean = pixels.chunks(4).map(|pixel| pixel[0] as f64).sum::<f64>() / 35.0;
        let picture = Picture::new(7, 5, pixels);
        let levels = Levels::default();
        let level = levels.get(&picture, 1);
        assert_eq!((level.width, level.height), (3, 2));
        let new = level.pixels.chunks(4).map(|pixel| pixel[0] as f64).sum::<f64>() / 6.0;
        assert!((mean - new).abs() < 0.6, "{mean} {new}");
        assert!(level.pixels.chunks(4).all(|pixel| pixel[1] == 100 && pixel[3] == 255));
        let last = levels.get(&picture, 2);
        assert_eq!((last.width, last.height), (1, 1));
    }

    #[test]
    fn which_level() { assert_eq!([1.0, 2.0, 2.1, 3.9, 4.0, 8.5].map(number), [0, 0, 1, 1, 2, 3]) }
}
