//! The cases and numbers of Tests/LookTests.swift, BlackBarsTests.swift, LiftTests.swift and SmoothnessTests.swift.

mod bars;
mod effects;
mod library;
mod lift;
mod plan;
mod sound;
mod subtitles;
mod trial;

use super::*;
use crate::player::{Film, FilmCodec, Light};
use pplay_base::{Settings, places};
use std::cell::Cell;
use std::path::Path;
use std::sync::Once;

/// An engine that can do all, for as long as its neural engine is that fast. 0 for none.
struct TestEngine;
thread_local! { static NEURAL: Cell<f64> = const { Cell::new(0.0) }; }

impl PictureEngine for TestEngine {
    fn can(&self, stage: &str, _: i64, _: i64, _: i64) -> bool { NEURAL.get() > 0.0 && stage.starts_with("Neural engine") }
    fn engine_speed(&self) -> f64 { NEURAL.get() }
    fn problem(&self, file: &Path) -> Option<ShaderProblem> {
        let Ok(text) = std::fs::read_to_string(file) else { return Some(ShaderProblem { words: "It isn’t there any more.".into(), needs_mpv: false }) };
        text.contains("//!STORAGE").then(|| ShaderProblem { words: "It remembers.".into(), needs_mpv: true })
    }
}

/// Settings with nothing in them, a folder of shaders, and a screen that isn't saving power.
pub fn world(neural: f64) {
    static FOLDER: Once = Once::new();
    FOLDER.call_once(|| places::use_root(&std::env::temp_dir().join(format!("pplay-look-{}", std::process::id()))));
    Settings::alone();
    NEURAL.set(neural);
    use_engine(&TestEngine);
    Surroundings { speed: 0.95, ..Surroundings::default() }.tell();
}

/// As `Film(codec: .h264)` and the others in the Swift tests.
pub fn h264() -> Film { Film::new(FilmCodec::H264) }
pub fn hevc(width: i64, height: i64, is_hdr: bool) -> Film { 
    Film { width, height, bits: 10, light: if is_hdr { Light::Pq } else { Light::Sdr }, ..Film::new(FilmCodec::Hevc) }
 }
pub fn preset(preset: PicturePreset) -> PictureLook { PictureLook { preset: Some(preset), ..PictureLook::default() } }
pub fn own(files: &[&str]) -> PictureLook { PictureLook { shaders: Some(files.iter().map(|file| (*file).to_owned()).collect()), ..preset(PicturePreset::Own) } }

/// Puts PPlay's shaders into the folder for these tests, from the repository.
pub fn seed() { Shaders::seed_from(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Resources/mpv/shaders")).unwrap() }
