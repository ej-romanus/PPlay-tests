//! Where on the screen which dots of the film go.

use pplay_reel::{ChromaPlace, Layout};

/// A part of a picture or of the screen, in dots.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Part { pub x: f64, pub y: f64, pub wide: f64, pub high: f64 }
impl Part {
    pub const fn new(x: f64, y: f64, wide: f64, high: f64) -> Part { Part { x, y, wide, high } }
    /// On whole dots of the screen. Half a dot aside each would be a mix of two, which makes the whole film softer.
    pub fn on_dots(self) -> Part { Part { x: self.x.round(), y: self.y.round(), wide: self.wide.round().max(1.0), high: self.high.round().max(1.0) } }
    /// Around its own middle.
    pub fn larger(self, by: f64) -> Part { Part { x: self.x - self.wide * (by - 1.0) / 2.0, y: self.y - self.high * (by - 1.0) / 2.0, wide: self.wide * by, high: self.high * by } }
    /// The largest place for something of that shape within this one.
    pub fn fitting(self, wide: f64, high: f64) -> Part {
        if wide <= 0.0 || high <= 0.0 || self.wide <= 0.0 || self.high <= 0.0 { return self }
        let by = (self.wide / wide).min(self.high / high);
        let (w, h) = (wide * by, high * by);
        Part { x: self.x + (self.wide - w) / 2.0, y: self.y + (self.high - h) / 2.0, wide: w, high: h }
    }
}

/// Where the film goes on the screen, as the viewer wants it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placing {
    /// Where it may be, in the screen's dots.
    pub area: Part,
    /// How wide it is for its height, or as the film says.
    pub shape: Option<f64>,
    /// It fills all of that, and goes beyond it where it has another shape.
    pub fills: bool,
    /// How many times as large, and how far it is moved from the middle then, in the screen's dots.
    pub zoom: f64, pub moved: (f64, f64),
}
impl Placing {
    pub fn whole(size: (u32, u32)) -> Placing { Placing { area: Part::new(0.0, 0.0, f64::from(size.0), f64::from(size.1)), shape: None, fills: false, zoom: 1.0, moved: (0.0, 0.0) } }
    /// For a film of so many dots, each so wide for its height, which may lie on its side.
    pub fn of(&self, (wide, high): (u32, u32), dot: f64, turn: Turn) -> Part {
        let dot = if dot.is_finite() && dot > 0.01 && dot < 100.0 { dot } else { 1.0 };
        let (wide, high) = (f64::from(wide.max(1)) * dot, f64::from(high.max(1)));
        let own = if turn.is_on_side() { high / wide } else { wide / high };
        let ratio = self.shape.filter(|shape| shape.is_finite() && *shape > 0.0).unwrap_or(own);
        let mut place = self.area.fitting(ratio, 1.0);
        if self.fills {
            let by = (self.area.wide / place.wide.max(1e-9)).max(self.area.high / place.high.max(1e-9));
            place = place.larger(by);
        }
        let zoom = if self.zoom.is_finite() { self.zoom.clamp(0.05, 32.0) } else { 1.0 };
        let place = place.larger(zoom);
        Part { x: place.x + self.moved.0, y: place.y + self.moved.1, ..place }
    }
}

/// How a picture that lies on its side or is a mirror image gets from the screen's dots to its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Turn { pub turns: u8, pub is_mirrored: bool }
impl Turn {
    pub fn is_on_side(self) -> bool { self.turns % 2 == 1 }
    /// From a place in what is seen, which is so large, to one in the film. Both are middles of dots, counted from half a dot.
    pub fn back(self, (x, y): (f64, f64), (wide, high): (f64, f64)) -> (f64, f64) {
        // Turned to the right, the film's left edge is at the top.
        let (x, y) = match self.turns % 4 { 0 => (x, y), 1 => (y, wide - x), 2 => (wide - x, high - y), _ => (high - y, x) };
        let across = if self.is_on_side() { high } else { wide };
        (if self.is_mirrored { across - x } else { x }, y)
    }
}

/// One direction of the film: how many dots of it, how many of the screen's, how far those are apart, and where the first one is.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Way { pub from: u32, pub length: u32, pub count: u32, pub step: f64, pub begin: f64 }

/// What is drawn. Only what can be seen of the film is worked on, however far it is zoomed.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Place {
    /// On the screen: x, y, wide and high.
    pub seen: [u32; 4],
    /// From a dot of `seen` to one of the sized film: across by x and y, down by x and y, and what both are at the first dot.
    pub turn: [f32; 4], pub shift: [f32; 2],
    pub across: Way, pub down: Way,
}

impl Place {
    /// `crop` is what of the film's picture is shown, in whole dots, and `place` where all of that goes on the screen.
    /// `None` if nothing of it can be seen.
    pub fn new(crop: [u32; 4], place: Part, screen: (u32, u32), turn: Turn) -> Option<Place> {
        let place = place.on_dots();
        let (left, top) = (place.x.max(0.0), place.y.max(0.0));
        let (right, bottom) = ((place.x + place.wide).min(f64::from(screen.0)), (place.y + place.high).min(f64::from(screen.1)));
        if right <= left || bottom <= top || crop[2] == 0 || crop[3] == 0 { return None }
        let (wide, high) = if turn.is_on_side() { (place.high, place.wide) } else { (place.wide, place.high) };
        let whole = (place.wide, place.high);
        // The first dot, the one beside it and the one below say how the film lies.
        let (x, y) = (left - place.x + 0.5, top - place.y + 0.5);
        let (first, beside, below) = (turn.back((x, y), whole), turn.back((x + 1.0, y), whole), turn.back((x, y + 1.0), whole));
        let last = turn.back((right - place.x - 0.5, bottom - place.y - 0.5), whole);
        let (low_x, low_y) = (first.0.min(last.0) - 0.5, first.1.min(last.1) - 0.5);
        let count = ((first.0 - last.0).abs().round() as u32 + 1, (first.1 - last.1).abs().round() as u32 + 1);
        let way = |from: u32, length: u32, size: f64, low: f64, count: u32| {
            let step = f64::from(length) / size;
            Way { from, length, count, step, begin: (low + 0.5) * step - 0.5 }
        };
        Some(Place {
            seen: [left as u32, top as u32, (right - left) as u32, (bottom - top) as u32],
            turn: [(beside.0 - first.0) as f32, (below.0 - first.0) as f32, (beside.1 - first.1) as f32, (below.1 - first.1) as f32],
            shift: [(first.0 - 0.5 - low_x) as f32, (first.1 - 0.5 - low_y) as f32],
            across: way(crop[0], crop[2], wide, low_x, count.0),
            down: way(crop[1], crop[3], high, low_y, count.1),
        })
    }
}

impl Place {
    /// What of it matters for work that is done before the film gets its size.
    #[cfg(windows)]
    pub fn for_work(&self, kept: crate::files::Kept) -> Place {
        let large = |way: &Way| Way { step: way.step, ..Way::default() };
        match kept { crate::files::Kept::There => Place { across: self.across, down: self.down, ..Place::default() }, _ => Place { across: large(&self.across), down: large(&self.down), ..Place::default() } }
    }
    /// It was made for this one.
    pub fn is_for(&self, place: &Place) -> bool {
        (self.across.step, self.down.step) == (place.across.step, place.down.step) && (self.across.count == 0 || (self.across, self.down) == (place.across, place.down))
    }
}

impl Way {
    pub fn is_same(&self) -> bool { (self.step - 1.0).abs() < 1e-9 && (self.begin - self.begin.round()).abs() < 1e-4 }
    /// The same dots in another picture of the film, whose own lie elsewhere. Counted from that one's first dot.
    pub fn on(&self, grid: Grid) -> Way {
        let from = (f64::from(self.from) * grid.scale).floor();
        let end = (f64::from(self.from + self.length) * grid.scale).ceil().max(from + 1.0);
        Way { from: from as u32, length: (end - from) as u32, count: self.count, step: self.step * grid.scale, begin: (f64::from(self.from) + self.begin) * grid.scale + grid.shift - from }
    }
}

/// Where the dots of a picture are, for those of the film's light: a place there times `scale`, and `shift` more.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid { pub scale: f64, pub shift: f64 }
impl Grid {
    pub const SAME: Grid = Grid { scale: 1.0, shift: 0.0 };
    /// For one that is so many times as large, and covers the same.
    pub fn larger(times: f64) -> Grid { Grid { scale: times, shift: (times - 1.0) / 2.0 } }
    /// Of a picture that had so many dots and now has others, and still covers the same.
    pub fn resized(self, from: u32, to: u32) -> Grid {
        let by = f64::from(to) / f64::from(from.max(1));
        Grid { scale: self.scale * by, shift: (self.shift + 0.5) * by - 0.5 }
    }
    pub fn of_colour(layout: Layout, place: ChromaPlace) -> [Grid; 2] {
        let (across, down) = aside(layout, place);
        [Grid { scale: 1.0 / f64::from(1u32 << layout.smaller.0), shift: -across }, Grid { scale: 1.0 / f64::from(1u32 << layout.smaller.1), shift: -down }]
    }
}

/// How far the first colour lies from the middle of the first light, in dots of colour.
pub fn aside(layout: Layout, place: ChromaPlace) -> (f64, f64) {
    let across = if layout.smaller.0 == 0 { 0.0 } else { match place { ChromaPlace::Left | ChromaPlace::TopLeft | ChromaPlace::BottomLeft => 0.0, _ => 0.25 } };
    let down = if layout.smaller.1 == 0 { 0.0 } else { match place { ChromaPlace::TopLeft | ChromaPlace::Top => 0.0, ChromaPlace::BottomLeft | ChromaPlace::Bottom => 0.5, _ => 0.25 } };
    (across, down)
}
