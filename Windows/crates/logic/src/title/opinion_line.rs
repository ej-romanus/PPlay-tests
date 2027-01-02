//! Asks what the viewer thought of a title.

use crate::home::Thumb;
use pplay_base::tr;
use pplay_draw::{Point, point};

/// Asks what the viewer thought of a title: not for me, one thumb up, or two. The lit one takes it back.
pub struct OpinionLine;

impl OpinionLine {
    /// Many stars on Letterboxd are two thumbs here, as long as the viewer says nothing else. Letterboxd only knows films.
    /// - `rating`: the viewer's own there.
    pub fn lit(said: Option<Thumb>, is_film: bool, rating: Option<f64>) -> Option<Thumb> {
        said.or_else(|| rating.filter(|rating| is_film && *rating >= 4.0).map(|_| Thumb::Love))
    }

    /// What a tap says. `None` takes it back.
    pub fn next(said: Option<Thumb>, tapped: Thumb) -> Option<Thumb> { (said != Some(tapped)).then_some(tapped) }

    pub fn name(thumb: Thumb) -> String {
        match thumb {
            Thumb::Not => tr!("Not for me"),
            Thumb::Like => tr!("I like this"),
            Thumb::Love => tr!("Love this"),
        }
    }

    /// The name of its picture among the icons.
    pub fn icon(thumb: Thumb, is_lit: bool) -> &'static str {
        match (thumb, is_lit) {
            (Thumb::Not, false) => "thumbdown",
            (Thumb::Like, false) => "thumbup",
            (Thumb::Love, false) => "thumbsup",
            (Thumb::Not, true) => "thumbdownon",
            (Thumb::Like, true) => "thumbupon",
            (Thumb::Love, true) => "thumbsupon",
        }
    }
}

/// Eight dots that fly out of two thumbs.
pub struct Burst;

const FLIGHT: f64 = 0.42;

impl Burst {
    pub const COUNT: usize = 8;
    /// Until the last one is gone, in seconds.
    pub const WHOLE: f64 = 0.46;

    /// How far one of them is, from 0 to 1. They don't all start together, and are fast at first.
    pub fn way(place: usize, time: f64) -> f64 {
        let start = (place * 3 % Burst::COUNT) as f64 / (Burst::COUNT - 1) as f64 * (Burst::WHOLE - FLIGHT);
        let part = ((time - start) / FLIGHT).clamp(0.0, 1.0);
        1.0 - (1.0 - part) * (1.0 - part)
    }

    /// Where it is from the middle, how large it is and how much can be seen of it.
    pub fn dot(place: usize, time: f64) -> (Point, f64, f64) {
        let way = Burst::way(place, time);
        let (angle, far) = ((place as f64 + 0.5) / Burst::COUNT as f64 * std::f64::consts::TAU, 14.0 + 16.0 * way);
        (point(angle.cos() * far, angle.sin() * far), 1.0 - 0.6 * way, if way > 0.0 { 1.0 - way } else { 0.0 })
    }
}
