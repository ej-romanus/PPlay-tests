//! The sums behind the timeline.

use crate::player::Chapter;
use pplay_base::{Date, dates};

pub struct TimelinePlace;

impl TimelinePlace {
    /// From 0 to 1.
    pub fn part(time: f64, duration: f64) -> f64 { if duration > 0.0 && time.is_finite() { (time / duration).clamp(0.0, 1.0) } else { 0.0 } }

    pub fn time(x: f64, width: f64, duration: f64) -> f64 { if width > 0.0 { duration.max(0.0) * (x / width).clamp(0.0, 1.0) } else { 0.0 } }

    /// Where chapters begin, from 0 to 1. Not at the ends, and not so many that nothing of the line is left.
    pub fn gaps(chapters: &[Chapter], duration: f64) -> Vec<f64> {
        if duration <= 0.0 || chapters.len() > 60 { return Vec::new() }
        let mut places: Vec<f64> = Vec::new();
        for chapter in chapters {
            let place = TimelinePlace::part(chapter.start, duration);
            if place > 0.004 && place < 0.996 && place - places.last().unwrap_or(&0.0) > 0.004 { places.push(place) }
        }
        places
    }

    /// When the film is over, if nobody touches it.
    pub fn end(now: Date, time: f64, duration: f64, speed: f64) -> Option<Date> {
        (duration > 0.0 && speed > 0.0 && time.is_finite()).then(|| now + (duration - time).max(0.0) / speed)
    }

    /// For a screen reader, which reads "18:24" as a time of day.
    pub fn spoken(time: f64) -> String { dates::duration(if time.is_finite() { time.max(0.0).trunc() } else { 0.0 }) }
}
