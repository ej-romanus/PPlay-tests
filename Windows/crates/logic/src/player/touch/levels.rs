//! How bright the screen is and how loud the device.

use crate::player::PlayerModel;
use pplay_base::Setting;
use std::cell::Cell;

/// From 0 to 1, and `None` for what this one can't change.
pub trait Levels {
    fn brightness(&self) -> Option<f64>;
    fn set_brightness(&self, level: f64);
    fn volume(&self) -> Option<f64>;
    fn set_volume(&self, level: f64);
    /// They are about to change, and won't for now.
    fn open(&self) {}
    fn close(&self) {}
}

/// How loud films are where the player changes only its own sound, as on a Mac. It stays so for the next film.
pub struct Volume;

impl Volume {
    pub const SAVED: Setting<f64> = Setting::new("Volume", 1.0);

    pub fn set(volume: f64, model: &PlayerModel) {
        model.set_volume(volume);
        Volume::SAVED.set(model.choices.peek_with(|choices| choices.volume));
    }

    pub fn toggle_mute(model: &PlayerModel) {
        thread_local! { static BEFORE: Cell<f64> = const { Cell::new(1.0) }; }
        let now = model.choices.peek_with(|choices| choices.volume);
        if now > 0.0 { BEFORE.set(now); Volume::set(0.0, model) } else { Volume::set(BEFORE.get(), model) }
    }
}

/// What a swipe does to the screen is for the film. Afterwards, and in other apps, it is as bright as it was. Whoever has the screen asks here what to
/// make of it, and sets it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenLight { before: Option<f64>, wanted: f64 }

impl ScreenLight {
    /// A finger wants it so.
    /// - `now`: how bright the screen is.
    pub fn sets(&mut self, level: f64, now: f64) {
        self.before.get_or_insert(now);
        self.wanted = level;
    }

    /// The app goes out of sight. How bright it has to be, or `None` if it stays: whoever has changed it elsewhere since then wants it like that.
    pub fn rests(&mut self, now: f64) -> Option<f64> {
        let before = self.before?;
        if ScreenLight::is_ours(now, self.wanted) { return Some(before) }
        self.before = None;
        None
    }

    /// The app is back.
    pub fn goes_on(&self) -> Option<f64> { self.before.map(|_| self.wanted) }

    /// The film is over.
    pub fn gives_back(&mut self, now: f64) -> Option<f64> {
        let back = self.rests(now);
        self.before = None;
        back
    }

    /// The light in the room moves it a little by itself.
    pub fn is_ours(now: f64, wanted: f64) -> bool { (now - wanted).abs() < 0.1 }
}
