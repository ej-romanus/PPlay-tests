//! Colours as the screen gets them: sRGB, not multiplied with their opacity.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color { pub r: f32, pub g: f32, pub b: f32, pub a: f32 }

impl Color {
    pub const WHITE: Color = Color::rgb(1.0, 1.0, 1.0);
    pub const BLACK: Color = Color::rgb(0.0, 0.0, 0.0);
    pub const CLEAR: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const fn rgb(r: f32, g: f32, b: f32) -> Color { Color { r, g, b, a: 1.0 } }
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color { Color { r, g, b, a } }
    pub fn bytes(r: u8, g: u8, b: u8) -> Color { Color::rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0) }
    /// Paler by this much, on top of what it has.
    pub fn opacity(self, by: f64) -> Color { Color { a: self.a * by as f32, ..self } }
    pub fn mix(self, other: Color, part: f32) -> Color {
        let go = |from: f32, to: f32| from + (to - from) * part;
        Color { r: go(self.r, other.r), g: go(self.g, other.g), b: go(self.b, other.b), a: go(self.a, other.a) }
    }
    pub fn parts(self) -> [f64; 4] { [self.r as f64, self.g as f64, self.b as f64, self.a as f64] }
    pub fn from_parts(parts: &[f64]) -> Color { Color { r: parts[0] as f32, g: parts[1] as f32, b: parts[2] as f32, a: parts[3].clamp(0.0, 1.0) as f32 } }
}

/// One colour of a gradient, and where it is, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop { pub color: Color, pub at: f32 }

/// What something is filled with.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Solid(Color),
    /// From one place of the filled area to another.
    Linear { stops: std::rc::Rc<[Stop]>, from: crate::geom::Unit, to: crate::geom::Unit },
    /// Around a place of the filled area, from one distance in points to another.
    Radial { stops: std::rc::Rc<[Stop]>, center: crate::geom::Unit, from: f64, to: f64 },
    /// Around a place, beginning at the right and going clockwise.
    Angular { stops: std::rc::Rc<[Stop]>, center: crate::geom::Unit },
}

impl From<Color> for Fill { fn from(color: Color) -> Self { Fill::Solid(color) } }

/// Evenly spread colours from one end to the other, Swift's `LinearGradient(colors:startPoint:endPoint:)`.
pub fn linear(colors: &[Color], from: crate::geom::Unit, to: crate::geom::Unit) -> Fill {
    let last = (colors.len().max(2) - 1) as f32;
    Fill::Linear { stops: colors.iter().enumerate().map(|(at, color)| Stop { color: *color, at: at as f32 / last }).collect(), from, to }
}
