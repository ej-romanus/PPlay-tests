//! Single letters, for the renderers.

use std::cell::RefCell;

use pplay_draw::text::FontFile;
use pplay_draw::{Path, point};
use swash::scale::outline::Outline;
use swash::scale::{ScaleContext, Scaler};
use swash::zeno::{self, Command, Format, Origin, PathData, Scratch, Transform, Vector};
use swash::FontRef;

use crate::emoji;

/// One letter as pixels. Renderers keep them: soft draws it at once, d3d puts it into an atlas.
pub struct Mask {
    /// Where its upper left pixel is from the letter's foot. `top` counts up, as in FreeType.
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// Coloured: red, green, blue and opacity, multiplied with the opacity. Otherwise one byte of coverage for each pixel.
    pub data: Vec<u8>,
    pub is_colored: bool,
}

/// What drawing needs again each time.
struct Tools { scaling: ScaleContext, outline: Outline, scratch: Scratch }

thread_local! { static TOOLS: RefCell<Tools> = RefCell::new(Tools { scaling: ScaleContext::new(), outline: Outline::new(), scratch: Scratch::new() }); }

/// - `size`, `bolder`: in pixels.
/// - `shift`: how far the foot is right of a whole pixel, in quarters: 0, 1, 2 or 3.
/// - Returns: `None` for a letter without anything to see.
pub fn raster(font: &FontFile, glyph: u32, size: f32, shift: u8, bolder: f32, leans: f32) -> Option<Mask> {
    if !is_sensible(size) { return None }
    let shift = shift.min(3) as f32 / 4.0;
    if let Some(mask) = emoji::raster(font, glyph, size, shift) { return Some(mask) }
    with_outline(font, glyph, size, bolder, leans, |outline, scratch| {
        let mut data = Vec::new();
        let offset = Vector::new(shift, 0.0);
        let place = zeno::Mask::with_scratch(outline.path(), scratch).format(Format::Alpha).origin(Origin::BottomLeft).offset(offset).render_offset(offset)
            .inspect(|format, width, height| data.resize(format.buffer_size(width, height), 0)).render_into(&mut data, None);
        (place.width > 0 && place.height > 0).then_some(Mask { left: place.left, top: place.top, width: place.width, height: place.height, data, is_colored: false })
    })
}

/// The outline, in pixels, y down, for letters larger than an atlas should hold (over 160 pixels) and for outlined ones.
pub fn outline(font: &FontFile, glyph: u32, size: f32, bolder: f32, leans: f32) -> Option<Path> {
    if !is_sensible(size) { return None }
    with_outline(font, glyph, size, bolder, leans, |outline, _| {
        let at = |to: zeno::Point| point(to.x as f64, -to.y as f64);
        let mut path = Path { steps: Vec::with_capacity(outline.verbs().len()), even_odd: false };
        for command in outline.path().commands() {
            match command {
                Command::MoveTo(to) => { let to = at(to); path.move_to(to.x, to.y); }
                Command::LineTo(to) => { let to = at(to); path.line_to(to.x, to.y); }
                Command::QuadTo(bend, to) => { path.quad_to(at(bend), at(to)); }
                Command::CurveTo(one, two, to) => { path.cubic_to(at(one), at(two), at(to)); }
                Command::Close => { path.close(); }
            }
        }
        Some(path)
    })
}

fn is_sensible(size: f32) -> bool { size.is_finite() && size > 0.0 && size < 20_000.0 }

fn with_outline<T>(font: &FontFile, glyph: u32, size: f32, bolder: f32, leans: f32, work: impl FnOnce(&Outline, &mut Scratch) -> Option<T>) -> Option<T> {
    let glyph = u16::try_from(glyph).ok()?;
    TOOLS.with_borrow_mut(|Tools { scaling, outline, scratch }| {
        let parsed = FontRef::from_index((*font.data).as_ref(), font.index as usize)?;
        let mut scaler: Scaler = scaling.builder_with_id(parsed, [font.id, font.index as u64]).size(size).hint(false).normalized_coords(font.coords.iter()).build();
        outline.clear();
        if !scaler.scale_outline_into(glyph, outline) || outline.is_empty() { return None }
        // Half of it on each side.
        if bolder > 0.0 { outline.embolden(bolder / 2.0, bolder / 2.0); }
        if leans != 0.0 { outline.transform(&Transform::skew(zeno::Angle::from_degrees(leans), zeno::Angle::ZERO)); }
        work(outline, scratch)
    })
}
