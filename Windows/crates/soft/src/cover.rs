//! How much of each pixel something covers.

use std::sync::OnceLock;

use pplay_draw::{Corners, Line, Path, Point, Rect, Step, Xf, scene};

use crate::blur;

/// A box of whole pixels, the far edges not in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bounds { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

impl Bounds {
    pub const NONE: Bounds = Bounds { left: 0, top: 0, right: 0, bottom: 0 };
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Bounds { Bounds { left, top, right, bottom } }
    /// Every pixel that a box touches.
    pub fn around(area: Rect) -> Bounds {
        let whole = |value: f64| value.clamp(-1e8, 1e8) as i32;
        Bounds::new(whole(area.x.floor()), whole(area.y.floor()), whole(area.max_x().ceil()), whole(area.max_y().ceil()))
    }
    pub fn width(self) -> usize { (self.right - self.left).max(0) as usize }
    pub fn height(self) -> usize { (self.bottom - self.top).max(0) as usize }
    pub fn count(self) -> usize { self.width() * self.height() }
    pub fn is_empty(self) -> bool { self.right <= self.left || self.bottom <= self.top }
    pub fn and(self, other: Bounds) -> Bounds {
        Bounds::new(self.left.max(other.left), self.top.max(other.top), self.right.min(other.right), self.bottom.min(other.bottom))
    }
    pub fn grow(self, by: i32) -> Bounds { Bounds::new(self.left - by, self.top - by, self.right + by, self.bottom + by) }
}

/// An edge that was meant to lie on a whole pixel does so, whatever the sums before made of it. One that moves stays where it is.
pub(crate) fn snap(value: f64) -> f64 {
    let whole = value.round();
    if (value - whole).abs() < 0.02 { whole } else { value }
}

/// The edges of an upright box, in pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edges { pub left: f64, pub top: f64, pub right: f64, pub bottom: f64 }

impl Edges {
    pub fn snapped(area: Rect) -> Edges { Edges { left: snap(area.x), top: snap(area.y), right: snap(area.max_x()), bottom: snap(area.max_y()) } }
    pub fn rect(self) -> Rect { scene_rect(self) }
    fn is_whole(self) -> bool { [self.left, self.top, self.right, self.bottom].iter().all(|edge| edge.fract() == 0.0) }
    /// How much of a pixel beside others the box covers, from side to side.
    fn across(self, x: i32) -> f64 { (self.right.min(x as f64 + 1.0) - self.left.max(x as f64)).clamp(0.0, 1.0) }
    fn down(self, y: i32) -> f64 { (self.bottom.min(y as f64 + 1.0) - self.top.max(y as f64)).clamp(0.0, 1.0) }
}

fn scene_rect(edges: Edges) -> Rect { pplay_draw::rect(edges.left, edges.top, (edges.right - edges.left).max(0.0), (edges.bottom - edges.top).max(0.0)) }

/// Something that covers pixels. Each band asks for its own part, so that none waits for another.
pub(crate) enum Cover {
    /// An upright box.
    Box(Edges),
    /// Outlines that don't cross themselves or each other, as straight pieces. The covered area is exact. One that goes the other way round is a hole.
    Outline { parts: Vec<Vec<[f32; 2]>>, bounds: Bounds },
    /// Any outline. A small one is made whole when it is first needed: where Skia begins changes its edges a little.
    Path { path: tiny_skia::Path, even_odd: bool, bounds: Bounds, made: OnceLock<Vec<u8>> },
    /// The shadow of an upright box without round corners.
    SoftBox { edges: Edges, sigma: f64 },
    /// Any other shadow, made when it is first needed.
    Soft { of: std::boxed::Box<Cover>, sigma: f64, bounds: Bounds, made: OnceLock<Vec<u8>> },
}

impl Cover {
    /// A shape, or the line along its inside.
    pub fn shape(area: Rect, corners: Corners, line: Option<f64>, device: Xf) -> Cover {
        let (device, edges) = settled(area, device);
        let corners = corners.within(area.size());
        let inner = line.map(|line| (area.inset(line, line), corners.inset(line))).filter(|(area, _)| !area.is_empty());
        if line.is_none() && corners.is_none() && let Some(edges) = edges { return Cover::Box(edges) }
        let mut parts = vec![flat(Path::new().rounded(area, corners), device)];
        if let Some((area, corners)) = inner {
            // The inner edge of a line is as straight as the outer one.
            let (device, _) = settled(area, device);
            let mut hole = flat(Path::new().rounded(area, corners), device);
            hole.reverse();
            parts.push(hole);
        }
        let bounds = bounds_of(parts[0].iter().copied());
        Cover::Outline { parts, bounds }
    }

    pub fn path(path: &Path, line: Option<&Line>, device: Xf) -> Option<Cover> {
        let (path, even_odd) = match line {
            None => (path.skia(device)?, path.even_odd),
            Some(line) => {
                let stroke = tiny_skia::Stroke {
                    width: line.width as f32,
                    // As in SwiftUI.
                    miter_limit: 10.0,
                    line_cap: match line.cap { scene::Cap::Butt => tiny_skia::LineCap::Butt, scene::Cap::Round => tiny_skia::LineCap::Round, scene::Cap::Square => tiny_skia::LineCap::Square },
                    line_join: match line.join { scene::Join::Miter => tiny_skia::LineJoin::Miter, scene::Join::Round => tiny_skia::LineJoin::Round, scene::Join::Bevel => tiny_skia::LineJoin::Bevel },
                    dash: None,
                };
                if line.width <= 0.0 { return None }
                let fine = device.scale() as f32;
                let mut path = path.skia(Xf::ID)?;
                if let Some((dash, from)) = &line.dash {
                    // Skia wants pairs. An odd number of lengths goes round twice, as in Core Graphics.
                    let times = if dash.len() % 2 == 1 { 2 } else { 1 };
                    let all = dash.iter().cycle().take(dash.len() * times).map(|length| *length as f32).collect();
                    if let Some(dash) = tiny_skia::StrokeDash::new(all, *from as f32) { path = path.dash(&dash, fine)?; }
                }
                let to = tiny_skia::Transform::from_row(device.a as f32, device.b as f32, device.c as f32, device.d as f32, device.e as f32, device.f as f32);
                (path.stroke(&stroke, fine)?.transform(to)?, false)
            }
        };
        let area = path.bounds();
        let bounds = Bounds::around(pplay_draw::rect(area.left() as f64, area.top() as f64, area.width() as f64, area.height() as f64));
        Some(Cover::Path { path, even_odd, bounds, made: OnceLock::new() })
    }

    /// - `seen`: where it is needed at most.
    pub fn shadow(area: Rect, corners: Corners, sigma: f64, device: Xf, seen: Bounds) -> Cover {
        let shape = Cover::shape(area, corners, None, device);
        if sigma < 0.05 { return shape }
        if let Cover::Box(edges) = shape { return Cover::SoftBox { edges, sigma } }
        let bounds = shape.bounds().grow(blur::reach(sigma)).and(seen);
        Cover::Soft { of: shape.into(), sigma, bounds, made: OnceLock::new() }
    }

    pub fn bounds(&self) -> Bounds {
        match self {
            Cover::Box(edges) => if edges.rect().is_empty() { Bounds::NONE } else { Bounds::around(edges.rect()) },
            Cover::Outline { bounds, .. } | Cover::Path { bounds, .. } | Cover::Soft { bounds, .. } => *bounds,
            Cover::SoftBox { edges, sigma } => if edges.rect().is_empty() { Bounds::NONE } else { Bounds::around(edges.rect()).grow(blur::reach(*sigma)) },
        }
    }

    /// Every pixel within its bounds is covered wholly.
    pub fn is_full(&self) -> bool { matches!(self, Cover::Box(edges) if edges.is_whole()) }

    /// Writes how much of each pixel of an area is covered, 255 being all of it.
    pub fn fill(&self, area: Bounds, out: &mut Vec<u8>) {
        out.clear();
        match self {
            Cover::Box(edges) => times(area, out, |x| edges.across(x), |y| edges.down(y)),
            Cover::SoftBox { edges, sigma } => {
                let soft = |from: f64, to: f64, at: i32| { let at = at as f64 + 0.5; blur::below((to - at) / sigma) - blur::below((from - at) / sigma) };
                times(area, out, |x| soft(edges.left, edges.right, x), |y| soft(edges.top, edges.bottom, y));
            }
            Cover::Outline { parts, .. } => fill_outline(parts, area, out),
            Cover::Path { path, even_odd, bounds, made } => {
                if bounds.count() > SMALL { return fill_path(path, *even_odd, 2, area, out) }
                copy(made.get_or_init(|| { let mut made = Vec::new(); fill_path(path, *even_odd, 4, *bounds, &mut made); made }), *bounds, area, out);
            }
            Cover::Soft { of, sigma, bounds, made } => {
                let made = made.get_or_init(|| {
                    let around = bounds.grow(blur::reach(*sigma));
                    let mut sharp = Vec::new();
                    of.fill(around, &mut sharp);
                    let soft = blur::blur::<1>(&sharp, around.width(), around.height(), *sigma, 1);
                    let inset = blur::reach(*sigma) as usize;
                    let mut made = Vec::with_capacity(bounds.count());
                    for row in soft.chunks_exact(around.width()).skip(inset).take(bounds.height()) {
                        made.extend(row[inset..inset + bounds.width()].iter().map(|value| (value + 0.5) as u8));
                    }
                    made
                });
                copy(made, *bounds, area, out);
            }
        }
    }
}

/// How many pixels an outline may have to be made whole.
const SMALL: usize = 1 << 18;

/// The part of something made before that lies in an area. Around it there is nothing.
fn copy(made: &[u8], bounds: Bounds, area: Bounds, out: &mut Vec<u8>) {
    let part = area.and(bounds);
    out.resize(area.count(), 0);
    if part.is_empty() { return }
    for y in part.top..part.bottom {
        let from = (y - bounds.top) as usize * bounds.width() + (part.left - bounds.left) as usize;
        let to = (y - area.top) as usize * area.width() + (part.left - area.left) as usize;
        out[to..to + part.width()].copy_from_slice(&made[from..from + part.width()]);
    }
}

/// Moves an upright area onto whole pixels where it was meant to lie on them. Gives its edges too, unless it is turned.
pub(crate) fn settled(area: Rect, device: Xf) -> (Xf, Option<Edges>) {
    let little = 1e-9 * device.scale().max(1e-9);
    if device.b.abs() > little || device.c.abs() > little { return (device, None) }
    let edges = Edges::snapped(device.rect(area));
    if area.is_empty() { return (device, Some(edges)) }
    let (a, d) = ((edges.right - edges.left) / area.w * device.a.signum(), (edges.bottom - edges.top) / area.h * device.d.signum());
    let e = if a >= 0.0 { edges.left - a * area.x } else { edges.right - a * area.x };
    let f = if d >= 0.0 { edges.top - d * area.y } else { edges.bottom - d * area.y };
    (Xf { a, b: 0.0, c: 0.0, d, e, f }, Some(edges))
}

fn bounds_of(points: impl Iterator<Item = [f32; 2]>) -> Bounds {
    let (mut left, mut top, mut right, mut bottom) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for [x, y] in points { left = left.min(x); top = top.min(y); right = right.max(x); bottom = bottom.max(y) }
    if left > right { return Bounds::NONE }
    Bounds::around(pplay_draw::rect(left as f64, top as f64, right as f64 - left as f64, bottom as f64 - top as f64))
}

/// Curves as straight pieces that are never further from them than a hundredth of a pixel.
fn flat(path: &Path, device: Xf) -> Vec<[f32; 2]> {
    let mut points: Vec<[f32; 2]> = Vec::with_capacity(path.steps.len() * 8);
    let mut now = Point::ZERO;
    for step in &path.steps {
        match *step {
            Step::Move(to) | Step::Line(to) => { now = device.point(to); points.push([now.x as f32, now.y as f32]) }
            Step::Quad(bend, to) => {
                let (bend, to) = (device.point(bend), device.point(to));
                let third = |from: Point| pplay_draw::point(from.x + (bend.x - from.x) * 2.0 / 3.0, from.y + (bend.y - from.y) * 2.0 / 3.0);
                curve(now, third(now), third(to), to, &mut points);
                now = to;
            }
            Step::Cubic(one, two, to) => {
                let (one, two, to) = (device.point(one), device.point(two), device.point(to));
                curve(now, one, two, to, &mut points);
                now = to;
            }
            Step::Close => {}
        }
    }
    points
}

fn curve(from: Point, one: Point, two: Point, to: Point, points: &mut Vec<[f32; 2]>) {
    let bend = |a: Point, b: Point, c: Point| (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y);
    let most = bend(from, one, two).max(bend(one, two, to));
    let count = (most * 0.75 / 0.01).sqrt().ceil().clamp(1.0, 400.0) as usize;
    for number in 1..=count {
        let t = number as f64 / count as f64;
        let s = 1.0 - t;
        let (a, b, c, d) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
        points.push([(a * from.x + b * one.x + c * two.x + d * to.x) as f32, (a * from.y + b * one.y + c * two.y + d * to.y) as f32]);
    }
}

/// Something that is the same in every row and every column, but for how strong it is.
fn times(area: Bounds, out: &mut Vec<u8>, across: impl Fn(i32) -> f64, down: impl Fn(i32) -> f64) {
    let across: Vec<f32> = (area.left..area.right).map(|x| across(x) as f32 * 255.0).collect();
    out.reserve(area.count());
    for y in area.top..area.bottom {
        let down = down(y) as f32;
        out.extend(across.iter().map(|across| (across * down + 0.5) as u8));
    }
}

/// Each piece of an outline says for every pixel how much the covered area to its right grows or shrinks there. Added up from left to
/// right, that is how much of each pixel is covered.
fn fill_outline(parts: &[Vec<[f32; 2]>], area: Bounds, out: &mut Vec<u8>) {
    let (width, height) = (area.width(), area.height());
    let wide = width + 2;
    let mut change = vec![0f32; wide * height];
    let (left, top) = (area.left as f32, area.top as f32);
    for part in parts {
        let Some(last) = part.last() else { continue };
        let mut from = *last;
        for &to in part {
            let (start, end) = (from, to);
            from = to;
            if start[1] == end[1] { continue }
            let (way, upper, lower) = if start[1] < end[1] { (1.0, start, end) } else { (-1.0, end, start) };
            let (x0, y0, x1, y1) = (upper[0] - left, upper[1] - top, lower[0] - left, lower[1] - top);
            if y1 <= 0.0 || y0 >= height as f32 { continue }
            let slope = (x1 - x0) / (y1 - y0);
            for row in (y0.max(0.0) as usize)..(y1.ceil() as usize).min(height) {
                let (from, to) = (y0.max(row as f32), y1.min(row as f32 + 1.0));
                if to <= from { continue }
                let at = |y: f32| if y == y1 { x1 } else { x0 + (y - y0) * slope };
                edge(&mut change[row * wide..(row + 1) * wide], width as f32, at(from), at(to), (to - from) * way);
            }
        }
    }
    out.reserve(area.count());
    for row in change.chunks_exact(wide) {
        let mut sum = 0f32;
        out.extend(row[..width].iter().map(|change| { sum += change; (sum.abs() * 255.0 + 0.5).min(255.0) as u8 }));
    }
}

/// One piece within one row, `tall` of a pixel high, downwards or upwards.
fn edge(row: &mut [f32], width: f32, from: f32, to: f32, tall: f32) {
    let (near, far) = if from < to { (from, to) } else { (to, from) };
    // What is beside the area counts as if it were at its edge.
    if near < 0.0 && far > 0.0 {
        let part = -near / (far - near);
        edge(row, width, 0.0, 0.0, tall * part);
        return edge(row, width, 0.0, far, tall * (1.0 - part));
    }
    if far <= 0.0 { row[0] += tall; return }
    if near >= width { return }
    if far > width { return edge(row, width, near, width, tall * (width - near) / (far - near)) }
    let first = near as usize;
    let last = far.ceil() as usize;
    if last <= first + 1 {
        let middle = (near + far) * 0.5 - first as f32;
        row[first] += tall * (1.0 - middle);
        row[first + 1] += tall * middle;
        return;
    }
    // Over several pixels: the part of each that lies to the right of the piece.
    let each = tall / (far - near);
    let mut before = 0.0;
    for (number, cell) in row.iter_mut().enumerate().take(last).skip(first) {
        let (start, end) = (near.max(number as f32), far.min(number as f32 + 1.0));
        let high = (end - start) * each;
        let covered = high * (number as f32 + 1.0 - (start + end) * 0.5);
        *cell += before + covered;
        before = high - covered;
    }
    row[last] += before;
}

/// Skia looks at sixteen places of a pixel. Here it is four or sixteen times as many, for edges as smooth as the ones of shapes.
/// - `fine`: how many of Skia's pixels lie beside each other in one of ours.
fn fill_path(path: &tiny_skia::Path, even_odd: bool, fine: usize, area: Bounds, out: &mut Vec<u8>) {
    let (width, height) = (area.width(), area.height());
    out.resize(area.count(), 0);
    let Some(mut mask) = tiny_skia::Mask::new((width * fine) as u32, (height * fine) as u32) else { return };
    let rule = if even_odd { tiny_skia::FillRule::EvenOdd } else { tiny_skia::FillRule::Winding };
    let by = fine as f32;
    mask.fill_path(path, rule, true, tiny_skia::Transform::from_row(by, 0.0, 0.0, by, -area.left as f32 * by, -area.top as f32 * by));
    let share = (fine * fine) as u32;
    for (out, rows) in out.chunks_exact_mut(width).zip(mask.data().chunks_exact(width * fine * fine)) {
        for (x, out) in out.iter_mut().enumerate() {
            let sum: u32 = (0..fine).map(|row| rows[row * width * fine + x * fine..][..fine].iter().map(|value| *value as u32).sum::<u32>()).sum();
            *out = ((sum + share / 2) / share) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pplay_draw::{point, rect};

    fn sum(cover: &Cover) -> f64 {
        let mut out = Vec::new();
        cover.fill(cover.bounds(), &mut out);
        out.iter().map(|value| *value as f64 / 255.0).sum()
    }

    #[test]
    fn outlines_cover_what_they_should() {
        let circle = Cover::shape(rect(3.3, 4.7, 40.0, 40.0), Corners::circular(20.0), None, Xf::ID);
        assert!((sum(&circle) - std::f64::consts::PI * 400.0).abs() < 1.5, "{}", sum(&circle));
        let turned = Cover::shape(rect(0.0, 0.0, 30.0, 10.0), Corners::NONE, None, Xf::turned(33.0));
        assert!((sum(&turned) - 300.0).abs() < 0.5, "{}", sum(&turned));
        let ring = Cover::shape(rect(1.0, 1.0, 20.0, 10.0), Corners::NONE, Some(1.0), Xf::ID);
        assert!((sum(&ring) - 56.0).abs() < 1e-6, "{}", sum(&ring));
        let path = Cover::path(Path::new().ellipse(rect(0.5, 0.5, 30.0, 20.0)), None, Xf::ID).unwrap();
        assert!((sum(&path) - std::f64::consts::PI * 150.0).abs() < 2.5, "{}", sum(&path));
    }

    #[test]
    fn a_part_is_the_same_as_in_the_whole() {
        for cover in [
            Cover::shape(rect(3.3, 4.7, 60.0, 40.0), Corners::all(14.0), Some(3.0), Xf::turned(12.0)),
            Cover::shadow(rect(20.0, 20.0, 50.0, 30.0), Corners::all(9.0), 6.0, Xf::ID, Bounds::new(-50, -50, 200, 200)),
            Cover::path(Path::new().move_to(2.0, 3.0).line_to(50.0, 20.0).line_to(9.0, 44.0), Some(&Line::round(5.0)), Xf::ID).unwrap(),
        ] {
            let all = Bounds::new(-20, -20, 100, 90);
            let part = Bounds::new(13, 9, 41, 30);
            let (mut whole, mut some) = (Vec::new(), Vec::new());
            cover.fill(all, &mut whole);
            cover.fill(part, &mut some);
            for y in part.top..part.bottom {
                for x in part.left..part.right {
                    let one = whole[(y - all.top) as usize * all.width() + (x - all.left) as usize];
                    let two = some[(y - part.top) as usize * part.width() + (x - part.left) as usize];
                    assert!(one.abs_diff(two) <= 1, "{x} {y}: {one} {two}");
                }
            }
        }
    }

    #[test]
    fn edges_meant_for_whole_pixels_are_sharp() {
        let cover = Cover::shape(rect(10.0 / 3.0, 20.0 / 3.0, 100.0 / 3.0, 50.0 / 3.0), Corners::NONE, None, Xf::scaled(3.0, 3.0));
        assert!(cover.is_full());
        assert_eq!(cover.bounds(), Bounds::new(10, 20, 110, 70));
        let (device, _) = settled(rect(0.0, 0.0, 10.0, 10.0), Xf { a: -1.0, e: 10.004, ..Xf::ID });
        assert!(device.point(point(10.0, 0.0)).distance(Point::ZERO) < 1e-9);
    }
}
