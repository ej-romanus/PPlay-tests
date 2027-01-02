//! All of a title's artwork, of which its page only has room for a part.

use pplay_draw::{Point, Rect, Size, rect};

/// How all of a title's artwork goes away again, and how dark the page is meanwhile.
pub struct WholeArtwork;

impl WholeArtwork {
    /// How far it is pulled, from 0 to 1, for what goes along with it.
    pub fn part(far: f64) -> f64 { (far / 300.0).min(1.0) }

    /// How dark the page is.
    /// - `is_answering`: the page goes darker at once, as the picture can take a while.
    pub fn dark(is_open: bool, is_answering: bool, far: f64) -> f64 {
        let whole = if is_open { 1.0 } else if is_answering { 0.45 } else { 0.0 };
        whole * (1.0 - 0.8 * WholeArtwork::part(far))
    }

    /// It gets smaller around its own middle.
    pub fn scale(far: f64) -> f64 { 1.0 - 0.25 * WholeArtwork::part(far) }

    /// Whoever lets go of it means to be rid of it.
    /// - `goes_on`: how far the finger would still have gone.
    pub fn is_thrown(is_open: bool, far: f64, goes_on: f64) -> bool { !is_open || far > 110.0 || goes_on > 250.0 }
}

/// What is seen of a picture, and where all of it would be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unrolled { pub seen: Rect, pub all: Rect }

/// The way from a part of a picture to all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unroll { pub from: Unrolled, pub to: Rect }

fn between(a: Rect, b: Rect, part: f64) -> Rect {
    let way = |a: f64, b: f64| a + (b - a) * part;
    rect(way(a.x, b.x), way(a.y, b.y), way(a.w, b.w), way(a.h, b.h))
}

fn moved(area: Rect, by: Point) -> Rect { rect(area.x + by.x, area.y + by.y, area.w, area.h) }

impl Unroll {
    /// - `part`: where the part is.
    /// - `anchor`: of the part, as `Cut::anchor_of` has it.
    pub fn new(picture: Size, part: Rect, anchor: Point, room: Rect) -> Unroll {
        let fill = (part.w / picture.w).max(part.h / picture.h);
        let (width, height) = (picture.w * fill, picture.h * fill);
        let all = rect(part.x + (part.w - width) * anchor.x, part.y + (part.h - height) * anchor.y, width, height);
        Unroll { from: Unrolled { seen: part, all }, to: Unroll::target(picture, part, room) }
    }

    /// Below the part's own upper edge when there is room, so that all of it only comes out from under the page. Or else as large as it goes.
    pub fn target(picture: Size, part: Rect, room: Rect) -> Rect {
        let (high, top) = (part.w * picture.h / picture.w, part.y.max(room.y));
        if part.x >= room.x && part.x + part.w <= room.x + room.w && high >= part.h && top + high <= room.y + room.h { return rect(part.x, top, part.w, high) }
        let fit = (room.w / picture.w).min(room.h / picture.h);
        let (width, height) = (picture.w * fit, picture.h * fit);
        rect(room.x + (room.w - width) / 2.0, room.y + (room.h - height) / 2.0, width, height)
    }

    pub fn moved(&self, step: Point) -> Unroll {
        Unroll { from: Unrolled { seen: moved(self.from.seen, step), all: moved(self.from.all, step) }, to: moved(self.to, step) }
    }

    pub fn at(&self, part: f64) -> Unrolled { Unrolled { seen: between(self.from.seen, self.to, part), all: between(self.from.all, self.to, part) } }
}
