//! How a picture is to be shown.

use std::hash::{Hash, Hasher};

use pplay_draw::{Corners, Path, Point, Rect, Size, Xf, point, rect};
use pplay_logic::look::{Border, Theme};

use crate::fit::{Part, fit};
use crate::melt::Melt;
use crate::source::{Pixels, Source};
use crate::title_lettering::TitleLettering;

/// How a picture is to be shown. The store makes exactly this once, so that scrolling only moves finished pictures.
///
/// Round corners are the only thing that isn't in the picture: a renderer clips with them for nothing, and without them a picture needs no
/// opacity, which is less to keep and to draw. So whoever shows it gives [`Cut::corners`] along. Everything else is in it.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    /// In points.
    pub size: Size,
    /// Pixels in a point.
    pub scale: f64,
    pub corner: f64,
    /// Round bites out of the corners, in points.
    pub notch: f64,
    pub border: Option<Border>,
    /// The part that stays when the picture has another shape, from 0 to 1.
    pub anchor: Point,
    /// A title's own lettering. All of it is shown, as large as it goes in `size`, and nothing of the room around it.
    pub is_logo: bool,
    /// All of the picture is shown, as large as it goes in `size`.
    pub keeps_shape: bool,
    /// Goes over into the page, see `Melt`.
    pub melts: bool,
}

/// What a picture is before something is cut out of it. This is what is kept on disk.
pub(crate) struct Drawn { pub width: u32, pub height: u32, pub pixels: Vec<u8>, /** All of it is there. */ pub is_whole: bool }

impl Cut {
    pub fn new(size: Size, scale: f64) -> Cut {
        Cut { size, scale, corner: 0.0, notch: 0.0, border: None, anchor: point(0.5, 0.5), is_logo: false, keeps_shape: false, melts: false }
    }

    /// A poster's, in the shape that the theme gives it.
    pub fn poster(size: Size, scale: f64, theme: &Theme) -> Cut {
        Cut { corner: theme.poster_corner, notch: theme.notch, border: theme.poster_border.or_else(|| theme.picture_edge(scale)), ..Cut::new(size, scale) }
    }

    pub fn with_corner(self, corner: f64) -> Cut { Cut { corner, ..self } }
    pub fn with_anchor(self, anchor: Point) -> Cut { Cut { anchor, ..self } }
    /// A title's own lettering in a box of this size.
    pub fn logo(size: Size, scale: f64) -> Cut { Cut { is_logo: true, ..Cut::new(size, scale) } }
    /// All of a picture in a box of this size.
    pub fn whole(size: Size, scale: f64) -> Cut { Cut { keeps_shape: true, ..Cut::new(size, scale) } }

    /// Names it among the stored pictures.
    pub fn key(&self) -> String {
        use std::fmt::Write;
        let border = self.border.map_or(0.0, |border| border.width);
        let mut key = String::with_capacity(64);
        for (number, part) in [self.size.w, self.size.h, self.scale, self.corner, self.notch, border, self.anchor.x, self.anchor.y].into_iter().enumerate() {
            let _ = write!(key, "{}{part}", if number > 0 { "_" } else { "" });
        }
        if let Some(border) = self.border {
            key += &border.tone.hex();
            if border.tone.opacity < 1.0 { let _ = write!(key, "_{}", border.tone.opacity); }
        }
        if self.is_logo { key += "_logo" }
        if self.keeps_shape { key += "_whole" }
        if self.melts { key += "_melt" }
        key
    }

    /// What is left for whoever shows the picture to cut off, in points.
    pub fn corners(&self) -> Corners { if self.is_logo || self.notch > 0.0 { Corners::NONE } else { Corners::circular(self.corner) } }

    /// Such a picture stands on black where it has nothing of its own.
    fn is_whole(&self) -> bool { self.corner == 0.0 && self.notch == 0.0 && !self.melts && !self.is_logo }

    /// Something of it is cut away after it was drawn.
    pub(crate) fn cuts(&self) -> bool { !self.is_logo && (self.notch > 0.0 || self.melts) }

    /// Draws the picture. Takes a few milliseconds, so never on the window's thread. Red, green, blue and opacity, multiplied with the opacity.
    pub fn make(&self, data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        let mut drawn = self.draw(data, |_| {})?;
        self.cut_out(&mut drawn);
        Some((drawn.width, drawn.height, drawn.pixels))
    }

    /// Everything but what is cut out.
    /// - `looks`: gets to see all of the picture, before a part of it is left out.
    pub(crate) fn draw(&self, data: &[u8], looks: impl FnOnce(&Pixels)) -> Option<Drawn> {
        let source = Source::open(data)?;
        if self.is_logo {
            let (width, height, pixels) = TitleLettering::make(&source, self.size.w * self.scale, self.size.h * self.scale)?;
            return Some(Drawn { width, height, pixels, is_whole: false });
        }
        let (mut width, mut height) = ((self.size.w * self.scale).round(), (self.size.h * self.scale).round());
        let (wide, high) = source.size();
        if !(width >= 1.0 && height >= 1.0 && width * height <= 50e6 && wide > 0.0 && high > 0.0) { return None }
        if self.keeps_shape {
            // More pixels than it has show nothing more.
            let most = if source.is_drawing() { f64::INFINITY } else { 1.0 };
            let fit = (width / wide).min(height / high).min(most);
            (width, height) = ((wide * fit).round().max(1.0), (high * fit).round().max(1.0));
        }
        // Decoding straight to about the size that is needed takes much less time and memory than the whole picture.
        let fill = (width / wide).max(height / high);
        let pixels = source.decode(fill)?;
        looks(&pixels);
        let (across, down) = (pixels.width as f64 / wide, pixels.height as f64 / high);
        let anchor = self.anchor_of(Size { w: wide, h: high });
        let part = Part { left: (wide - width / fill) * anchor.x * across, top: (high - height / fill) * anchor.y * down, width: width / fill * across,
            height: height / fill * down };
        let mut is_whole = pixels.kind == crate::colours::Kind::Rgb;
        let (width, height) = (width as u32, height as u32);
        let mut made = fit(&pixels, part, width, height, false)?;
        drop(pixels);
        if !is_whole && self.is_whole() {
            for pixel in made.as_chunks_mut::<4>().0 { pixel[3] = 255 }
            is_whole = true;
        }
        if let Some(border) = self.border { self.draw_border(&border, &mut made, width, height) }
        Some(Drawn { width, height, pixels: made, is_whole })
    }

    /// Takes away what the theme's shape and the page leave out.
    pub(crate) fn cut_out(&self, drawn: &mut Drawn) {
        if !self.cuts() { return }
        if self.notch > 0.0 { bite(&mut drawn.pixels, drawn.width as usize, drawn.height as usize, self.notch * self.scale) }
        if self.melts { Melt::melt(&mut drawn.pixels, drawn.width, drawn.height) }
        drawn.is_whole = false;
    }

    /// Where a poster stands in for wide artwork, its upper edge is only sky or lettering, and the faces are below that.
    pub fn anchor_of(&self, picture: Size) -> Point {
        if self.anchor.y == 0.0 && picture.h > picture.w && self.size.w > self.size.h { point(self.anchor.x, 0.4) } else { self.anchor }
    }

    /// Half of the line falls outside, and is cut off: by the picture's own edge, and at round corners by whoever shows it.
    fn draw_border(&self, border: &Border, pixels: &mut [u8], width: u32, height: u32) {
        let area = rect(0.0, 0.0, width as f64, height as f64);
        let mut path = Path::new();
        if self.notch > 0.0 { path = notched(area, self.notch * self.scale) } else { path.rounded(area, Corners::circular(self.corner * self.scale)); }
        let (Some(path), Some(mut canvas)) = (path.skia(Xf::ID), tiny_skia::PixmapMut::from_bytes(pixels, width, height)) else { return };
        let mut paint = tiny_skia::Paint::default();
        let tone = border.tone.color();
        paint.set_color(tiny_skia::Color::from_rgba(tone.r, tone.g, tone.b, tone.a.clamp(0.0, 1.0)).unwrap_or(tiny_skia::Color::TRANSPARENT));
        let line = tiny_skia::Stroke { width: (border.width * self.scale * 2.0) as f32, ..Default::default() };
        canvas.stroke_path(&path, &paint, &line, tiny_skia::Transform::identity(), None);
    }
}

/// Everything about it, in whole numbers.
type Exactly = ([u64; 8], Option<([u8; 3], u64)>, [bool; 3]);

impl Cut {
    fn exactly(&self) -> Exactly {
        // Zero can be below zero too.
        let whole = |value: f64| (value + 0.0).to_bits();
        let border = self.border.map_or(0.0, |border| border.width);
        ([self.size.w, self.size.h, self.scale, self.corner, self.notch, border, self.anchor.x, self.anchor.y].map(whole),
         self.border.map(|border| ([border.tone.red, border.tone.green, border.tone.blue], whole(border.tone.opacity))),
             [self.is_logo, self.keeps_shape, self.melts])
    }
}

impl PartialEq for Cut { fn eq(&self, other: &Cut) -> bool { self.exactly() == other.exactly() } }
impl Eq for Cut {}
impl Hash for Cut { fn hash<H: Hasher>(&self, state: &mut H) { self.exactly().hash(state) } }

/// A round bite out of each corner.
fn bite(pixels: &mut [u8], width: usize, height: usize, bite: f64) {
    let reach = ((bite + 1.0).ceil() as usize).min(width).min(height);
    for y in 0..reach {
        for x in 0..reach {
            let away = (x as f64 + 0.5).hypot(y as f64 + 0.5);
            let there = ((away - bite + 0.5).clamp(0.0, 1.0) * 256.0) as u32;
            if there == 256 { continue }
            // A small picture can have one pixel in the reach of two bites.
            let (right, below) = (width - 1 - x, height - 1 - y);
            for (x, y) in [(x, y), (right, y), (x, below), (right, below)] {
                for part in &mut pixels[(y * width + x) * 4..][..4] { *part = (*part as u32 * there >> 8) as u8 }
            }
        }
    }
}

/// A box with a round bite out of each corner, like a ticket.
pub fn notched(area: Rect, notch: f64) -> Path {
    let (left, top, right, bottom) = (area.min_x(), area.min_y(), area.max_x(), area.max_y());
    let mut path = Path::new();
    path.move_to(left + notch, top).line_to(right - notch, top);
    path.arc(point(right, top), notch, notch, 180.0, 90.0, false).line_to(right, bottom - notch);
    path.arc(point(right, bottom), notch, notch, 270.0, 180.0, false).line_to(left + notch, bottom);
    path.arc(point(left, bottom), notch, notch, 360.0, 270.0, false).line_to(left, top + notch);
    path.arc(point(left, top), notch, notch, 90.0, 0.0, false).close();
    path
}
