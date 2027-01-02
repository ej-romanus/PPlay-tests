//! How bold PPlay's network for anime makes lines, for all that it enlarges.

use super::{AnimeLines, PictureSettings};
use pplay_base::TaskSlot;
use pplay_base::exec::seconds;
use std::ops::RangeInclusive;
use std::rc::Rc;

pub struct AnimeLinesSlider { changed: Rc<dyn Fn()>, waiting: TaskSlot }

impl AnimeLinesSlider {
    /// Each place has a network of its own, and those that a finger only passes needn't be loaded.
    const PAUSE: f64 = 0.3;

    pub fn new(changed: impl Fn() + 'static) -> AnimeLinesSlider { AnimeLinesSlider { changed: Rc::new(changed), waiting: TaskSlot::new() } }

    pub fn lines(&self) -> AnimeLines { PictureSettings::anime_lines() }

    /// It can stand at each whole number of these.
    pub fn range() -> RangeInclusive<f64> {
        let all = || AnimeLines::ALL.iter().map(|lines| lines.raw() as f64);
        all().fold(f64::INFINITY, f64::min)..=all().fold(f64::NEG_INFINITY, f64::max)
    }

    pub fn set(&self, place: f64) {
        let Some(next) = AnimeLines::from_raw(place.round() as i64).filter(|next| *next != self.lines()) else { return };
        PictureSettings::ANIME_LINES.set(next);
        let changed = self.changed.clone();
        self.waiting.start(async move {
            seconds(AnimeLinesSlider::PAUSE).await;
            changed();
        });
    }
}
