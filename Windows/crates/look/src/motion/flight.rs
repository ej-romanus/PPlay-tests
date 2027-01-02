//! The way of a poster into the library.

use pplay_ui::{El, Point, Rect, Size, moving, point, rect};

/// The way of a poster into the library: a short arc, on which it gets as small as the icon there. Apart from the view, so that it can be tested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightArc {
    /// The middles of where it starts and where it ends.
    pub from: Point,
    pub to: Point,
    /// Its size at the end, 1 being that at the start.
    pub last: f64,
    /// The arc bends towards this.
    bend: Point,
}

impl FlightArc {
    pub fn new(start: Rect, end: Rect) -> FlightArc {
        let (from, to) = (start.mid(), end.mid());
        // Down to a bar it goes up a little first, as if it was thrown. Up to the bar it turns towards it early.
        let (across, down) = (to.x - from.x, to.y - from.y);
        let rise = (across.hypot(down) * 0.2).min(80.0);
        FlightArc { from, to, last: (26.0 / start.h.max(1.0)).min(1.0), bend: point(from.x + across * 0.45, if down < 0.0 { to.y } else { from.y - rise }) }
    }

    /// - `part`: of the way, from 0 to 1.
    pub fn middle(&self, part: f64) -> Point {
        let between = |first: f64, bend: f64, last: f64| { let (start, end) = (first + (bend - first) * part, bend + (last - bend) * part); start + (end - start) * part };
        point(between(self.from.x, self.bend.x, self.to.x), between(self.from.y, self.bend.y, self.to.y))
    }
    pub fn scale(&self, part: f64) -> f64 { 1.0 + (self.last - 1.0) * part }
    /// It goes into the icon rather than onto it.
    pub fn opacity(&self, part: f64) -> f64 { if part < 0.8 { 1.0 } else { (1.0 - (part - 0.8) * 4.0).max(0.0) } }

    /// The poster as it starts, in the middle of a picture that can be much larger and partly out of sight.
    pub fn start(area: Rect, poster: Size, window: Rect) -> Rect {
        let (left, top, right, bottom) = (area.x.max(window.x), area.y.max(window.y), area.max_x().min(window.max_x()), area.max_y().min(window.max_y()));
        let around = if right > left && bottom > top { rect(left, top, right - left, bottom - top) } else { area };
        let height = poster.h.min(around.h).max(1.0);
        let width = height * poster.w / poster.h.max(1.0);
        rect(around.mid_x() - width / 2.0, around.mid_y() - height / 2.0, width, height)
    }
}

/// Something on such a way, over the whole window.
/// - `part`: of the way. It moves there with the animation around the change.
#[track_caller]
pub fn along_arc(part: f64, arc: FlightArc, flying: El) -> El {
    moving(&[part], move |now| { let (part, at) = (now[0], arc.middle(now[0])); flying.clone().scale(arc.scale(part)).opacity(arc.opacity(part)).position(at.x, at.y) })
}
