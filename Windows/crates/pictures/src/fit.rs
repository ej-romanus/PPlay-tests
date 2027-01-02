//! Makes a part of a picture as large as it is shown.

use std::cell::RefCell;

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};

use crate::colours::Kind;
use crate::source::Pixels;

/// In the pixels of a picture. It needn't begin or end on a whole one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part { pub left: f64, pub top: f64, pub width: f64, pub height: f64 }

impl Part {
    pub fn all(pixels: &Pixels) -> Part { Part { left: 0.0, top: 0.0, width: pixels.width as f64, height: pixels.height as f64 } }
    /// Never outside, which a last digit could be.
    fn within(self, pixels: &Pixels) -> Part {
        let (wide, high) = (pixels.width as f64, pixels.height as f64);
        let (width, height) = (self.width.clamp(1e-3, wide), self.height.clamp(1e-3, high));
        Part { left: self.left.clamp(0.0, wide - width), top: self.top.clamp(0.0, high - height), width, height }
    }
}

struct Tools { resizer: Resizer, lines: Vec<u8> }

thread_local! { static TOOLS: RefCell<Tools> = RefCell::new(Tools { resizer: Resizer::new(), lines: Vec::new() }); }

/// Red, green, blue and opacity, multiplied with the opacity, in sRGB. It counts with the numbers as they are, as the Swift app's pictures are made.
/// - `is_quick`: the plain average, for what nobody sees. It spreads no edge into the pixel beside it.
pub fn fit(pixels: &Pixels, part: Part, width: u32, height: u32, is_quick: bool) -> Option<Vec<u8>> {
    let part = part.within(pixels);
    let kind = if pixels.kind == Kind::Rgb { PixelType::U8x3 } else { PixelType::U8x4 };
    let count = width as usize * height as usize;
    let grows = part.width < width as f64 && part.height < height as f64;
    // The sharper one leaves rings around what it makes larger.
    let filter = if is_quick { FilterType::Box } else if grows { FilterType::CatmullRom } else { FilterType::Lanczos3 };
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(filter)).crop(part.left, part.top, part.width, part.height).use_alpha(false);
    let from = ImageRef::new(pixels.width, pixels.height, &pixels.bytes, kind).ok()?;
    let mut made = TOOLS.with_borrow_mut(|tools| {
        if kind == PixelType::U8x4 {
            let mut made = vec![0; count * 4];
            tools.resizer.resize(&from, &mut Image::from_slice_u8(width, height, &mut made, kind).ok()?, &options).ok()?;
            return Some(made);
        }
        tools.lines.resize(count * 3, 0);
        tools.resizer.resize(&from, &mut Image::from_slice_u8(width, height, &mut tools.lines, kind).ok()?, &options).ok()?;
        let mut made = vec![255; count * 4];
        for (to, from) in made.as_chunks_mut::<4>().0.iter_mut().zip(tools.lines.as_chunks::<3>().0) { *to = [from[0], from[1], from[2], 255] }
        Some(made)
    })?;
    // Overshooting at an edge can make a colour stronger than its opacity allows.
    if kind == PixelType::U8x4 { for pixel in made.as_chunks_mut::<4>().0 { let most = pixel[3]; for part in &mut pixel[..3] { *part = (*part).min(most) } } }
    if let Some(change) = &pixels.change { change.apply(&mut made) }
    Some(made)
}
