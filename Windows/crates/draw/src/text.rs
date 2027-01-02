//! Words: which font they have, how they go on lines, and where each letter stands.

use std::rc::Rc;

use crate::color::Color;
use crate::geom::{H, Size};

/// Which drawing of the letters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// One that was added with [`add_font`], by the name it was added under, such as "PPlayCinema-SemiBold".
    Named(Rc<str>),
    /// The system's own.
    /// - `weight`: 400 is regular, 700 bold, 900 black.
    /// - `width`: in hundredths of the usual one, 75 for condensed, 125 for expanded.
    System { weight: u16, width: u16 },
    /// The system's own with letters of one width.
    Mono { weight: u16 },
    /// One that the computer may have, such as "Georgia". An ordinary one where it doesn't.
    Family { name: Rc<str>, weight: u16 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub face: Face,
    pub size: f64,
    /// More room between letters, in points.
    pub tracking: f64,
    /// All digits are equally wide.
    pub even_digits: bool,
    pub italic: bool,
}

impl Font {
    pub fn named(name: impl Into<Rc<str>>, size: f64) -> Font { Font { face: Face::Named(name.into()), size, tracking: 0.0, even_digits: false, italic: false } }
    pub fn system(size: f64, weight: u16) -> Font { Font { face: Face::System { weight, width: 100 }, size, tracking: 0.0, even_digits: false, italic: false } }
}

impl Default for Font { fn default() -> Self { Font::system(17.0, 400) } }

/// A part of a text that looks the same. What it doesn't say comes from around it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run { pub text: Rc<str>, pub font: Option<Font>, pub color: Option<Color>, pub underline: bool, pub strike: bool }

/// A text, in one or more parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Words(pub Rc<[Run]>);

impl Words {
    pub fn plain(text: impl Into<Rc<str>>) -> Words { Words(Rc::new([Run { text: text.into(), ..Run::default() }])) }
    pub fn is_empty(&self) -> bool { self.0.iter().all(|run| run.text.is_empty()) }
    pub fn string(&self) -> String { self.0.iter().map(|run| &*run.text).collect() }
}

impl From<&str> for Words { fn from(text: &str) -> Self { Words::plain(text) } }
impl From<String> for Words { fn from(text: String) -> Self { Words::plain(text) } }
impl From<&String> for Words { fn from(text: &String) -> Self { Words::plain(text.as_str()) } }
impl From<Rc<str>> for Words { fn from(text: Rc<str>) -> Self { Words::plain(text) } }
impl From<Vec<Run>> for Words { fn from(runs: Vec<Run>) -> Self { Words(runs.into()) } }

/// Where a text that has no room is cut off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cut { Head, Middle, #[default] Tail }

/// How a text is set, apart from its words.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub font: Font,
    pub align: H,
    /// `None` for as many as it needs.
    pub lines: Option<usize>,
    /// It has the room of that many lines even with fewer.
    pub keeps_lines: bool,
    /// How much smaller it may get, before it is cut off.
    pub least_scale: f64,
    /// Between two lines, on top of the font's own height.
    pub line_gap: f64,
    pub cut: Cut,
    pub capitals: bool,
}

impl Default for Setting {
    fn default() -> Self { Setting { font: Font::default(), align: H::Leading, lines: None, keeps_lines: false, least_scale: 1.0, line_gap: 0.0, cut: Cut::Tail, capitals: false } }
}

/// A font file with its settings, for a renderer. Two with the same number draw the same letters.
#[derive(Clone)]
pub struct FontFile {
    pub id: u64,
    pub data: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync>,
    /// For a file with several fonts.
    pub index: u32,
    /// Where on a variable font's axes, as OpenType's normalized coordinates.
    pub coords: Rc<[i16]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph { pub id: u32, pub x: f32, pub y: f32 }

/// Letters of one font and one colour beside each other.
pub struct GlyphRun {
    pub font: FontFile,
    /// In points.
    pub size: f32,
    /// Each with the place of its foot, from the upper left corner of the whole text.
    pub glyphs: Vec<Glyph>,
    /// `None` for the colour around the text.
    pub color: Option<Color>,
    /// How much bolder a font has to be drawn that has no bold letters, in points. 0 for most.
    pub bolder: f32,
    /// How much it leans where it has no italic letters, in degrees. 0 for most.
    pub leans: f32,
    /// It has pictures of its own in colour, such as emoji.
    pub is_colored: bool,
}

/// A straight line through or under letters.
#[derive(Clone, Copy, Debug)]
pub struct Stroke { pub x: f32, pub y: f32, pub width: f32, pub thickness: f32, pub color: Option<Color> }

/// Words with a place for every letter.
pub struct Laid {
    /// As wide as the widest line, in points, rounded up to whole pixels.
    pub size: Size,
    /// Where the letters stand, from the top.
    pub first_baseline: f64,
    pub last_baseline: f64,
    pub runs: Vec<Rc<GlyphRun>>,
    pub strokes: Vec<Stroke>,
    /// Something was cut off.
    pub is_cut: bool,
    pub line_count: usize,
}
