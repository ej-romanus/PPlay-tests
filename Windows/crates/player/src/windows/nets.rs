//! What PPlay's own drawing can do on this computer, for the rules of the picture.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use pplay_d3d::Graphics;
use pplay_logic::player::look::{PictureEngine, ShaderProblem};
use pplay_painter::{files, is_net, time_of};

/// What an M1's neural engine needs for a million dots, in milliseconds, in the rules of `PicturePlan`.
const FILMS: f64 = 11.8;
const DRAWINGS: f64 = 14.6;

pub(super) struct Nets { speed: AtomicU64 }
pub(super) static NETS: Nets = Nets { speed: AtomicU64::new(0) };

impl Nets {
    /// Finds out how fast networks are on that card. The first time in its life that takes the card a few seconds.
    pub fn measure(&'static self, graphics: &Graphics, changed: impl Fn() + Send + 'static) {
        let graphics = graphics.clone();
        let work = move || {
            // The window and its pages come first.
            std::thread::sleep(Duration::from_secs(2));
            let times = [("PPlay_Film", FILMS), ("PPlay_Anime", DRAWINGS)].map(|(net, apple)| (apple, time_of(&graphics, net)));
            let speed = if times.iter().all(|(_, took)| *took > 0.0) { times.iter().map(|(apple, took)| apple / took).fold(f64::INFINITY, f64::min) } else { 0.0 };
            log::info!("networks run {speed:.2} times as fast as on an M1");
            if self.speed.swap(speed.to_bits(), Relaxed) != speed.to_bits() { changed() }
        };
        if let Err(error) = std::thread::Builder::new().name("networks".into()).spawn(work) { log::warn!("nobody measures the networks: {error}") }
    }
}

impl PictureEngine for Nets {
    fn can(&self, stage: &str, _: i64, _: i64, _: i64) -> bool { stage.strip_prefix("Neural engine ").is_some_and(is_net) }
    fn engine_speed(&self) -> f64 { f64::from_bits(self.speed.load(Relaxed)) }
    fn problem(&self, file: &Path) -> Option<ShaderProblem> {
        let problem = files::problem(&std::fs::read(file).ok()?)?;
        // There is no other player here that could take it.
        Some(ShaderProblem { words: problem.why.into(), needs_mpv: false })
    }
}
