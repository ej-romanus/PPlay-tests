//! What darkens the film behind the controls. The engine draws it, so that it lies between the film and its subtitles.

use crate::look::Stop;
use crate::player::controls::SubtitleArea;
use pplay_draw::geom::{Point, Rect, point, size};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub struct FilmShade {
    pub stops: Rc<[Stop]>,
    /// How often the picture was turned a quarter to the left. The shade stays upright.
    pub turns: i64,
    /// How wide the picture is for its height, as it is on the screen, and whether it fills that.
    pub shape: f64,
    pub fills: bool,
}

/// Where it is in the picture's view, and where its colours start and end there, in parts of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadePlace { pub frame: Rect, pub start: Point, pub end: Point }

impl FilmShade {
    /// How long it takes to come and go. As long as for the controls, which come and go with it.
    pub const FADES: f64 = 0.18;

    pub fn new(stops: Rc<[Stop]>, shape: f64) -> FilmShade { FilmShade { stops, turns: 0, shape, fills: false } }

    /// Only behind the bars at both ends, for whoever has to see the film itself.
    pub fn at_ends(&self) -> FilmShade {
        let stops = self.stops.iter().map(|stop| Stop { tone: if stop.at > 0.0 && stop.at < 1.0 { stop.tone.opacity(0.0) } else { stop.tone }, at: stop.at }).collect();
        FilmShade { stops, ..*self }
    }

    pub fn place(&self, bounds: Rect) -> ShadePlace {
        let turns = self.turns.rem_euclid(4);
        let is_across = turns % 2 == 1;
        let all = if is_across { size(bounds.h, bounds.w) } else { bounds.size() };
        if !(all.w > 0.0 && all.h > 0.0) { return ShadePlace { frame: bounds, start: Point::ZERO, end: Point::ZERO } }
        let height = all.h.min(SubtitleArea::new(Some(self.shape), all, 0.0, self.fills).shade());
        let rest = (all.h - height) / 2.0;
        let frame = if is_across { bounds.inset(rest, 0.0) } else { bounds.inset(0.0, rest) };
        // The colours are those of the whole screen, although only a part of it shows them.
        let (first, last) = (-rest / height, 1.0 + rest / height);
        let (start, end) = match turns {
            1 => (point(last, 0.5), point(first, 0.5)),
            2 => (point(0.5, last), point(0.5, first)),
            3 => (point(first, 0.5), point(last, 0.5)),
            _ => (point(0.5, first), point(0.5, last)),
        };
        ShadePlace { frame, start, end }
    }
}
