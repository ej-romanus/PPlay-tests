//! Sizes and places, in points, as SwiftUI counts them: y goes down.

/// An end that is as large as there is room for, Swift's `.infinity`.
pub const INF: f64 = f64::INFINITY;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size { pub w: f64, pub h: f64 }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point { pub x: f64, pub y: f64 }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

pub const fn size(w: f64, h: f64) -> Size { Size { w, h } }
pub const fn point(x: f64, y: f64) -> Point { Point { x, y } }
pub const fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect { x, y, w, h } }

impl Size {
    pub const ZERO: Size = size(0.0, 0.0);
    pub fn max(self, other: Size) -> Size { size(self.w.max(other.w), self.h.max(other.h)) }
    pub fn rect(self) -> Rect { rect(0.0, 0.0, self.w, self.h) }
}

impl Point {
    pub const ZERO: Point = point(0.0, 0.0);
    pub fn distance(self, other: Point) -> f64 { (self.x - other.x).hypot(self.y - other.y) }
}

impl std::ops::Add for Point { type Output = Point; fn add(self, other: Point) -> Point { point(self.x + other.x, self.y + other.y) } }
impl std::ops::Sub for Point { type Output = Point; fn sub(self, other: Point) -> Point { point(self.x - other.x, self.y - other.y) } }

impl Rect {
    pub const ZERO: Rect = rect(0.0, 0.0, 0.0, 0.0);
    pub fn origin(self) -> Point { point(self.x, self.y) }
    pub fn size(self) -> Size { size(self.w, self.h) }
    pub fn min_x(self) -> f64 { self.x }
    pub fn min_y(self) -> f64 { self.y }
    pub fn max_x(self) -> f64 { self.x + self.w }
    pub fn max_y(self) -> f64 { self.y + self.h }
    pub fn mid_x(self) -> f64 { self.x + self.w / 2.0 }
    pub fn mid_y(self) -> f64 { self.y + self.h / 2.0 }
    pub fn mid(self) -> Point { point(self.mid_x(), self.mid_y()) }
    pub fn is_empty(self) -> bool { !(self.w > 0.0 && self.h > 0.0) }
    pub fn contains(self, at: Point) -> bool { at.x >= self.x && at.y >= self.y && at.x < self.max_x() && at.y < self.max_y() }
    /// Smaller on every side, or larger when negative.
    pub fn inset(self, dx: f64, dy: f64) -> Rect { rect(self.x + dx, self.y + dy, self.w - 2.0 * dx, self.h - 2.0 * dy) }
    pub fn offset(self, dx: f64, dy: f64) -> Rect { rect(self.x + dx, self.y + dy, self.w, self.h) }
    pub fn touches(self, other: Rect) -> bool { self.x < other.max_x() && other.x < self.max_x() && self.y < other.max_y() && other.y < self.max_y() }
    /// The part that both have, or an empty one.
    pub fn intersection(self, other: Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        rect(x, y, (self.max_x().min(other.max_x()) - x).max(0.0), (self.max_y().min(other.max_y()) - y).max(0.0))
    }
    pub fn union(self, other: Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        rect(x, y, self.max_x().max(other.max_x()) - x, self.max_y().max(other.max_y()) - y)
    }
    pub fn at(self, unit: Unit) -> Point { point(self.x + self.w * unit.x, self.y + self.h * unit.y) }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets { pub top: f64, pub leading: f64, pub bottom: f64, pub trailing: f64 }

impl Insets {
    pub const ZERO: Insets = Insets { top: 0.0, leading: 0.0, bottom: 0.0, trailing: 0.0 };
    pub const fn all(by: f64) -> Insets { Insets { top: by, leading: by, bottom: by, trailing: by } }
    pub const fn new(top: f64, leading: f64, bottom: f64, trailing: f64) -> Insets { Insets { top, leading, bottom, trailing } }
    pub fn across(self) -> f64 { self.leading + self.trailing }
    pub fn down(self) -> f64 { self.top + self.bottom }
}

/// A place within something, from (0, 0) at the upper left to (1, 1), Swift's `UnitPoint`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit { pub x: f64, pub y: f64 }

pub const fn unit(x: f64, y: f64) -> Unit { Unit { x, y } }

impl Unit {
    pub const CENTER: Unit = unit(0.5, 0.5);
    pub const TOP: Unit = unit(0.5, 0.0);
    pub const BOTTOM: Unit = unit(0.5, 1.0);
    pub const LEADING: Unit = unit(0.0, 0.5);
    pub const TRAILING: Unit = unit(1.0, 0.5);
    pub const TOP_LEADING: Unit = unit(0.0, 0.0);
    pub const TOP_TRAILING: Unit = unit(1.0, 0.0);
    pub const BOTTOM_LEADING: Unit = unit(0.0, 1.0);
    pub const BOTTOM_TRAILING: Unit = unit(1.0, 1.0);
}

impl Default for Unit { fn default() -> Self { Unit::CENTER } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Axis { #[default] Down, Across }

/// Where things stand from side to side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum H { Leading, #[default] Center, Trailing }

/// Where things stand from top to bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum V { Top, #[default] Center, Bottom, FirstBaseline, LastBaseline }

/// Both, Swift's `Alignment`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Align { pub h: H, pub v: V }

impl Align {
    pub const CENTER: Align = Align { h: H::Center, v: V::Center };
    pub const TOP: Align = Align { h: H::Center, v: V::Top };
    pub const BOTTOM: Align = Align { h: H::Center, v: V::Bottom };
    pub const LEADING: Align = Align { h: H::Leading, v: V::Center };
    pub const TRAILING: Align = Align { h: H::Trailing, v: V::Center };
    pub const TOP_LEADING: Align = Align { h: H::Leading, v: V::Top };
    pub const TOP_TRAILING: Align = Align { h: H::Trailing, v: V::Top };
    pub const BOTTOM_LEADING: Align = Align { h: H::Leading, v: V::Bottom };
    pub const BOTTOM_TRAILING: Align = Align { h: H::Trailing, v: V::Bottom };
    pub const LEADING_FIRST_BASELINE: Align = Align { h: H::Leading, v: V::FirstBaseline };
}

impl From<H> for Align { fn from(h: H) -> Self { Align { h, v: V::Center } } }
impl From<V> for Align { fn from(v: V) -> Self { Align { h: H::Center, v } } }

/// How a picture of the page is put on the screen: moved, made larger or turned. `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf { pub a: f64, pub b: f64, pub c: f64, pub d: f64, pub e: f64, pub f: f64 }

impl Default for Xf { fn default() -> Self { Xf::ID } }

impl Xf {
    pub const ID: Xf = Xf { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    pub fn moved(x: f64, y: f64) -> Xf { Xf { e: x, f: y, ..Xf::ID } }
    pub fn scaled(x: f64, y: f64) -> Xf { Xf { a: x, d: y, ..Xf::ID } }
    pub fn turned(degrees: f64) -> Xf {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Xf { a: cos, b: sin, c: -sin, d: cos, e: 0.0, f: 0.0 }
    }
    /// First `inner`, then this one.
    pub fn then_in(self, inner: Xf) -> Xf {
        Xf {
            a: self.a * inner.a + self.c * inner.b, b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d, d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e, f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }
    /// The same around a point that stays where it is.
    pub fn around(self, at: Point) -> Xf { Xf::moved(at.x, at.y).then_in(self).then_in(Xf::moved(-at.x, -at.y)) }
    pub fn point(self, at: Point) -> Point { point(self.a * at.x + self.c * at.y + self.e, self.b * at.x + self.d * at.y + self.f) }
    pub fn is_straight(self) -> bool { self.b == 0.0 && self.c == 0.0 }
    /// How much larger things get, on average.
    pub fn scale(self) -> f64 { (self.a * self.d - self.b * self.c).abs().sqrt() }
    pub fn inverse(self) -> Option<Xf> {
        let all = self.a * self.d - self.b * self.c;
        if all.abs() < 1e-12 { return None }
        let (a, b, c, d) = (self.d / all, -self.b / all, -self.c / all, self.a / all);
        Some(Xf { a, b, c, d, e: -(a * self.e + c * self.f), f: -(b * self.e + d * self.f) })
    }
    /// The smallest upright box around a turned one.
    pub fn rect(self, area: Rect) -> Rect {
        let corners = [point(area.x, area.y), point(area.max_x(), area.y), point(area.x, area.max_y()), point(area.max_x(), area.max_y())].map(|at| self.point(at));
        let (mut left, mut top, mut right, mut bottom) = (INF, INF, -INF, -INF);
        for at in corners { left = left.min(at.x); top = top.min(at.y); right = right.max(at.x); bottom = bottom.max(at.y) }
        rect(left, top, right - left, bottom - top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_and_back() {
        let way = Xf::moved(10.0, 5.0).then_in(Xf::turned(30.0)).then_in(Xf::scaled(2.0, 3.0));
        let at = way.inverse().unwrap().point(way.point(point(3.0, 4.0)));
        assert!(at.distance(point(3.0, 4.0)) < 1e-9);
        let still = Xf::turned(77.0).around(point(8.0, 9.0)).point(point(8.0, 9.0));
        assert!(still.distance(point(8.0, 9.0)) < 1e-9);
    }
}
