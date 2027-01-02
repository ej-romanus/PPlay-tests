//! What the look of a film has to know of the rest of the player and of the computer, as plain values. Whoever knows them says them here, and nothing in
//! this folder asks the system or a graphics card itself.

use pplay_draw::geom::{Size, size};
use std::cell::Cell;
use std::path::Path;

/// What was found out about a title. `TrackWish` has it in the player. `None` while nobody knows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KnownTitle<'a> {
    pub is_anime: Option<bool>,
    /// Anime counts too.
    pub is_drawn: Option<bool>,
    pub imdb: Option<&'a str>,
}

/// Why the player's own way of drawing can't take a shader.
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderProblem {
    /// For the viewer.
    pub words: String,
    /// The other engine can draw it.
    pub needs_mpv: bool,
}

/// What the engine can do to a picture. Used on the window's thread.
pub trait PictureEngine: Sync {
    /// Whether there is a stage by that name, such as "In-between frames" or "Neural engine ArtCNN_C4F16_Film", for pictures of this size.
    fn can(&self, stage: &str, width: i64, height: i64, bits: i64) -> bool;
    /// How fast networks run beside the drawing, next to an M1's neural engine, or 0 where they can't.
    fn engine_speed(&self) -> f64;
    /// Why a file won't work, found out quickly.
    fn problem(&self, file: &Path) -> Option<ShaderProblem>;
}

/// For as long as there is no engine.
struct NoEngine;

impl PictureEngine for NoEngine {
    fn can(&self, _: &str, _: i64, _: i64, _: i64) -> bool { false }
    fn engine_speed(&self) -> f64 { 0.0 }
    fn problem(&self, _: &Path) -> Option<ShaderProblem> { None }
}

thread_local! { static ENGINE: Cell<&'static dyn PictureEngine> = const { Cell::new(&NoEngine) }; }

/// The engine that counts from now on. There is one for as long as the app runs.
pub fn use_engine(engine: &'static dyn PictureEngine) { ENGINE.set(engine) }
pub(crate) fn engine() -> &'static dyn PictureEngine { ENGINE.get() }

/// The screen that films are on, and how the computer is doing. Whoever has the window says it again whenever something of it changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surroundings {
    /// Of the graphics chip, next to an M1 Pro's. See `PicturePlan::speed_of_chip`.
    pub speed: f64,
    pub is_plugged: bool,
    /// Windows' battery saver.
    pub saves_power: bool,
    pub is_hot: bool,
    /// The whole screen in its own dots.
    pub screen: Size,
    /// How many pictures a second it can show.
    pub rate: f64,
    /// How many times as bright as the white of ordinary pictures it can ever get.
    pub most_light: f64,
    /// A television shows the film by itself.
    pub has_television: bool,
}

impl Default for Surroundings {
    fn default() -> Surroundings {
        Surroundings { speed: 0.5, is_plugged: false, saves_power: false, is_hot: false, screen: size(0.0, 0.0), rate: 60.0, most_light: 1.0, has_television: false }
    }
}

thread_local! { static NOW: Cell<Surroundings> = Cell::new(Surroundings::default()); }

impl Surroundings {
    pub fn now() -> Surroundings { NOW.get() }
    pub fn tell(self) { NOW.set(self) }
}
