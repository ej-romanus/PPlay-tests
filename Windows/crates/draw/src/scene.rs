//! One picture of the window, as a list of things to draw from back to front. What makes it knows nothing of graphics cards, and what
//! draws it knows nothing of views.
//!
//! All measures are points. The renderer multiplies them with [`Scene::scale`], and puts straight edges on whole pixels where they
//! were meant to be (see [`Item::xf`]).

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::color::{Color, Fill};
use crate::geom::{Point, Rect, Size, Xf, point};
use crate::text::GlyphRun;

#[derive(Default)]
pub struct Scene {
    /// Of the window, in points.
    pub size: Size,
    /// Pixels for each point.
    pub scale: f64,
    pub items: Vec<Item>,
    /// What cuts items. The first one cuts nothing.
    pub clips: Vec<Clip>,
}

pub struct Item {
    pub what: What,
    /// From the item's own points to the window's.
    pub xf: Xf,
    /// A place in [`Scene::clips`].
    pub clip: u32,
    /// On top of what the colours say. A group has its own.
    pub opacity: f32,
}

/// Everything outside of it is gone, and everything outside of what it lies in.
pub struct Clip { pub area: Rect, pub corners: Corners, pub xf: Xf, pub parent: u32, pub path: Option<Rc<Path>> }

pub enum What {
    Shape { area: Rect, corners: Corners, fill: Fill, line: Option<f64> },
    Path { path: Rc<Path>, fill: Fill, line: Option<Line> },
    /// The soft shadow of a shape, as Swift's `.shadow(color:radius:)`: blurred with a standard deviation of half its radius.
    Shadow { area: Rect, corners: Corners, color: Color, radius: f64 },
    /// - `part`: which part of the picture is shown, from 0 to 1.
    /// - `tint`: for a picture that is only a shape, such as an icon. It gets this fill, over the whole area.
    Picture { picture: Picture, area: Rect, part: Rect, corners: Corners, tint: Option<Color> },
    /// - `at`: where the text's upper left corner is.
    Glyphs { run: Rc<GlyphRun>, at: Point, color: Color },
    /// The film is seen here. In front of a film of its own plane this is a hole.
    Film { area: Rect, corners: Corners },
    /// Everything up to its [`What::End`] is drawn by itself first, and then as one picture.
    Begin(Group),
    /// What comes now, up to the `End`, isn't seen: only where it covers, the group is.
    Mask,
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct Group {
    pub opacity: f32,
    /// A standard deviation of half of this, in points.
    pub blur: f64,
    /// What it covers, for a picture no larger than needed. In the window's points.
    pub area: Rect,
    /// Saturation, 1 being as it is.
    pub colorfulness: f32,
    /// Only where it covers counts, and it gets this colour: the shadow of whatever is in it.
    pub tint: Option<Color>,
}

impl Group { pub fn pale(opacity: f32, area: Rect) -> Group { Group { opacity, blur: 0.0, area, colorfulness: 1.0, tint: None } } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Round {
    /// Apple's, which goes over into the straight edge softly.
    #[default] Continuous,
    /// A part of a circle.
    Circular,
}

/// How round the four corners are, in points. Never rounder than half of the shorter side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners { pub top_leading: f64, pub top_trailing: f64, pub bottom_trailing: f64, pub bottom_leading: f64, pub round: Round }

impl Corners {
    pub const NONE: Corners = Corners { top_leading: 0.0, top_trailing: 0.0, bottom_trailing: 0.0, bottom_leading: 0.0, round: Round::Continuous };
    pub const fn all(radius: f64) -> Corners { Corners { top_leading: radius, top_trailing: radius, bottom_trailing: radius, bottom_leading: radius, round: Round::Continuous } }
    pub const fn circular(radius: f64) -> Corners { Corners { round: Round::Circular, ..Corners::all(radius) } }
    pub fn is_none(&self) -> bool { self.top_leading <= 0.0 && self.top_trailing <= 0.0 && self.bottom_trailing <= 0.0 && self.bottom_leading <= 0.0 }
    /// No larger than an area allows.
    pub fn within(self, size: Size) -> Corners {
        let most = (size.w.min(size.h) / 2.0).max(0.0);
        let fit = |radius: f64| radius.clamp(0.0, most);
        Corners { top_leading: fit(self.top_leading), top_trailing: fit(self.top_trailing), bottom_trailing: fit(self.bottom_trailing), bottom_leading: fit(self.bottom_leading), round: self.round }
    }
    /// Of a shape that is smaller by this much on every side.
    pub fn inset(self, by: f64) -> Corners {
        let fit = |radius: f64| if radius <= 0.0 { 0.0 } else { (radius - by).max(0.0) };
        Corners { top_leading: fit(self.top_leading), top_trailing: fit(self.top_trailing), bottom_trailing: fit(self.bottom_trailing), bottom_leading: fit(self.bottom_leading), round: self.round }
    }
}

/// A line along a path, its middle on the path.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub width: f64, pub cap: Cap, pub join: Join, pub dash: Option<(Rc<[f64]>, f64)> }

impl Line { pub fn new(width: f64) -> Line { Line { width, cap: Cap::Butt, join: Join::Miter, dash: None } } pub fn round(width: f64) -> Line { Line { width, cap: Cap::Round, join: Join::Round, dash: None } } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap { Butt, Round, Square }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join { Miter, Round, Bevel }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step { Move(Point), Line(Point), Quad(Point, Point), Cubic(Point, Point, Point), Close }

/// Any outline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path { pub steps: Vec<Step>, /// Where two parts lie over each other there is a hole.
    pub even_odd: bool }

impl Path {
    pub fn new() -> Path { Path::default() }
    pub fn move_to(&mut self, x: f64, y: f64) -> &mut Path { self.steps.push(Step::Move(point(x, y))); self }
    pub fn line_to(&mut self, x: f64, y: f64) -> &mut Path { self.steps.push(Step::Line(point(x, y))); self }
    pub fn quad_to(&mut self, bend: Point, to: Point) -> &mut Path { self.steps.push(Step::Quad(bend, to)); self }
    pub fn cubic_to(&mut self, one: Point, two: Point, to: Point) -> &mut Path { self.steps.push(Step::Cubic(one, two, to)); self }
    pub fn close(&mut self) -> &mut Path { self.steps.push(Step::Close); self }
    pub fn rect(&mut self, area: Rect) -> &mut Path {
        self.move_to(area.x, area.y).line_to(area.max_x(), area.y).line_to(area.max_x(), area.max_y()).line_to(area.x, area.max_y()).close()
    }
    pub fn ellipse(&mut self, area: Rect) -> &mut Path { self.arc(area.mid(), area.w / 2.0, area.h / 2.0, 0.0, 360.0, true).close() }
    /// From one angle to another, in degrees, clockwise as one sees it. 0 is at the right.
    /// - `begins`: a part of its own, rather than joined to what comes before by a line.
    pub fn arc(&mut self, middle: Point, rx: f64, ry: f64, from: f64, to: f64, begins: bool) -> &mut Path {
        let (from, to) = (from.to_radians(), to.to_radians());
        let count = ((to - from).abs() / (std::f64::consts::FRAC_PI_2 + 1e-9)).ceil().max(1.0) as usize;
        let step = (to - from) / count as f64;
        let reach = 4.0 / 3.0 * (step / 4.0).tan();
        let at = |angle: f64| point(middle.x + rx * angle.cos(), middle.y + ry * angle.sin());
        let first = at(from);
        if begins { self.move_to(first.x, first.y); } else { self.line_to(first.x, first.y); }
        for number in 0..count {
            let (one, two) = (from + step * number as f64, from + step * (number + 1) as f64);
            let (start, end) = (at(one), at(two));
            self.cubic_to(point(start.x - reach * rx * one.sin(), start.y + reach * ry * one.cos()), point(end.x + reach * rx * two.sin(), end.y - reach * ry * two.cos()), end);
        }
        self
    }

    /// A box with round corners, Apple's or parts of a circle.
    pub fn rounded(&mut self, area: Rect, corners: Corners) -> &mut Path {
        let corners = corners.within(area.size());
        let (left, top, right, bottom) = (area.x, area.y, area.max_x(), area.max_y());
        // For each corner: where it is, and which way its two edges go from there, in the order in which the outline passes them.
        let all = [
            (corners.top_trailing, point(right, top), (-1.0, 0.0), (0.0, 1.0)),
            (corners.bottom_trailing, point(right, bottom), (0.0, -1.0), (-1.0, 0.0)),
            (corners.bottom_leading, point(left, bottom), (1.0, 0.0), (0.0, -1.0)),
            (corners.top_leading, point(left, top), (0.0, 1.0), (1.0, 0.0)),
        ];
        let half = area.w.min(area.h) / 2.0;
        for (number, (radius, at, before, after)) in all.into_iter().enumerate() {
            let on = |along: f64, across: f64| point(at.x + before.0 * along + after.0 * across, at.y + before.1 * along + after.1 * across);
            let go = |path: &mut Path, to: Point| { if number == 0 { path.move_to(to.x, to.y); } else { path.line_to(to.x, to.y); } };
            if radius <= 0.0 { go(self, at); continue }
            if corners.round == Round::Circular {
                let bend = radius * (1.0 - 0.552_284_75);
                go(self, on(radius, 0.0));
                self.cubic_to(on(bend, 0.0), on(0.0, bend), on(0.0, radius));
                continue;
            }
            // The curve of UIKit's `.continuous`: it begins 1.528665 radii before the corner, or as far as there is room.
            let reach = (half / radius).min(1.528665);
            let soft = ((reach - 1.0) / 0.528665).clamp(0.0, 1.0);
            let mix = |circle: f64, apple: f64| (circle + (apple - circle) * soft) * radius;
            go(self, on(mix(1.0, 1.528665), 0.0));
            // Without that room it turns into a quarter of a circle, cut at the same three places, so that a capsule has no kinks.
            self.cubic_to(on(mix(0.868679, 1.08849296), 0.0), on(mix(0.738642, 0.86840694), mix(0.025866, 0.0)), on(mix(0.6173, 0.63149379), mix(0.0761, 0.07491139)));
            self.cubic_to(on(mix(0.372288, 0.37282383), mix(0.177614, 0.16905956)), on(mix(0.177614, 0.16905956), mix(0.372288, 0.37282383)), on(mix(0.0761, 0.07491139), mix(0.6173, 0.63149379)));
            self.cubic_to(on(mix(0.025866, 0.0), mix(0.738642, 0.86840694)), on(0.0, mix(0.868679, 1.08849296)), on(0.0, mix(1.0, 1.528665)));
        }
        self.close()
    }

    pub fn moved(&self, dx: f64, dy: f64) -> Path { self.changed(Xf::moved(dx, dy)) }
    pub fn changed(&self, xf: Xf) -> Path {
        Path {
            even_odd: self.even_odd,
            steps: self.steps.iter().map(|step| match *step {
                Step::Move(to) => Step::Move(xf.point(to)),
                Step::Line(to) => Step::Line(xf.point(to)),
                Step::Quad(bend, to) => Step::Quad(xf.point(bend), xf.point(to)),
                Step::Cubic(one, two, to) => Step::Cubic(xf.point(one), xf.point(two), xf.point(to)),
                Step::Close => Step::Close,
            }).collect(),
        }
    }

    pub fn bounds(&self) -> Rect {
        let mut all: Option<Rect> = None;
        let mut add = |at: Point| { let at = Rect { x: at.x, y: at.y, w: 0.0, h: 0.0 }; all = Some(all.map_or(at, |all| all.union(at))) };
        for step in &self.steps {
            match *step {
                Step::Move(to) | Step::Line(to) => add(to),
                Step::Quad(bend, to) => { add(bend); add(to) }
                Step::Cubic(one, two, to) => { add(one); add(two); add(to) }
                Step::Close => {}
            }
        }
        all.unwrap_or_default()
    }

    /// For tiny-skia, which draws every outline, with or without a graphics card.
    pub fn skia(&self, xf: Xf) -> Option<tiny_skia::Path> {
        let mut path = tiny_skia::PathBuilder::new();
        let at = |to: Point| { let to = xf.point(to); (to.x as f32, to.y as f32) };
        for step in &self.steps {
            match *step {
                Step::Move(to) => { let to = at(to); path.move_to(to.0, to.1) }
                Step::Line(to) => { let to = at(to); path.line_to(to.0, to.1) }
                Step::Quad(bend, to) => { let (bend, to) = (at(bend), at(to)); path.quad_to(bend.0, bend.1, to.0, to.1) }
                Step::Cubic(one, two, to) => { let (one, two, to) = (at(one), at(two), at(to)); path.cubic_to(one.0, one.1, two.0, two.1, to.0, to.1) }
                Step::Close => path.close(),
            }
        }
        path.finish()
    }
}

/// Pixels that can be drawn. Copies share them, also between threads, so a picture is made away from the window's thread and then handed over.
#[derive(Clone)]
pub struct Picture(Arc<PictureInner>);

pub struct PictureInner {
    /// Never used twice, so a renderer can keep what it made of it.
    pub id: u64,
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and opacity, one byte each, multiplied with the opacity, line by line without gaps.
    pub pixels: Vec<u8>,
    /// Only its opacity counts: an icon, which gets the colour of the text around it.
    pub is_shape: bool,
}

impl Picture {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Picture { Picture::make(width, height, pixels, false) }
    pub fn shape(width: u32, height: u32, pixels: Vec<u8>) -> Picture { Picture::make(width, height, pixels, true) }
    fn make(width: u32, height: u32, pixels: Vec<u8>, is_shape: bool) -> Picture {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        assert_eq!(pixels.len(), width as usize * height as usize * 4, "a picture needs four bytes for each pixel");
        Picture(Arc::new(PictureInner { id: NEXT.fetch_add(1, Ordering::Relaxed), width, height, pixels, is_shape }))
    }
    pub fn size(&self) -> Size { Size { w: self.0.width as f64, h: self.0.height as f64 } }
    /// Tells when nobody has it any more, so that a renderer can let go of its own copy.
    pub fn downgrade(&self) -> std::sync::Weak<PictureInner> { Arc::downgrade(&self.0) }
}

impl std::ops::Deref for Picture { type Target = PictureInner; fn deref(&self) -> &PictureInner { &self.0 } }
impl PartialEq for Picture { fn eq(&self, other: &Self) -> bool { self.0.id == other.0.id } }
impl std::fmt::Debug for Picture { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "Picture {} ({}x{})", self.id, self.width, self.height) } }

impl Scene {
    pub fn clear(&mut self, size: Size, scale: f64) {
        (self.size, self.scale) = (size, scale);
        self.items.clear();
        self.clips.clear();
        self.clips.push(Clip { area: size.rect(), corners: Corners::NONE, xf: Xf::ID, parent: 0, path: None });
    }
}

/// Puts a scene on a screen, or into memory.
pub trait Renderer {
    fn draw(&mut self, scene: &Scene);
}
