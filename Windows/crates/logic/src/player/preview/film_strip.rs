//! What is before and after the place under the finger, with the chapter it is in.

use super::Scrub;
use crate::player::Chapter;
use crate::player::controls::PlayerLayout;
use pplay_base::tr;

pub struct FilmStrip;

impl FilmStrip {
    /// Also those before the start and after the end, which leave their place empty.
    pub fn places(scrub: &Scrub) -> Vec<i64> { (-scrub.reach..=scrub.reach).map(|by| (scrub.to() + by as f64 * scrub.step()).round() as i64).collect() }
    pub fn is_middle(place: i64, scrub: &Scrub) -> bool { place == scrub.to().round() as i64 }
    pub fn is_there(place: i64, scrub: &Scrub) -> bool { place >= 0 && place as f64 <= scrub.duration }

    /// The chapter's name, which can be empty, and "Chapter 3 of 12".
    pub fn chapter(time: f64, chapters: &[Chapter]) -> Option<(&str, String)> {
        let place = chapters.iter().rposition(|chapter| chapter.start <= time)?;
        Some((&chapters[place].title, tr!("Chapter %@ of %@", place + 1, chapters.len())))
    }

    pub fn width(layout: &PlayerLayout, is_middle: bool) -> f64 {
        match (is_middle, layout.is_big()) { (true, true) => 268.0, (true, false) => 212.0, (false, true) => 150.0, (false, false) => 124.0 }
    }
    pub fn border(is_middle: bool) -> f64 { if is_middle { 2.5 } else { 0.0 } }
    /// From the lower edge of the screen.
    pub fn bottom(layout: &PlayerLayout) -> f64 { layout.dock_top() + if layout.is_big() { 60.0 } else { 12.0 } }
}

/// One small picture. It is dark until there is one.
pub struct PreviewPicture;

impl PreviewPicture {
    /// How wide the film is for its height, so that nobody at the edge of a scene is missing. In a list all have the same.
    pub const SHAPE: f64 = 16.0 / 9.0;

    /// Neither a strip nor a tower.
    pub fn height(width: f64, shape: f64) -> f64 { (width / shape.max(4.0 / 3.0).min(2.4)).round() }
}
