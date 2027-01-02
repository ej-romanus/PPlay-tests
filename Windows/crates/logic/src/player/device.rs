//! What a film asks of the computer. Whoever has the window fills it.

use super::{Heat, PictureFormat};
use super::look::SoundOutput;
use crate::core::Url;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// From 0 to 1.
    pub level: f64,
    pub is_charging: bool,
}

/// What Windows shows of the film beside the volume, and what its media keys lead to.
#[derive(Clone, Debug, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    /// Under the title, such as "S1 E2, Night Shift".
    pub detail: Option<String>,
    pub art: Option<Url>,
    pub time: f64,
    /// 0 while it isn't known.
    pub duration: f64,
    pub speed: f64,
    pub is_moving: bool,
    pub has_next: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MediaState {
    /// There is no film.
    Stopped,
    /// One has closed, and the next comes in a moment.
    Held,
    Film(NowPlaying),
}

pub trait FilmDevice {
    /// The screen stays on, because someone watches.
    fn stay_awake(&self, _on: bool) {}
    fn sound_output(&self) -> SoundOutput { SoundOutput::Speakers }
    fn show_playing(&self, _state: &MediaState) {}
    /// As what a picture of a film can be saved, in the order of `PictureFormat::ALL`.
    fn picture_formats(&self) -> &'static [PictureFormat] { &[PictureFormat::Png] }
    /// `None` without one.
    fn battery(&self) -> Option<Battery> { None }
    fn heat(&self) -> Heat { Heat::Nominal }
    /// Windows saves power.
    fn saves_power(&self) -> bool { false }
    /// What the app takes, in bytes.
    fn memory(&self) -> Option<u64> { None }
}

struct NoDevice;
impl FilmDevice for NoDevice {}

thread_local! { static DEVICE: Cell<&'static dyn FilmDevice> = const { Cell::new(&NoDevice) }; }

/// The one that counts from now on. There is one for as long as the app runs.
pub fn use_device(device: &'static dyn FilmDevice) { DEVICE.set(device) }
pub(crate) fn device() -> &'static dyn FilmDevice { DEVICE.get() }
