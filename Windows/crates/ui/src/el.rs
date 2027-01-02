//! What a view looks like: a tree of elements, each with what SwiftUI calls its modifiers around it.
//!
//! Elements are light. They only say what is wanted; the [`crate::tree::Tree`] keeps what is there, and changes as little of it as it can.
//! Two elements are the same one, seen at two moments, when they were written at the same place in the code, or have the same `.id(…)`.

use std::any::{Any, TypeId};
use std::future::Future;
use std::panic::Location;
use std::pin::Pin;
use std::rc::Rc;

use pplay_draw::scene::{Corners, Line, Path, Picture, Round};
use pplay_draw::text::{Cut, Face, Font, Setting, Words};
use pplay_draw::{Align, Axis, Color, Fill, H, Insets, Point, Rect, Size, Unit, V};

use crate::anim::Animation;
use crate::cx::{Cx, View};
use crate::env::{Env, EnvKey, EnvSet};
use crate::geo::{Geo, Placed};
use crate::input::{Drag, DragSpec, Field, KeyPress, Shortcut};
use crate::layout::Layout;
use crate::paint::{Look, Painter};
use crate::says::Says;
use crate::scroll::ScrollSpec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key { place: u64, is_id: bool }

impl Key {
    fn at(place: &'static Location<'static>) -> Key {
        // By what it says rather than where it is in memory, because the same place can be there more than once.
        let file = place.file().as_bytes();
        let end = file[file.len().saturating_sub(24)..].iter().fold(file.len() as u64, |hash, byte| (hash ^ *byte as u64).wrapping_mul(0x100_0000_01b3));
        Key { place: end.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((place.line() as u64) << 20 | place.column() as u64), is_id: false }
    }
    pub(crate) fn number(self) -> u64 { self.place }
    pub(crate) fn id(id: impl std::hash::Hash) -> Key { use std::hash::{BuildHasher, BuildHasherDefault}; Key { place: BuildHasherDefault::<rustc_hash::FxHasher>::default().hash_one(id), is_id: true } }
    fn in_slot(self, slot: usize) -> Key { if self.is_id { self } else { Key { place: self.place.rotate_left(7).wrapping_add(slot as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15), ..self } } }
}

/// An element with everything around it.
#[derive(Clone)]
pub struct El { pub(crate) key: Key, pub(crate) kind: Kind, pub(crate) kids: Vec<El> }

pub type Act = Rc<dyn Fn()>;
pub(crate) type Work = Pin<Box<dyn Future<Output = ()>>>;

/// Which of two sides are meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Top, Bottom, Leading, Trailing }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Show {
    /// As large as it is, with so many pixels for each point.
    Own(f64),
    Stretch,
    /// All of it can be seen.
    Fit,
    /// It covers everything. This part of it stays when something is cut.
    Fill(Unit),
}

/// An outline that takes the size of where it is.
#[derive(Clone)]
pub enum Shape {
    Rect(Corners),
    Circle, Capsule, Ellipse,
    Path(Rc<dyn Fn(Rect) -> Path>),
    Inset(Rc<Shape>, f64),
}

impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Shape::Rect(one), Shape::Rect(two)) => one == two,
            (Shape::Circle, Shape::Circle) | (Shape::Capsule, Shape::Capsule) | (Shape::Ellipse, Shape::Ellipse) => true,
            (Shape::Path(one), Shape::Path(two)) => Rc::ptr_eq(one, two),
            (Shape::Inset(one, by), Shape::Inset(two, other)) => by == other && one == two,
            _ => false,
        }
    }
}

impl Shape {
    /// Swift's `RoundedRectangle(cornerRadius:)` and `.rect(cornerRadius:)`.
    pub const fn rounded(radius: f64) -> Shape { Shape::Rect(Corners::all(radius)) }
    pub const fn circular(radius: f64) -> Shape { Shape::Rect(Corners::circular(radius)) }
    pub const RECT: Shape = Shape::Rect(Corners::NONE);
    pub fn uneven(top_leading: f64, bottom_leading: f64, bottom_trailing: f64, top_trailing: f64) -> Shape {
        Shape::Rect(Corners { top_leading, top_trailing, bottom_trailing, bottom_leading, round: Round::Continuous })
    }
    pub fn path(make: impl Fn(Rect) -> Path + 'static) -> Shape { Shape::Path(Rc::new(make)) }
    /// Smaller by this much on every side.
    pub fn inset(self, by: f64) -> Shape { Shape::Inset(Rc::new(self), by) }
    /// Filled with a colour or a gradient.
    #[track_caller]
    pub fn fill(self, fill: impl Into<Fill>) -> El { leaf(Kind::Shape(ShapeSpec { shape: self, fill: Some(fill.into()), line: None, trim: None })) }
    /// Filled with the colour around it.
    #[track_caller]
    pub fn el(self) -> El { leaf(Kind::Shape(ShapeSpec { shape: self, fill: None, line: None, trim: None })) }
    /// A line inside of its edge, Swift's `strokeBorder`.
    #[track_caller]
    pub fn border(self, fill: impl Into<Fill>, width: f64) -> El { leaf(Kind::Shape(ShapeSpec { shape: self, fill: Some(fill.into()), line: Some(ShapeLine::Inside(width)), trim: None })) }
    /// A line on its edge, Swift's `stroke`.
    #[track_caller]
    pub fn stroke(self, fill: impl Into<Fill>, line: impl Into<Line>) -> El { leaf(Kind::Shape(ShapeSpec { shape: self, fill: Some(fill.into()), line: Some(ShapeLine::On(line.into())), trim: None })) }
}

#[derive(Clone, PartialEq)]
pub(crate) enum ShapeLine { Inside(f64), On(Line) }

#[derive(Clone, PartialEq)]
pub(crate) struct ShapeSpec { pub shape: Shape, pub fill: Option<Fill>, pub line: Option<ShapeLine>, pub trim: Option<(f64, f64)> }

/// How something comes and goes.
#[derive(Clone, PartialEq)]
pub enum Transition {
    /// It is simply there.
    Identity,
    Opacity,
    Scale { scale: f64, anchor: Unit },
    /// From one side of its own place, as far as it is large.
    Move(Side),
    Offset(f64, f64),
    Both(Rc<Transition>, Rc<Transition>),
    Apart { coming: Rc<Transition>, going: Rc<Transition> },
    /// With a movement of its own, whatever the change around it has.
    Timed(Rc<Transition>, Animation),
}

impl Transition {
    pub const fn scale(scale: f64) -> Transition { Transition::Scale { scale, anchor: Unit::CENTER } }
    /// Swift's `.combined(with:)`.
    pub fn and(self, other: Transition) -> Transition { Transition::Both(Rc::new(self), Rc::new(other)) }
    /// Swift's `.asymmetric(insertion:removal:)`.
    pub fn apart(coming: Transition, going: Transition) -> Transition { Transition::Apart { coming: Rc::new(coming), going: Rc::new(going) } }
    /// Swift's `.animation(_:)` on a transition.
    pub fn timed(self, animation: Animation) -> Transition { Transition::Timed(Rc::new(self), animation) }
}

/// A value that two elements can be compared by, whatever its type.
pub(crate) trait AnyValue { fn same(&self, other: &dyn AnyValue) -> bool; fn any(&self) -> &dyn Any; }
impl<T: PartialEq + 'static> AnyValue for T {
    fn same(&self, other: &dyn AnyValue) -> bool { other.any().downcast_ref::<T>().is_some_and(|other| self == other) }
    fn any(&self) -> &dyn Any { self }
}

pub(crate) trait AnyView { fn body(&self, cx: &mut Cx) -> El; fn kind(&self) -> TypeId; fn same(&self, other: &dyn AnyView) -> bool; fn any(&self) -> &dyn Any; fn name(&self) -> &'static str; }
impl<V: View> AnyView for V {
    fn body(&self, cx: &mut Cx) -> El { View::body(self, cx) }
    fn kind(&self) -> TypeId { TypeId::of::<V>() }
    fn same(&self, other: &dyn AnyView) -> bool { other.any().downcast_ref::<V>().is_some_and(|other| View::same(self, other)) }
    fn any(&self) -> &dyn Any { self }
    fn name(&self) -> &'static str { std::any::type_name::<V>() }
}

/// One thing about how text is set.
#[derive(Clone)]
pub(crate) enum TextMod {
    Font(Font), Face(Face), Tracking(f64), EvenDigits, Italic, Lines(Option<usize>, bool), LeastScale(f64), Gap(f64), Align(H), Cut(Cut), Capitals(bool),
    With(Rc<dyn Fn(&mut Setting)>), From(Rc<dyn Fn(&Env, &mut Setting)>),
}

impl TextMod {
    pub(crate) fn change(&self, env: &Env, text: &mut Setting) {
        match self {
            TextMod::Font(font) => { let even = text.font.even_digits || font.even_digits; text.font = Font { even_digits: even, ..font.clone() } }
            TextMod::Face(face) => text.font.face = face.clone(),
            TextMod::Tracking(by) => text.font.tracking = *by,
            TextMod::EvenDigits => text.font.even_digits = true,
            TextMod::Italic => text.font.italic = true,
            TextMod::Lines(lines, keeps) => (text.lines, text.keeps_lines) = (*lines, *keeps),
            TextMod::LeastScale(scale) => text.least_scale = *scale,
            TextMod::Gap(gap) => text.line_gap = *gap,
            TextMod::Align(align) => text.align = *align,
            TextMod::Cut(cut) => text.cut = *cut,
            TextMod::Capitals(capitals) => text.capitals = *capitals,
            TextMod::With(change) => change(text),
            TextMod::From(change) => change(env, text),
        }
    }
}

pub(crate) type Probe = Rc<dyn Fn(&Geo, &mut Option<Box<dyn Any>>) -> Option<Box<dyn FnOnce()>>>;
pub(crate) type Changed = Rc<dyn Fn(Option<&dyn AnyValue>) -> Option<Box<dyn FnOnce()>>>;

/// How many columns a grid has.
#[derive(Clone, Debug, PartialEq)]
pub enum Columns {
    /// As many as fit when each is at least this wide, and no wider than the second. They share the whole width.
    Adaptive { least: f64, most: f64 },
    /// So many, equally wide.
    Count(usize),
    Fixed(Rc<[f64]>),
}

#[derive(Clone)]
pub(crate) struct LazySpec { pub axis: Axis, pub gap: f64, pub align: Align, pub columns: Option<(Columns, f64)>, /// What an element takes before it was seen, where that is known.
    pub guess: Option<f64> }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Flex { pub min_w: Option<f64>, pub ideal_w: Option<f64>, pub max_w: Option<f64>, pub min_h: Option<f64>, pub ideal_h: Option<f64>, pub max_h: Option<f64>, pub align: Align }

#[derive(Clone)]
pub(crate) enum Kind {
    /// The window.
    Root,
    Empty,
    Text(Words),
    Picture { picture: Picture, show: Show, tint: bool, corners: Corners },
    Shape(ShapeSpec),
    Spacer(f64),
    Canvas(Rc<dyn Fn(&mut Painter, Size)>),
    Film(Corners),

    Stack { axis: Axis, gap: f64, align: Align },
    Depth(Align),
    Group,
    Fits(Option<Axis>),
    Custom(Rc<dyn Layout>),
    Lazy(LazySpec),
    Scroll(Rc<ScrollSpec>),
    View(Rc<dyn AnyView>),
    Geometry(Rc<dyn Fn(&Geo, &mut Cx) -> El>),

    Pad(Insets),
    Frame { w: Option<f64>, h: Option<f64>, align: Align },
    Flex(Flex),
    Fixed { w: bool, h: bool },
    Aspect { ratio: f64, fits: bool },
    Priority(f64),
    /// Where its upper edge or its first baseline counts as being, from its own height.
    Guide(V, Rc<dyn Fn(Size) -> f64>),
    Behind(Align),
    Before(Align),

    Opacity(f64),
    Offset(f64, f64),
    Scale { x: f64, y: f64, at: Unit },
    Turn { degrees: f64, at: Unit },
    Position(Point),
    Clip(Shape),
    Shadow { color: Color, radius: f64, x: f64, y: f64 },
    Blur(f64),
    Saturation(f64),
    Mask,
    Grouped,
    Depthwise(f64),
    Foreground(Fill),
    Effect(Rc<dyn Fn(&Geo) -> Look>),

    Text_(TextMod),
    Env(EnvSet),
    Disabled(bool),
    EnvFrom(Rc<dyn Fn(&crate::env::Env) -> EnvSet>),

    Anim { animation: Option<Animation>, value: Rc<dyn AnyValue> },
    /// Changes of what is directly around it move in this way. What is in the `Within` inside has nothing of it.
    AnimAround(Option<Animation>), Within,
    Transition(Transition),
    Matched(u64),
    Moving { values: Rc<[f64]>, make: Rc<dyn Fn(&[f64]) -> El> },

    Appear(Act), Gone(Act),
    Change { value: Rc<dyn AnyValue>, act: Changed, initially: bool },
    Task { value: Rc<dyn AnyValue>, make: Rc<dyn Fn() -> Work> },
    Probe(Probe),
    Placed(Placed),

    Hits(bool), HitShape(Shape),
    Tap { count: u32, act: Rc<dyn Fn(Point)> },
    Press(Rc<dyn Fn(bool)>, Act, PressSpec),
    Hold { after: f64, far: f64, act: Act, pressing: Option<Rc<dyn Fn(bool)>> },
    Drag(DragSpec, Rc<dyn Fn(Drag)>),
    /// Where the pointer is in it, and whether it just came or went.
    Hover(Rc<dyn Fn(Option<Point>, bool)>),
    Secondary(Rc<dyn Fn(Point)>),
    Wheel(Rc<dyn Fn(f64, f64, pplay_window::WheelPhase) -> bool>),
    /// Told of every wheel that turns over it, whoever takes it.
    WheelSeen(Act),
    Pinch(Rc<dyn Fn(f64)>),
    Shortcut(Shortcut, Act),
    Keys(Rc<dyn Fn(&KeyPress) -> bool>),
    Focus { wants: Option<bool>, tell: Option<Rc<dyn Fn(bool)>> },
    Field(Rc<Field>),
    Cursor(pplay_window::Cursor),
    Zone(pplay_window::Zone),
    Drop(Rc<dyn Fn(crate::input::Dropped) -> bool>),
    DragOut(Rc<dyn Fn() -> Option<(Rc<dyn Any>, El)>>),
    Name(Rc<str>),
    Says(Rc<Says>),
    /// While it is there, nothing outside of it gets the pointer or the keys.
    Barrier,
    /// What comes after the first one lies over the whole window, in front of everything.
    Portal,
}

impl Kind {
    /// Whether it is something around one element, which it would be nothing without.
    pub(crate) fn is_around(&self) -> bool {
        !matches!(self, Kind::Root | Kind::Empty | Kind::Text(_) | Kind::Picture { .. } | Kind::Shape(_) | Kind::Spacer(_) | Kind::Canvas(_) | Kind::Film(_) | Kind::Stack { .. } | Kind::Depth(_) | Kind::Group
            | Kind::Fits(_) | Kind::Custom(_) | Kind::Lazy(_) | Kind::Scroll(_) | Kind::View(_) | Kind::Geometry(_) | Kind::Moving { .. } | Kind::Field(_) | Kind::Barrier)
    }
    /// Whether what is around it gets another size from it than from what is in it.
    pub(crate) fn has_size(&self) -> bool {
        matches!(self, Kind::Pad(_) | Kind::Frame { .. } | Kind::Flex(_) | Kind::Fixed { .. } | Kind::Aspect { .. } | Kind::Position(_) | Kind::Behind(_) | Kind::Before(_) | Kind::Mask)
    }
    /// Whether another one of the same kind would leave everything where it is.
    pub(crate) fn lays_out_like(&self, other: &Kind) -> bool {
        match (self, other) {
            (Kind::Text(one), Kind::Text(two)) => one == two,
            (Kind::Picture { picture, show, .. }, Kind::Picture { picture: other, show: shown, .. }) => show == shown && picture.size() == other.size(),
            (Kind::Spacer(one), Kind::Spacer(two)) => one == two,
            (Kind::Stack { axis, gap, align }, Kind::Stack { axis: a, gap: b, align: c }) => axis == a && gap == b && align == c,
            (Kind::Depth(one), Kind::Depth(two)) | (Kind::Behind(one), Kind::Behind(two)) | (Kind::Before(one), Kind::Before(two)) => one == two,
            (Kind::Fits(one), Kind::Fits(two)) => one == two,
            (Kind::Custom(one), Kind::Custom(two)) => Rc::ptr_eq(one, two) || one.same(two.any()),
            (Kind::Scroll(one), Kind::Scroll(two)) => one == two,
            (Kind::Pad(one), Kind::Pad(two)) => one == two,
            (Kind::Frame { w, h, align }, Kind::Frame { w: a, h: b, align: c }) => w == a && h == b && align == c,
            (Kind::Flex(one), Kind::Flex(two)) => one == two,
            (Kind::Fixed { w, h }, Kind::Fixed { w: a, h: b }) => w == a && h == b,
            (Kind::Aspect { ratio, fits }, Kind::Aspect { ratio: a, fits: b }) => ratio == a && fits == b,
            (Kind::Priority(one), Kind::Priority(two)) => one == two,
            (Kind::Position(one), Kind::Position(two)) => one == two,
            (Kind::Guide(..), Kind::Guide(..)) | (Kind::Lazy(_), Kind::Lazy(_)) | (Kind::Field(_), Kind::Field(_)) => false,
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct PressSpec { pub repeats: bool, pub is_focusable: bool }

#[track_caller]
pub(crate) fn leaf(kind: Kind) -> El { El { key: Key::at(Location::caller()), kind, kids: Vec::new() } }
#[track_caller]
pub(crate) fn node(kind: Kind, kids: Vec<El>) -> El { El { key: Key::at(Location::caller()), kind, kids } }

/// Nothing at all. It takes no room, and none beside it.
#[track_caller]
pub fn empty() -> El { leaf(Kind::Empty) }

/// Swift's `Text(verbatim:)`. Words of the app's own go through `tr!` first.
#[track_caller]
pub fn text(words: impl Into<Words>) -> El { leaf(Kind::Text(words.into())) }

/// Below each other, from the middle. `.align(H::Leading)` puts them at the left.
#[track_caller]
pub fn vstack(gap: f64, kids: Vec<El>) -> El { node(Kind::Stack { axis: Axis::Down, gap, align: Align::CENTER }, kids) }
#[track_caller]
pub fn hstack(gap: f64, kids: Vec<El>) -> El { node(Kind::Stack { axis: Axis::Across, gap, align: Align::CENTER }, kids) }
/// On each other, the last one in front.
#[track_caller]
pub fn zstack(kids: Vec<El>) -> El { node(Kind::Depth(Align::CENTER), kids) }
/// A stack that can change its direction while it is there, Swift's `AnyLayout`.
#[track_caller]
pub fn stack(axis: Axis, gap: f64, align: impl Into<Align>, kids: Vec<El>) -> El { node(Kind::Stack { axis, gap, align: align.into() }, kids) }
/// Several elements as they are, for a body that gives more than one. They are laid out by what is around them.
#[track_caller]
pub fn group(kids: Vec<El>) -> El { node(Kind::Group, kids) }
/// Takes all the room that is left, and at least this much. SwiftUI's own least is 8.
#[track_caller]
pub fn spacer(least: f64) -> El { leaf(Kind::Spacer(least)) }
/// The first one that fits, Swift's `ViewThatFits(in:)`.
#[track_caller]
pub fn fits(axis: Option<Axis>, kids: Vec<El>) -> El { node(Kind::Fits(axis), kids) }
#[track_caller]
pub fn custom(layout: impl Layout, kids: Vec<El>) -> El { node(Kind::Custom(Rc::new(layout)), kids) }
/// Only what can be seen is there. The others are made when they come into sight.
#[track_caller]
pub fn lazy_vstack(gap: f64, kids: Vec<El>) -> El { node(Kind::Lazy(LazySpec { axis: Axis::Down, gap, align: Align::CENTER, columns: None, guess: None }), kids) }
#[track_caller]
pub fn lazy_hstack(gap: f64, kids: Vec<El>) -> El { node(Kind::Lazy(LazySpec { axis: Axis::Across, gap, align: Align::CENTER, columns: None, guess: None }), kids) }
#[track_caller]
pub fn lazy_vgrid(columns: Columns, across: f64, down: f64, kids: Vec<El>) -> El {
    node(Kind::Lazy(LazySpec { axis: Axis::Down, gap: down, align: Align::CENTER, columns: Some((columns, across)), guess: None }), kids)
}
/// A colour over all the room there is.
#[track_caller]
pub fn color(color: impl Into<Color>) -> El { leaf(Kind::Shape(ShapeSpec { shape: Shape::RECT, fill: Some(Fill::Solid(color.into())), line: None, trim: None })) }
/// A gradient over all the room there is.
#[track_caller]
pub fn fill(fill: impl Into<Fill>) -> El { leaf(Kind::Shape(ShapeSpec { shape: Shape::RECT, fill: Some(fill.into()), line: None, trim: None })) }
/// A picture as large as it is, with so many pixels for each point. `.stretched()`, `.scaled_to_fit()` and `.scaled_to_fill()` let it take another size.
#[track_caller]
pub fn image(picture: Picture, scale: f64) -> El { let tint = picture.is_shape; leaf(Kind::Picture { picture, show: Show::Own(scale), tint, corners: Corners::NONE }) }
/// Draws by itself.
#[track_caller]
pub fn canvas(draw: impl Fn(&mut Painter, Size) + 'static) -> El { leaf(Kind::Canvas(Rc::new(draw))) }
/// The film is seen here.
#[track_caller]
pub fn film() -> El { leaf(Kind::Film(Corners::NONE)) }
/// Takes all the room there is, and is built again when that changes. Swift's `GeometryReader`.
#[track_caller]
pub fn geometry(make: impl Fn(&Geo, &mut Cx) -> El + 'static) -> El { leaf(Kind::Geometry(Rc::new(make))) }
/// Built again at every step of an animation, with the numbers as they are then. Swift's `Animatable`.
#[track_caller]
pub fn moving(values: &[f64], make: impl Fn(&[f64]) -> El + 'static) -> El { leaf(Kind::Moving { values: values.into(), make: Rc::new(make) }) }

/// One element for each thing in a list, Swift's `ForEach(_, id:)`.
pub fn for_each<T, I: std::hash::Hash>(all: impl IntoIterator<Item = T>, id: impl Fn(&T) -> I, mut make: impl FnMut(T) -> El) -> Vec<El> {
    all.into_iter().map(|one| { let key = id(&one); make(one).id(key) }).collect()
}

/// The things that can stand in `els![…]`: an element, a view, `Some` or `None` of them, or a whole list.
pub trait IntoEls { #[track_caller] fn push_into(self, all: &mut Vec<El>, slot: usize); }

impl IntoEls for El { fn push_into(mut self, all: &mut Vec<El>, slot: usize) { self.key = self.key.in_slot(slot); all.push(self) } }
impl<V: View> IntoEls for V { #[track_caller] fn push_into(self, all: &mut Vec<El>, slot: usize) { self.el().push_into(all, slot) } }
impl<T: IntoEls> IntoEls for Option<T> { #[track_caller] fn push_into(self, all: &mut Vec<El>, slot: usize) { if let Some(one) = self { one.push_into(all, slot) } } }
impl<T: IntoEls> IntoEls for Vec<T> { #[track_caller] fn push_into(self, all: &mut Vec<El>, slot: usize) { for one in self { one.push_into(all, slot) } } }

/// The elements in a stack: `els![a, b.then(|| …), for_each(…)]`.
#[macro_export]
macro_rules! els {
    ($($one:expr),* $(,)?) => {{
        #[allow(unused_mut)] let mut all: Vec<$crate::El> = Vec::new();
        #[allow(unused_mut, unused_assignments)] let mut slot = 0usize;
        $( $crate::IntoEls::push_into($one, &mut all, slot); slot += 1; )*
        let _ = slot;
        all
    }};
}

impl<V: View> From<V> for El { #[track_caller] fn from(view: V) -> El { view.el() } }

impl El {
    #[track_caller]
    pub(crate) fn wrap(self, kind: Kind) -> El {
        let key = Key::at(Location::caller());
        // What belongs to a place among others goes along with it.
        let key = if self.key.is_id && matches!(kind, Kind::Transition(_) | Kind::Depthwise(_) | Kind::Priority(_)) { self.key } else { key };
        El { key, kind, kids: vec![self] }
    }
    #[track_caller]
    fn with(self, kind: Kind, other: El) -> El { El { key: Key::at(Location::caller()), kind, kids: vec![self, other] } }

    /// Another `id` is another element: what was there goes, with its state, and this one comes.
    pub fn id(mut self, id: impl std::hash::Hash) -> El { self.key = Key::id(id); self }

    /// Where the elements of a stack stand: `H` in a `vstack`, `V` in an `hstack`, an `Align` in a `zstack`.
    pub fn align(mut self, to: impl Into<Align>) -> El {
        let to = to.into();
        match &mut self.kind { Kind::Stack { align, .. } | Kind::Depth(align) => *align = to, Kind::Lazy(lazy) => lazy.align = to, _ => panic!("only stacks have an alignment; wrap this in .frame_max(…)") }
        self
    }
    /// What an element of a lazy stack takes before it was seen, so that the length is right from the start.
    pub fn guess(mut self, size: f64) -> El { if let Kind::Lazy(lazy) = &mut self.kind { lazy.guess = Some(size) } self }

    // MARK: Pictures

    /// Takes all the room there is, Swift's `.resizable()`.
    pub fn stretched(self) -> El { self.shown(Show::Stretch) }
    pub fn scaled_to_fit(self) -> El { self.shown(Show::Fit) }
    /// It covers all the room. What there is no room for is cut off at once, so it needs no `.clipped()`.
    pub fn scaled_to_fill(self) -> El { self.shown(Show::Fill(Unit::CENTER)) }
    /// - `anchor`: the part that stays.
    pub fn fills(self, anchor: Unit) -> El { self.shown(Show::Fill(anchor)) }
    fn shown(mut self, to: Show) -> El { if let Kind::Picture { show, .. } = &mut self.kind { *show = to } else { panic!("only a picture can be scaled this way; use .aspect_ratio(…)") } self }
    /// Round corners for a picture, cheaper than `.clip_shape(…)`.
    pub fn rounded(mut self, to: Corners) -> El { match &mut self.kind { Kind::Picture { corners, .. } | Kind::Film(corners) => *corners = to, _ => panic!("only a picture has corners of its own; use .clip_shape(…)") } self }
    /// Only the outline of a picture counts, and gets the colour around it, Swift's `.renderingMode(.template)`.
    pub fn template(mut self) -> El { if let Kind::Picture { tint, .. } = &mut self.kind { *tint = true } self }
    /// From one part of its outline to another, from 0 to 1. Only for a shape with a line on its edge.
    pub fn trim(mut self, from: f64, to: f64) -> El { if let Kind::Shape(shape) = &mut self.kind { shape.trim = Some((from, to)) } self }

    // MARK: Layout

    #[track_caller] pub fn padding(self, all: f64) -> El { self.wrap(Kind::Pad(Insets::all(all))) }
    #[track_caller] pub fn pad_x(self, by: f64) -> El { self.wrap(Kind::Pad(Insets::new(0.0, by, 0.0, by))) }
    #[track_caller] pub fn pad_y(self, by: f64) -> El { self.wrap(Kind::Pad(Insets::new(by, 0.0, by, 0.0))) }
    #[track_caller] pub fn pad_top(self, by: f64) -> El { self.wrap(Kind::Pad(Insets::new(by, 0.0, 0.0, 0.0))) }
    #[track_caller] pub fn pad_bottom(self, by: f64) -> El { self.wrap(Kind::Pad(Insets::new(0.0, 0.0, by, 0.0))) }
    #[track_caller] pub fn pad_leading(self, by: f64) -> El { self.wrap(Kind::Pad(Insets::new(0.0, by, 0.0, 0.0))) }
    #[track_caller] pub fn pad_trailing(self, by: f64) -> El { self.wrap(Kind::Pad(Insets::new(0.0, 0.0, 0.0, by))) }
    #[track_caller] pub fn insets(self, insets: Insets) -> El { self.wrap(Kind::Pad(insets)) }

    /// Exactly this large, in its middle. Swift's `.frame(width:height:)`.
    #[track_caller] pub fn frame(self, w: f64, h: f64) -> El { self.wrap(Kind::Frame { w: Some(w), h: Some(h), align: Align::CENTER }) }
    #[track_caller] pub fn frame_at(self, w: f64, h: f64, align: impl Into<Align>) -> El { self.wrap(Kind::Frame { w: Some(w), h: Some(h), align: align.into() }) }
    #[track_caller] pub fn width(self, w: f64) -> El { self.wrap(Kind::Frame { w: Some(w), h: None, align: Align::CENTER }) }
    #[track_caller] pub fn height(self, h: f64) -> El { self.wrap(Kind::Frame { w: None, h: Some(h), align: Align::CENTER }) }
    #[track_caller] pub fn width_at(self, w: f64, align: impl Into<Align>) -> El { self.wrap(Kind::Frame { w: Some(w), h: None, align: align.into() }) }
    #[track_caller] pub fn height_at(self, h: f64, align: impl Into<Align>) -> El { self.wrap(Kind::Frame { w: None, h: Some(h), align: align.into() }) }
    #[track_caller] pub fn frame_size(self, size: Size) -> El { self.frame(size.w, size.h) }
    /// Either of them can be `None`.
    #[track_caller] pub fn frame_opt(self, w: Option<f64>, h: Option<f64>, align: impl Into<Align>) -> El { self.wrap(Kind::Frame { w, h, align: align.into() }) }

    /// Swift's `.frame(minWidth:idealWidth:maxWidth:…)`: `el.flex(Flexible { max_w: Some(INF), ..flexible() })`, or one of the short forms below.
    #[track_caller] pub fn flex(self, to: Flexible) -> El {
        self.wrap(Kind::Flex(Flex { min_w: to.min_w, ideal_w: to.ideal_w, max_w: to.max_w, min_h: to.min_h, ideal_h: to.ideal_h, max_h: to.max_h, align: to.align }))
    }
    /// As wide as there is room for: `.frame(maxWidth: .infinity, alignment:)`.
    #[track_caller] pub fn fill_width(self, align: impl Into<Align>) -> El { self.flex(Flexible { max_w: Some(f64::INFINITY), align: align.into(), ..flexible() }) }
    #[track_caller] pub fn fill_height(self, align: impl Into<Align>) -> El { self.flex(Flexible { max_h: Some(f64::INFINITY), align: align.into(), ..flexible() }) }
    /// As large as there is room for: `.frame(maxWidth: .infinity, maxHeight: .infinity, alignment:)`.
    #[track_caller] pub fn fill_all(self, align: impl Into<Align>) -> El { self.flex(Flexible { max_w: Some(f64::INFINITY), max_h: Some(f64::INFINITY), align: align.into(), ..flexible() }) }
    #[track_caller] pub fn max_width(self, w: f64) -> El { self.flex(Flexible { max_w: Some(w), ..flexible() }) }
    #[track_caller] pub fn max_width_at(self, w: f64, align: impl Into<Align>) -> El { self.flex(Flexible { max_w: Some(w), align: align.into(), ..flexible() }) }
    #[track_caller] pub fn min_width(self, w: f64) -> El { self.flex(Flexible { min_w: Some(w), ..flexible() }) }
    #[track_caller] pub fn min_height(self, h: f64) -> El { self.flex(Flexible { min_h: Some(h), ..flexible() }) }
    #[track_caller] pub fn min_size(self, w: f64, h: f64) -> El { self.flex(Flexible { min_w: Some(w), min_h: Some(h), ..flexible() }) }

    /// Takes the size it would like, whatever there is room for.
    #[track_caller] pub fn fixed_size(self) -> El { self.wrap(Kind::Fixed { w: true, h: true }) }
    /// Swift's `.fixedSize(horizontal:vertical:)`.
    #[track_caller] pub fn fixed(self, w: bool, h: bool) -> El { self.wrap(Kind::Fixed { w, h }) }
    /// - `fits`: inside of the room, or else covering it.
    #[track_caller] pub fn aspect_ratio(self, ratio: f64, fits: bool) -> El { self.wrap(Kind::Aspect { ratio, fits }) }
    #[track_caller] pub fn layout_priority(self, priority: f64) -> El { self.wrap(Kind::Priority(priority)) }
    /// Swift's `.alignmentGuide(.top) { $0[.bottom] + 10 }`: where the edge that counts is, in a stack that lines up by it.
    #[track_caller] pub fn guide(self, of: V, at: impl Fn(Size) -> f64 + 'static) -> El { self.wrap(Kind::Guide(of, Rc::new(at))) }
    /// Behind this, and as large. Swift's `.background(alignment:)`.
    #[track_caller] pub fn background(self, other: impl Into<El>) -> El { let other = other.into(); self.with(Kind::Behind(Align::CENTER), other) }
    #[track_caller] pub fn background_at(self, align: impl Into<Align>, other: impl Into<El>) -> El { let other = other.into(); self.with(Kind::Behind(align.into()), other) }
    /// A colour or gradient in a shape behind this: `.background(color, in: shape)`.
    #[track_caller] pub fn back(self, fill: impl Into<Fill>, shape: Shape) -> El { let other = shape.fill(fill); self.with(Kind::Behind(Align::CENTER), other) }
    /// In front of this, and as large.
    #[track_caller] pub fn overlay(self, other: impl Into<El>) -> El { let other = other.into(); self.with(Kind::Before(Align::CENTER), other) }
    #[track_caller] pub fn overlay_at(self, align: impl Into<Align>, other: impl Into<El>) -> El { let other = other.into(); self.with(Kind::Before(align.into()), other) }

    // MARK: How it is drawn

    #[track_caller] pub fn opacity(self, opacity: f64) -> El { self.wrap(Kind::Opacity(opacity)) }
    #[track_caller] pub fn hidden(self) -> El { self.wrap(Kind::Opacity(0.0)) }
    #[track_caller] pub fn offset(self, x: f64, y: f64) -> El { self.wrap(Kind::Offset(x, y)) }
    #[track_caller] pub fn scale(self, by: f64) -> El { self.wrap(Kind::Scale { x: by, y: by, at: Unit::CENTER }) }
    #[track_caller] pub fn scale_at(self, by: f64, at: Unit) -> El { self.wrap(Kind::Scale { x: by, y: by, at }) }
    #[track_caller] pub fn scale_xy(self, x: f64, y: f64, at: Unit) -> El { self.wrap(Kind::Scale { x, y, at }) }
    #[track_caller] pub fn rotation(self, degrees: f64) -> El { self.wrap(Kind::Turn { degrees, at: Unit::CENTER }) }
    #[track_caller] pub fn rotation_at(self, degrees: f64, at: Unit) -> El { self.wrap(Kind::Turn { degrees, at }) }
    /// Takes all the room, and puts its middle here.
    #[track_caller] pub fn position(self, x: f64, y: f64) -> El { self.wrap(Kind::Position(pplay_draw::point(x, y))) }
    #[track_caller] pub fn clip_shape(self, shape: Shape) -> El { self.wrap(Kind::Clip(shape)) }
    #[track_caller] pub fn clipped(self) -> El { self.wrap(Kind::Clip(Shape::RECT)) }
    /// Swift's `.shadow(color:radius:x:y:)`.
    #[track_caller] pub fn shadow(self, color: Color, radius: f64, x: f64, y: f64) -> El { self.wrap(Kind::Shadow { color, radius, x, y }) }
    #[track_caller] pub fn blur(self, radius: f64) -> El { self.wrap(Kind::Blur(radius)) }
    #[track_caller] pub fn saturation(self, by: f64) -> El { self.wrap(Kind::Saturation(by)) }
    /// Seen only where the other one is.
    #[track_caller] pub fn mask(self, other: impl Into<El>) -> El { let other = other.into(); self.with(Kind::Mask, other) }
    /// Drawn as one picture before anything is done to it, Swift's `.compositingGroup()`.
    #[track_caller] pub fn grouped(self) -> El { self.wrap(Kind::Grouped) }
    #[track_caller] pub fn z_index(self, z: f64) -> El { self.wrap(Kind::Depthwise(z)) }
    /// The colour of text, icons and shapes in it that have none of their own. Swift's `.foregroundStyle`.
    #[track_caller] pub fn fg(self, fill: impl Into<Fill>) -> El { self.wrap(Kind::Foreground(fill.into())) }
    /// Changes how the finished picture of it is put on the screen, after where it is. Swift's `.visualEffect`.
    #[track_caller] pub fn visual_effect(self, look: impl Fn(&Geo) -> Look + 'static) -> El { self.wrap(Kind::Effect(Rc::new(look))) }

    // MARK: Text in it

    #[track_caller] pub fn font(self, font: Font) -> El { self.wrap(Kind::Text_(TextMod::Font(font))) }
    #[track_caller] pub fn tracking(self, by: f64) -> El { self.wrap(Kind::Text_(TextMod::Tracking(by))) }
    #[track_caller] pub fn monospaced_digit(self) -> El { self.wrap(Kind::Text_(TextMod::EvenDigits)) }
    #[track_caller] pub fn italic(self) -> El { self.wrap(Kind::Text_(TextMod::Italic)) }
    #[track_caller] pub fn line_limit(self, lines: usize) -> El { self.wrap(Kind::Text_(TextMod::Lines(Some(lines), false))) }
    #[track_caller] pub fn line_limit_opt(self, lines: Option<usize>) -> El { self.wrap(Kind::Text_(TextMod::Lines(lines, false))) }
    /// It has the room of that many lines also with fewer, Swift's `reservesSpace: true`.
    #[track_caller] pub fn line_room(self, lines: usize) -> El { self.wrap(Kind::Text_(TextMod::Lines(Some(lines), true))) }
    #[track_caller] pub fn minimum_scale_factor(self, scale: f64) -> El { self.wrap(Kind::Text_(TextMod::LeastScale(scale))) }
    #[track_caller] pub fn line_spacing(self, gap: f64) -> El { self.wrap(Kind::Text_(TextMod::Gap(gap))) }
    #[track_caller] pub fn text_align(self, to: H) -> El { self.wrap(Kind::Text_(TextMod::Align(to))) }
    #[track_caller] pub fn truncation(self, cut: Cut) -> El { self.wrap(Kind::Text_(TextMod::Cut(cut))) }
    #[track_caller] pub fn uppercase(self, is_wanted: bool) -> El { self.wrap(Kind::Text_(TextMod::Capitals(is_wanted))) }
    /// The same with what was handed down, such as the theme's font. Cheaper than a view of its own for each text.
    #[track_caller] pub fn text_from(self, change: impl Fn(&Env, &mut Setting) + 'static) -> El { self.wrap(Kind::Text_(TextMod::From(Rc::new(change)))) }
    #[track_caller] pub fn text_setting(self, change: impl Fn(&mut Setting) + 'static) -> El { self.wrap(Kind::Text_(TextMod::With(Rc::new(change)))) }

    // MARK: What is handed down

    #[track_caller] pub fn env<T: PartialEq + 'static>(self, key: &'static EnvKey<T>, value: T) -> El { self.wrap(Kind::Env(EnvSet::new(key, value))) }
    /// After what it is around this. Swift's `.transformEnvironment`.
    #[track_caller] pub fn env_from<T: PartialEq + 'static>(self, key: &'static EnvKey<T>, change: impl Fn(&T) -> T + 'static) -> El {
        self.wrap(Kind::EnvFrom(Rc::new(move |env| EnvSet::new(key, change(&env.get(key))))))
    }
    #[track_caller] pub fn disabled(self, is_disabled: bool) -> El { self.wrap(Kind::Disabled(is_disabled)) }

    // MARK: Movement

    /// What changes in it together with this value moves there. `None` for a change at once.
    #[track_caller] pub fn animation<T: PartialEq + 'static>(self, animation: impl Into<Option<Animation>>, value: T) -> El { self.wrap(Kind::Anim { animation: animation.into(), value: Rc::new(value) }) }
    /// Swift's `.animation(_:body:)`: only what `around` puts around this moves, and nothing in it.
    #[track_caller] pub fn animation_of(self, animation: impl Into<Option<Animation>>, around: impl FnOnce(El) -> El) -> El { around(self.wrap(Kind::Within)).wrap(Kind::AnimAround(animation.into())) }
    /// Nothing in it moves, whatever moves around it. Swift's `.transaction { $0.animation = nil }`.
    #[track_caller] pub fn still(self) -> El { self.wrap(Kind::AnimAround(None)) }
    #[track_caller] pub fn transition(self, transition: Transition) -> El { self.wrap(Kind::Transition(transition)) }
    /// When one with this name goes and another comes in the same moment, the new one comes from the place of the old. Swift's `.matchedGeometryEffect`.
    #[track_caller] pub fn matched(self, name: impl std::hash::Hash) -> El { self.wrap(Kind::Matched(Key::id(name).place)) }

    // MARK: Its life

    #[track_caller] pub fn on_appear(self, act: impl Fn() + 'static) -> El { self.wrap(Kind::Appear(Rc::new(act))) }
    #[track_caller] pub fn on_disappear(self, act: impl Fn() + 'static) -> El { self.wrap(Kind::Gone(Rc::new(act))) }
    /// After the value changed: `act(&old, &new)`.
    #[track_caller] pub fn on_change<T: PartialEq + Clone + 'static>(self, value: T, act: impl Fn(&T, &T) + 'static) -> El { self.changes(value, false, act) }
    /// Also when it appears, then with the same value twice. Swift's `initial: true`.
    #[track_caller] pub fn on_change_initial<T: PartialEq + Clone + 'static>(self, value: T, act: impl Fn(&T, &T) + 'static) -> El { self.changes(value, true, act) }
    #[track_caller] fn changes<T: PartialEq + Clone + 'static>(self, value: T, initially: bool, act: impl Fn(&T, &T) + 'static) -> El {
        let (new, act) = (value.clone(), Rc::new(act));
        let changed: Changed = Rc::new(move |old| {
            let old = match old { Some(old) => old.any().downcast_ref::<T>()?.clone(), None => new.clone() };
            let (new, act) = (new.clone(), act.clone());
            Some(Box::new(move || act(&old, &new)))
        });
        self.wrap(Kind::Change { value: Rc::new(value), act: changed, initially })
    }
    /// Goes on while this is there, from its coming. Swift's `.task { }`.
    #[track_caller] pub fn task<F: Future<Output = ()> + 'static>(self, work: impl Fn() -> F + 'static) -> El { self.task_id((), work) }
    /// Begins again when the value changes, and the one before ends. Swift's `.task(id:)`.
    #[track_caller] pub fn task_id<T: PartialEq + 'static, F: Future<Output = ()> + 'static>(self, value: T, work: impl Fn() -> F + 'static) -> El {
        self.wrap(Kind::Task { value: Rc::new(value), make: Rc::new(move || Box::pin(work()) as Work) })
    }
    /// Looks at where it is after every layout and every step of scrolling, and tells when what it finds is another value. Swift's
    /// `.onGeometryChange(for:of:action:)`. It also tells the first one.
    #[track_caller] pub fn on_geometry_change<T: PartialEq + 'static>(self, look: impl Fn(&Geo) -> T + 'static, act: impl Fn(&T) + 'static) -> El {
        let act = Rc::new(act);
        self.wrap(Kind::Probe(Rc::new(move |geo, last| {
            let now = look(geo);
            if last.as_ref().and_then(|last| last.downcast_ref::<Rc<T>>()).is_some_and(|last| **last == now) { return None }
            // The value is kept for the next time and handed to the action, without asking that it can be copied.
            let now = Rc::new(now);
            *last = Some(Box::new(now.clone()));
            let act = act.clone();
            Some(Box::new(move || act(&now)))
        })))
    }
    /// A handle that says at any time where this is.
    #[track_caller] pub fn placed(self, place: &Placed) -> El { self.wrap(Kind::Placed(place.clone())) }

    // MARK: The pointer and the keys

    #[track_caller] pub fn allows_hit_testing(self, allows: bool) -> El { self.wrap(Kind::Hits(allows)) }
    /// The pointer finds it anywhere in this shape, not only where something is drawn.
    #[track_caller] pub fn content_shape(self, shape: Shape) -> El { self.wrap(Kind::HitShape(shape)) }
    #[track_caller] pub fn on_tap(self, act: impl Fn() + 'static) -> El { self.wrap(Kind::Tap { count: 1, act: Rc::new(move |_| act()) }) }
    /// - `act` gets where in this it was tapped.
    #[track_caller] pub fn on_tap_at(self, count: u32, act: impl Fn(Point) + 'static) -> El { self.wrap(Kind::Tap { count, act: Rc::new(act) }) }
    /// Held down for so many seconds without moving further than `far`.
    #[track_caller] pub fn on_hold(self, after: f64, far: f64, act: impl Fn() + 'static) -> El { self.wrap(Kind::Hold { after, far, act: Rc::new(act), pressing: None }) }
    #[track_caller] pub fn on_hold_pressing(self, after: f64, far: f64, act: impl Fn() + 'static, pressing: impl Fn(bool) + 'static) -> El {
        self.wrap(Kind::Hold { after, far, act: Rc::new(act), pressing: Some(Rc::new(pressing)) })
    }
    /// Swift's `DragGesture`. It is told of every step, and of the end.
    #[track_caller] pub fn on_drag(self, spec: DragSpec, act: impl Fn(Drag) + 'static) -> El { self.wrap(Kind::Drag(spec, Rc::new(act))) }
    #[track_caller] pub fn on_hover(self, act: impl Fn(bool) + 'static) -> El { self.wrap(Kind::Hover(Rc::new(move |at, is_change| if is_change { act(at.is_some()) }))) }
    /// Where the pointer is in this, at every step, and `None` when it leaves. Swift's `.onContinuousHover`.
    #[track_caller] pub fn on_hover_at(self, act: impl Fn(Option<Point>) + 'static) -> El { self.wrap(Kind::Hover(Rc::new(move |at, _| act(at)))) }
    /// The right button, or a finger that is held.
    #[track_caller] pub fn on_secondary(self, act: impl Fn(Point) + 'static) -> El { self.wrap(Kind::Secondary(Rc::new(act))) }
    /// A wheel or two fingers over this. Answers whether it took them; otherwise the page moves.
    #[track_caller] pub fn on_wheel(self, act: impl Fn(f64, f64, pplay_window::WheelPhase) -> bool + 'static) -> El { self.wrap(Kind::Wheel(Rc::new(act))) }
    /// Told whenever a wheel or two fingers begin to move something in this, whoever takes it.
    #[track_caller] pub fn on_wheel_seen(self, act: impl Fn() + 'static) -> El { self.wrap(Kind::WheelSeen(Rc::new(act))) }
    #[track_caller] pub fn on_pinch(self, act: impl Fn(f64) + 'static) -> El { self.wrap(Kind::Pinch(Rc::new(act))) }
    /// Anywhere in the window, as long as this is there and not disabled. Swift's `.keyboardShortcut` on a button goes through `Button::shortcut`.
    #[track_caller] pub fn on_shortcut(self, shortcut: Shortcut, act: impl Fn() + 'static) -> El { self.wrap(Kind::Shortcut(shortcut, Rc::new(act))) }
    /// Keys while this, or something in it, has the focus. Answers whether it took them.
    #[track_caller] pub fn on_key(self, act: impl Fn(&KeyPress) -> bool + 'static) -> El { self.wrap(Kind::Keys(Rc::new(act))) }
    /// Can have the keys. Swift's `.focusable()`.
    #[track_caller] pub fn focusable(self) -> El { self.wrap(Kind::Focus { wants: None, tell: None }) }
    /// Swift's `.focused($isFocused)`.
    #[track_caller] pub fn focused(self, is: pplay_base::Bind<bool>) -> El { let wants = is.get(); self.wrap(Kind::Focus { wants: Some(wants), tell: Some(Rc::new(move |has| if is.get() != has { is.set(has) })) }) }
    #[track_caller] pub fn cursor(self, cursor: pplay_window::Cursor) -> El { self.wrap(Kind::Cursor(cursor)) }
    /// Over the whole window while there is one, and in front of everything in it. It gets what is handed down here, and its changes move as
    /// those here do. Sheets, menus and dialogs are made of it.
    #[track_caller] pub fn over_window(self, other: Option<El>) -> El { let key = Key::at(Location::caller()); let mut kids = vec![self]; kids.extend(other); El { key, kind: Kind::Portal, kids } }
    /// Nothing outside of this gets the pointer or the keys while it is there, for a dialog.
    #[track_caller] pub fn barrier(self) -> El { self.wrap(Kind::Barrier) }
    /// A part of the window's frame: dragging it moves the window.
    #[track_caller] pub fn window_zone(self, zone: pplay_window::Zone) -> El { self.wrap(Kind::Zone(zone)) }
    /// Files and things of the app that are dragged over it. Answers whether they are taken.
    #[track_caller] pub fn on_drop(self, act: impl Fn(crate::input::Dropped) -> bool + 'static) -> El { self.wrap(Kind::Drop(Rc::new(act))) }
    /// It can be dragged away: what it stands for, and what is seen under the pointer meanwhile.
    #[track_caller] pub fn draggable<T: 'static>(self, make: impl Fn() -> Option<(T, El)> + 'static) -> El { self.wrap(Kind::DragOut(Rc::new(move || make().map(|(what, look)| (Rc::new(what) as Rc<dyn Any>, look))))) }

    // MARK: What it is called

    /// By which tests, `scroll_to` and the tools find it.
    #[track_caller] pub fn name(self, name: impl Into<Rc<str>>) -> El { self.wrap(Kind::Name(name.into())) }
    /// For those who hear the screen. See [`Says`].
    #[track_caller] pub fn says(self, says: Says) -> El { self.wrap(Kind::Says(Rc::new(says))) }
    #[track_caller] pub fn accessibility_label(self, label: impl Into<Rc<str>>) -> El { self.says(Says { label: Some(label.into()), ..Says::default() }) }
    #[track_caller] pub fn accessibility_value(self, value: impl Into<Rc<str>>) -> El { self.says(Says { value: Some(value.into()), ..Says::default() }) }
    #[track_caller] pub fn accessibility_hint(self, hint: impl Into<Rc<str>>) -> El { self.says(Says { hint: Some(hint.into()), ..Says::default() }) }
    #[track_caller] pub fn accessibility_hidden(self, is_hidden: bool) -> El { self.says(Says { is_hidden, ..Says::default() }) }

    /// Something around it only when it is wanted. The element is another one then.
    pub fn when(self, is_wanted: bool, around: impl FnOnce(El) -> El) -> El { if is_wanted { around(self) } else { self } }
}

/// The measures of a flexible frame. See [`El::flex`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flexible { pub min_w: Option<f64>, pub ideal_w: Option<f64>, pub max_w: Option<f64>, pub min_h: Option<f64>, pub ideal_h: Option<f64>, pub max_h: Option<f64>, pub align: Align }
pub const fn flexible() -> Flexible { Flexible { min_w: None, ideal_w: None, max_w: None, min_h: None, ideal_h: None, max_h: None, align: Align::CENTER } }
