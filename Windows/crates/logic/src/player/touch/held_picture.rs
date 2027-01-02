//! The film's picture while fingers move it. Only its view is moved as a whole, so nothing in it is laid out or drawn again, and it
//! is as it always was once they have let go.

use super::{Pinch, Swipe};
use pplay_draw::geom::{Point, point};

/// What moves the picture on the screen. Without a finger there is none of this, as on a Mac, and what is said here does nothing then.
pub trait HeldPicture {
    /// A finger has it. It may be on its way back, and is caught where it is then.
    fn begins(&self) {}
    /// - `x`, `y`: how far the finger has come, to the right and down.
    ///
    /// How far down the picture is, which is more than the finger has come if it was caught on its way.
    fn follows(&self, _x: f64, y: f64) -> f64 { y }
    /// - `speed`: of the finger that let go, down, in points a second. It goes back with `Moved::BACK`, from `Swipe::carries_on`.
    fn comes_back(&self, _speed: f64) {}
    /// Away, and then the film closes.
    /// - `if_still`: a second later, if something kept it open. The picture is back then.
    fn goes(&self, close: Box<dyn FnOnce()>, _if_still: Box<dyn FnOnce()>) { close() }

    // Two fingers

    /// `None` where the picture can't follow them: with reduced motion, or when there is none.
    fn pinch_begins(&self, _fills: bool) -> Option<Pinch> { None }
    fn pinches(&self, _scale: f64) {}
    /// - `change`: lays the film out as large as it is by then. In the same turn the view goes back to its own size, so that
    ///   one sees nothing of it.
    fn settles(&self, _scale: f64, change: Box<dyn FnOnce()>) { change() }
}

pub struct NoPicture;
impl HeldPicture for NoPicture {}

/// How the picture looks while a finger takes it along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved { pub x: f64, pub y: f64, pub scale: f64, pub corner: f64, pub opacity: f64 }

impl Moved {
    pub const RESTS: Moved = Moved { x: 0.0, y: 0.0, scale: 1.0, corner: 0.0, opacity: 1.0 };
    /// How long the springs take and how much they bounce: back to its place, and to rest after a pinch.
    pub const BACK: (f64, f64) = (0.32, 0.12);
    pub const SETTLES: (f64, f64) = (0.3, 0.1);
    /// Seconds for the way out.
    pub const GOES: f64 = 0.22;
    /// How long it waits for the film to close.
    pub const PATIENCE: f64 = 1.0;

    /// Rounding its corners costs another pass over the picture, so that ends with the movement.
    pub fn follows(x: f64, y: f64, reduces_motion: bool) -> Moved {
        if reduces_motion { return Moved { opacity: 1.0 - 0.4 * Swipe::part(y), ..Moved::RESTS } }
        Moved { x, y: Swipe::follows(y), scale: Swipe::scale(y), corner: 22.0 * Swipe::part(y), opacity: 1.0 }
    }

    /// Where it goes from here on its way out.
    pub fn gone(self, reduces_motion: bool) -> Moved {
        if reduces_motion { Moved { opacity: 0.0, ..self } } else { Moved { y: self.y + 120.0, scale: 0.8, opacity: 0.0, ..self } }
    }
}

/// How far to move a view that lies in a picture turned so many quarters to the left, for it to go that way on the screen.
pub fn held_place(x: f64, y: f64, turns: i64) -> Point { turned(x, y, turns) }
/// The other way round: from the turned view to the screen.
pub fn held_way(way: Point, turns: i64) -> Point { turned(way.x, way.y, -turns) }

fn turned(x: f64, y: f64, turns: i64) -> Point {
    match turns.rem_euclid(4) { 0 => point(x, y), 1 => point(-y, x), 2 => point(-x, -y), _ => point(y, -x) }
}
