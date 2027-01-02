//! Letters that have colours of their own: layers with gradients, as in Windows' emoji, or small pictures, as in Noto's.

use pplay_draw::text::FontFile;
use skrifa::bitmap::{BitmapData, Origin};
use skrifa::color::{Brush, ColorPainter, ColorStop, CompositeMode, Extend};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlineGlyphCollection, OutlinePen};
use skrifa::{GlyphId, MetadataProvider};
use smallvec::SmallVec;
use tiny_skia::{BlendMode, FillRule, FilterQuality, GradientStop, Paint, PathBuilder, Pixmap, PixmapPaint, Point, Shader, SpreadMode, Transform};

use crate::glyph::Mask;

/// - `size`: in pixels. `shift`: how far the foot is right of a whole pixel.
/// - Returns: `None` for a letter that has no colours.
pub fn raster(font: &FontFile, glyph: u32, size: f32, shift: f32) -> Option<Mask> { layers(font, glyph, size, shift).or_else(|| picture(font, glyph, size, shift)) }

// MARK: - Layers

fn layers(font: &FontFile, glyph: u32, size: f32, shift: f32) -> Option<Mask> {
    let parsed = skrifa::FontRef::from_index((*font.data).as_ref(), font.index).ok()?;
    let glyphs = parsed.color_glyphs();
    let drawn = glyphs.get(GlyphId::new(glyph))?;
    let coords: SmallVec<[NormalizedCoord; 8]> = font.coords.iter().map(|&at| NormalizedCoord::from_bits(at)).collect();
    let location = LocationRef::new(&coords);
    let units = parsed.metrics(Size::unscaled(), location).units_per_em.max(1) as f32;
    let scale = size / units;

    // The room it needs. Most fonts say it, and the others stay within a little more than their own square.
    let advance = parsed.glyph_metrics(Size::new(size), location).advance_width(GlyphId::new(glyph)).unwrap_or(size);
    let (left, bottom, right, top) = drawn.bounding_box(location, Size::new(size)).map_or((-size * 0.25, -size * 0.4, advance + size * 0.25, size * 1.2), |area| (area.x_min, area.y_min, area.x_max, area.y_max));
    let (left, top) = ((left + shift).floor() as i32 - 1, top.ceil() as i32 + 1);
    let (width, height) = ((right + shift).ceil() as i32 + 1 - left, top - bottom.floor() as i32 + 1);
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) { return None }

    let palette: Vec<tiny_skia::Color> = parsed.color_palettes().get(0).map_or_else(Vec::new, |palette| palette.colors().iter().map(|color| tiny_skia::Color::from_rgba8(color.red(), color.green(), color.blue(), color.alpha())).collect());
    let mut painter = Painter {
        outlines: parsed.outline_glyphs(), location, palette,
        transforms: vec![Transform::from_row(scale, 0.0, 0.0, -scale, shift - left as f32, top as f32)], clips: vec![], layers: vec![(Pixmap::new(width as u32, height as u32)?, CompositeMode::SrcOver)],
    };
    drawn.paint(location, &mut painter).ok()?;
    trimmed(painter.layers.swap_remove(0).0.data(), width as usize, height as usize, left, top)
}

/// Without the empty rows and columns around it.
fn trimmed(pixels: &[u8], width: usize, height: usize, left: i32, top: i32) -> Option<Mask> {
    let row = |y: usize| &pixels[y * width * 4..(y + 1) * width * 4];
    let is_empty = |y: &usize| row(*y).iter().all(|&byte| byte == 0);
    let first = (0..height).find(|y| !is_empty(y))?;
    let last = (0..height).rev().find(|y| !is_empty(y))?;
    let has = |x: &usize| (first..=last).any(|y| row(y)[x * 4 + 3] != 0);
    let (from, to) = ((0..width).find(has)?, (0..width).rev().find(has)? + 1);
    let mut data = Vec::with_capacity((to - from) * (last + 1 - first) * 4);
    for y in first..=last { data.extend_from_slice(&row(y)[from * 4..to * 4]); }
    Some(Mask { left: left + from as i32, top: top - first as i32, width: (to - from) as u32, height: (last + 1 - first) as u32, data, is_colored: true })
}

struct Painter<'a> {
    outlines: OutlineGlyphCollection<'a>,
    location: LocationRef<'a>,
    palette: Vec<tiny_skia::Color>,
    /// Each with all before it.
    transforms: Vec<Transform>,
    clips: Vec<Option<tiny_skia::Mask>>,
    /// The first is the picture itself.
    layers: Vec<(Pixmap, CompositeMode)>,
}

struct Pen(PathBuilder);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.0.move_to(x, y) }
    fn line_to(&mut self, x: f32, y: f32) { self.0.line_to(x, y) }
    fn quad_to(&mut self, bend_x: f32, bend_y: f32, x: f32, y: f32) { self.0.quad_to(bend_x, bend_y, x, y) }
    fn curve_to(&mut self, one_x: f32, one_y: f32, two_x: f32, two_y: f32, x: f32, y: f32) { self.0.cubic_to(one_x, one_y, two_x, two_y, x, y) }
    fn close(&mut self) { self.0.close() }
}

impl Painter<'_> {
    fn transform(&self) -> Transform { self.transforms.last().copied().unwrap_or_default() }

    fn path(&self, glyph: GlyphId) -> Option<tiny_skia::Path> {
        let mut pen = Pen(PathBuilder::new());
        self.outlines.get(glyph)?.draw(DrawSettings::unhinted(Size::unscaled(), self.location), &mut pen).ok()?;
        pen.0.finish()
    }

    /// Nothing is seen outside of a path any more, nor outside of what already cut. Without a path nothing is seen at all.
    fn clip(&mut self, path: Option<tiny_skia::Path>) {
        let (width, height) = (self.layers[0].0.width(), self.layers[0].0.height());
        let mut mask = self.clips.last().cloned().flatten();
        let transform = self.transform();
        match (&mut mask, path) {
            (Some(mask), Some(path)) => mask.intersect_path(&path, FillRule::Winding, true, transform),
            (_, path) => {
                mask = tiny_skia::Mask::new(width, height);
                if let (Some(mask), Some(path)) = (&mut mask, path) { mask.fill_path(&path, FillRule::Winding, true, transform); }
            }
        }
        self.clips.push(mask);
    }

    fn color(&self, number: u16, alpha: f32) -> tiny_skia::Color {
        // The last number stands for the colour of the text around it, which the app shows mostly on dark.
        let mut color = self.palette.get(number as usize).copied().unwrap_or(tiny_skia::Color::WHITE);
        color.apply_opacity(alpha.clamp(0.0, 1.0));
        color
    }

    fn stops(&self, stops: &[ColorStop]) -> Vec<GradientStop> { stops.iter().map(|stop| GradientStop::new(stop.offset, self.color(stop.palette_index, stop.alpha))).collect() }

    fn shader(&self, brush: Brush, transform: Transform) -> Option<Shader<'static>> {
        let spread = |extend: Extend| match extend { Extend::Repeat => SpreadMode::Repeat, Extend::Reflect => SpreadMode::Reflect, _ => SpreadMode::Pad };
        match brush {
            Brush::Solid { palette_index, alpha } => Some(Shader::SolidColor(self.color(palette_index, alpha))),
            Brush::LinearGradient { p0, p1, color_stops, extend } => tiny_skia::LinearGradient::new(Point::from_xy(p0.x, p0.y), Point::from_xy(p1.x, p1.y), self.stops(color_stops), spread(extend), transform),
            Brush::RadialGradient { c0, r0, c1, r1, color_stops, extend } =>
                tiny_skia::RadialGradient::new(Point::from_xy(c0.x, c0.y), r0, Point::from_xy(c1.x, c1.y), r1, self.stops(color_stops), spread(extend), transform),
            // Its angles go clockwise, which they only do where y goes down.
            Brush::SweepGradient { c0, start_angle, end_angle, color_stops, extend } =>
                tiny_skia::SweepGradient::new(Point::from_xy(c0.x, -c0.y), start_angle, end_angle, self.stops(color_stops), spread(extend), transform.pre_scale(1.0, -1.0)),
        }
    }

    /// - `path`: what is filled, or everything that isn't cut.
    fn paint(&mut self, path: Option<(tiny_skia::Path, Transform)>, brush: Brush) {
        let Some(shader) = self.shader(brush, self.transform()) else { return };
        let paint = Paint { shader, anti_alias: true, ..Paint::default() };
        let mask = self.clips.last().and_then(|clip| clip.as_ref());
        let Some((layer, _)) = self.layers.last_mut() else { return };
        match path {
            Some((path, transform)) => {
                // A shader moves along with what it fills, and here it must not.
                let Some(path) = path.transform(transform) else { return };
                layer.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), mask);
            }
            None => if let Some(all) = tiny_skia::Rect::from_xywh(0.0, 0.0, layer.width() as f32, layer.height() as f32) { layer.fill_rect(all, &paint, Transform::identity(), mask); },
        }
    }
}

impl ColorPainter for Painter<'_> {
    fn push_transform(&mut self, more: skrifa::color::Transform) { self.transforms.push(self.transform().pre_concat(Transform::from_row(more.xx, more.yx, more.xy, more.yy, more.dx, more.dy))); }
    fn pop_transform(&mut self) { if self.transforms.len() > 1 { self.transforms.pop(); } }
    fn push_clip_glyph(&mut self, glyph: GlyphId) { let path = self.path(glyph); self.clip(path); }
    fn push_clip_box(&mut self, area: skrifa::raw::types::BoundingBox<f32>) {
        let path = tiny_skia::Rect::from_ltrb(area.x_min, area.y_min, area.x_max, area.y_max).map(PathBuilder::from_rect);
        self.clip(path);
    }
    fn pop_clip(&mut self) { self.clips.pop(); }
    fn fill(&mut self, brush: Brush) { self.paint(None, brush); }
    fn fill_glyph(&mut self, glyph: GlyphId, brush_transform: Option<skrifa::color::Transform>, brush: Brush) {
        let Some(path) = self.path(glyph) else { return };
        let own = self.transform();
        if let Some(more) = brush_transform { self.push_transform(more); }
        self.paint(Some((path, own)), brush);
        if brush_transform.is_some() { self.pop_transform(); }
    }
    fn push_layer(&mut self, mode: CompositeMode) {
        let (width, height) = (self.layers[0].0.width(), self.layers[0].0.height());
        if let Some(layer) = Pixmap::new(width, height) { self.layers.push((layer, mode)); }
    }
    fn pop_layer(&mut self) {
        if self.layers.len() < 2 { return }
        let Some((top, mode)) = self.layers.pop() else { return };
        let mask = self.clips.last().and_then(|clip| clip.as_ref());
        if let Some((below, _)) = self.layers.last_mut() {
            below.draw_pixmap(0, 0, top.as_ref(), &PixmapPaint { opacity: 1.0, blend_mode: blend(mode), quality: FilterQuality::Nearest }, Transform::identity(), mask);
        }
    }
}

fn blend(mode: CompositeMode) -> BlendMode {
    match mode {
        CompositeMode::Clear => BlendMode::Clear,
        CompositeMode::Src => BlendMode::Source,
        CompositeMode::Dest => BlendMode::Destination,
        CompositeMode::DestOver => BlendMode::DestinationOver,
        CompositeMode::SrcIn => BlendMode::SourceIn,
        CompositeMode::DestIn => BlendMode::DestinationIn,
        CompositeMode::SrcOut => BlendMode::SourceOut,
        CompositeMode::DestOut => BlendMode::DestinationOut,
        CompositeMode::SrcAtop => BlendMode::SourceAtop,
        CompositeMode::DestAtop => BlendMode::DestinationAtop,
        CompositeMode::Xor => BlendMode::Xor,
        CompositeMode::Plus => BlendMode::Plus,
        CompositeMode::Screen => BlendMode::Screen,
        CompositeMode::Overlay => BlendMode::Overlay,
        CompositeMode::Darken => BlendMode::Darken,
        CompositeMode::Lighten => BlendMode::Lighten,
        CompositeMode::ColorDodge => BlendMode::ColorDodge,
        CompositeMode::ColorBurn => BlendMode::ColorBurn,
        CompositeMode::HardLight => BlendMode::HardLight,
        CompositeMode::SoftLight => BlendMode::SoftLight,
        CompositeMode::Difference => BlendMode::Difference,
        CompositeMode::Exclusion => BlendMode::Exclusion,
        CompositeMode::Multiply => BlendMode::Multiply,
        CompositeMode::HslHue => BlendMode::Hue,
        CompositeMode::HslSaturation => BlendMode::Saturation,
        CompositeMode::HslColor => BlendMode::Color,
        CompositeMode::HslLuminosity => BlendMode::Luminosity,
        CompositeMode::SrcOver | CompositeMode::Unknown => BlendMode::SourceOver,
    }
}

// MARK: - Pictures

fn picture(font: &FontFile, glyph: u32, size: f32, shift: f32) -> Option<Mask> {
    let parsed = skrifa::FontRef::from_index((*font.data).as_ref(), font.index).ok()?;
    // The smallest that is large enough, or else the largest.
    let found = parsed.bitmap_strikes().glyph_for_size(Size::new(size), GlyphId::new(glyph))?;
    let pixels = match found.data {
        BitmapData::Png(data) => Pixmap::decode_png(data).ok()?,
        BitmapData::Bgra(data) => {
            let mut pixels = Pixmap::new(found.width, found.height)?;
            for (to, from) in pixels.data_mut().chunks_exact_mut(4).zip(data.chunks_exact(4)) { to.copy_from_slice(&[from[2], from[1], from[0], from[3]]); }
            pixels
        }
        BitmapData::Mask(_) => return None,
    };
    let (wide, high) = (pixels.width() as usize, pixels.height() as usize);
    if !(found.ppem_y > 0.0) { return None }
    let scale = size / found.ppem_y;
    let unit = size / parsed.metrics(Size::unscaled(), LocationRef::default()).units_per_em.max(1) as f32;
    let left = found.bearing_x * unit + found.inner_bearing_x * scale + shift;
    let above = found.inner_bearing_y * scale + found.bearing_y * unit;
    let top = match found.placement_origin { Origin::TopLeft => above, Origin::BottomLeft => above + high as f32 * scale };
    let (first, above) = (left.floor() as i32, top.ceil() as i32);
    let width = (left + wide as f32 * scale).ceil() as i32 - first;
    let height = above - (top - high as f32 * scale).floor() as i32;
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) { return None }
    let across = weights(wide, width as usize, scale, left - first as f32);
    let down = weights(high, height as usize, scale, above as f32 - top);
    let data = resized(pixels.data(), wide, &across, &down);
    Some(Mask { left: first, top: above, width: width as u32, height: height as u32, data, is_colored: true })
}

/// For each new pixel the old ones that it is made of, and how much of each: the first, and its weight with those after it.
fn weights(old: usize, new: usize, scale: f32, from: f32) -> Vec<(usize, SmallVec<[f32; 12]>)> {
    // A new pixel covers at least as much as two old ones, so that nothing is lost when it gets smaller, and nothing is jagged when it gets larger.
    let reach = (1.0 / scale).max(1.0);
    (0..new).map(|place| {
        let middle = (place as f32 + 0.5 - from) / scale;
        let (first, last) = ((middle - reach - 0.5).ceil().max(0.0) as usize, (middle + reach - 0.5).floor().min(old as f32 - 1.0));
        let parts: SmallVec<[f32; 12]> = if last < first as f32 { SmallVec::new() } else { (first..=last as usize).map(|pixel| (1.0 - (pixel as f32 + 0.5 - middle).abs() / reach).max(0.0) / reach).collect() };
        // Together they are one, apart from the edges, which fade out.
        let all: f32 = parts.iter().sum();
        let most = if middle > reach && middle < old as f32 - reach { all } else { all.max(1.0) };
        (first, if most > 0.0 { parts.iter().map(|part| part / most).collect() } else { parts })
    }).collect()
}

fn resized(pixels: &[u8], wide: usize, across: &[(usize, SmallVec<[f32; 12]>)], down: &[(usize, SmallVec<[f32; 12]>)]) -> Vec<u8> {
    let high = pixels.len() / (wide * 4);
    let mut narrow = Vec::with_capacity(across.len() * high);
    for row in pixels.chunks_exact(wide * 4) {
        for (first, parts) in across {
            let mut sum = [0.0_f32; 4];
            for (pixel, part) in row[first * 4..].chunks_exact(4).zip(parts) { for (sum, &value) in sum.iter_mut().zip(pixel) { *sum += value as f32 * part; } }
            narrow.push(sum);
        }
    }
    let mut data = Vec::with_capacity(across.len() * down.len() * 4);
    for (first, parts) in down {
        for x in 0..across.len() {
            let mut sum = [0.0_f32; 4];
            for (number, part) in parts.iter().enumerate() { for (sum, value) in sum.iter_mut().zip(narrow[(first + number) * across.len() + x]) { *sum += value * part; } }
            data.extend(sum.map(|value| (value + 0.5) as u8));
        }
    }
    data
}
