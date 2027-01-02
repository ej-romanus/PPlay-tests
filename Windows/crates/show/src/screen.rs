//! Where the film goes in its window, and a screen that only counts.

use std::sync::Arc;
use std::time::Duration;

use pplay_draw::{Rect, rect};
use pplay_reel::{Fault, Frame};
use pplay_words::Sheet;

use crate::bell::Bell;
use crate::pace::{Epoch, SECOND, Tick};
use crate::run::{Screen, Wait};

/// How wide a picture of the film is for its height, as it is seen.
pub fn shape(frame: &Frame) -> f64 {
    let (wide, high) = (frame.size.0.max(1) as f64 * if frame.dot.is_finite() && frame.dot > 0.0 { frame.dot } else { 1.0 }, frame.size.1.max(1) as f64);
    if frame.turns % 2 == 1 { high / wide } else { wide / high }
}

/// Where a film of that shape goes in a window, in its pixels: all of it with black bars, or so large that there are none. Whole pixels, or the whole film would be
/// a little softer.
pub fn place(shape: f64, window: (u32, u32), fills: bool) -> Rect {
    let (wide, high) = (window.0 as f64, window.1 as f64);
    if !shape.is_finite() || shape <= 0.0 || window.0 == 0 || window.1 == 0 { return rect(0.0, 0.0, wide, high) }
    let is_wider = shape > wide / high;
    let (w, h) = if is_wider == fills { (high * shape, high) } else { (wide, wide / shape) };
    // Bars of less than a pixel are only a rounding of the film's own size.
    let (w, h) = (if (w - wide).abs() < 1.5 { wide } else { w.round() }, if (h - high).abs() < 1.5 { high } else { h.round() });
    rect(((wide - w) / 2.0).round(), ((high - h) / 2.0).round(), w, h)
}

/// Where a picture of a whole window goes in a window that has another size by now, until there is one in the new size. The film in it lies where it will lie then,
/// and is never stretched in one direction only.
/// - `film`: where it is in the picture.
pub fn stretched(size: (u32, u32), film: Rect, shape: f64, window: (u32, u32), fills: bool) -> Rect {
    if size == window || film.w <= 0.0 { return rect(0.0, 0.0, window.0 as f64, window.1 as f64) }
    let to = place(shape, window, fills);
    let by = to.w / film.w;
    rect(to.x - film.x * by, to.y - film.y * by, size.0 as f64 * by, size.1 as f64 * by)
}

/// How the viewer wants the film in its window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// How wide it is for its height, instead of what the film says.
    pub shape: Option<f64>,
    /// No black bars, but a part of the film outside the window.
    pub fills: bool,
    /// How many times as large, and how far it is moved from the middle then, in pixels.
    pub zoom: f64, pub moved: (f64, f64),
    /// How bright it is, with its words, for its first and last moments: from 0 to 1.
    pub fade: f32,
}
impl Default for Fit { fn default() -> Fit { Fit { shape: None, fills: false, zoom: 1.0, moved: (0.0, 0.0), fade: 1.0 } } }
impl Fit {
    pub fn shape(&self, frame: &Frame) -> f64 { self.shape.filter(|shape| shape.is_finite() && *shape > 0.0).unwrap_or_else(|| shape(frame)) }
    /// Where the film goes, parts of it perhaps outside.
    pub fn place(&self, frame: &Frame, window: (u32, u32)) -> Rect {
        let Rect { x, y, w, h } = place(self.shape(frame), window, self.fills);
        if self.zoom == 1.0 && self.moved == (0.0, 0.0) || !self.zoom.is_finite() { return rect(x, y, w, h) }
        let (wide, high) = (w * self.zoom, h * self.zoom);
        rect((x + (w - wide) / 2.0 + self.moved.0).round(), (y + (h - high) / 2.0 + self.moved.1).round(), wide.round(), high.round())
    }
}

/// A screen without a display: for tests, and for playing where nobody looks. It takes a picture at every refresh, as displays do.
pub struct Counting { epoch: Epoch, hertz: f64, is_new: bool, number: u32, shown: Option<(u32, Tick)>, told: u32, plays: Arc<dyn Fn(&Frame, Option<&Sheet>) + Send + Sync>, }
impl Counting {
    /// - `sees`: is called with each picture, on the showing thread.
    pub fn show(hertz: f64, sees: impl Fn(&Frame, Option<&Sheet>) + Send + Sync + 'static, tell: impl FnMut(crate::News) + Send + 'static) -> std::io::Result<crate::Show<Counting>> {
        let plays = Arc::new(sees);
        crate::Show::start(move |_, epoch| Counting { epoch, hertz, is_new: true, number: 0, shown: None, told: 0, plays }, tell, Counting::sleeps())
    }
    fn sleeps() -> impl FnMut(&mut Counting, &Bell, Wait) + Send {
        |screen, bell, wait| {
            let most = wait.until.map(|until| Duration::from_nanos((until - screen.epoch.now()).max(0) as u64 * 100));
            #[cfg(not(windows))]
            bell.listen(most);
            #[cfg(windows)]
            crate::windows::sleep::listen(bell, most);
        }
    }
}
impl Screen for Counting {
    /// Another rate.
    type Change = f64;
    fn change(&mut self, hertz: f64) -> bool { (self.hertz, self.is_new) = (hertz, true); false }
    fn display(&mut self, _: Tick) -> Option<f64> { std::mem::take(&mut self.is_new).then_some(self.hertz) }
    fn has_room(&mut self) -> bool { true }
    fn draw(&mut self, frame: &Arc<Frame>, words: Option<&Sheet>) -> Result<bool, Fault> { (self.plays)(frame, words); Ok(false) }
    fn present(&mut self, _: bool) -> Result<u32, Fault> {
        self.number += 1;
        let period = SECOND / self.hertz;
        self.shown = Some((self.number, ((self.epoch.now() as f64 / period).ceil() * period) as Tick));
        Ok(self.number)
    }
    fn seen(&mut self, _: f64) -> Option<(u32, Tick)> { let shown = self.shown.filter(|shown| shown.0 != self.told)?; self.told = shown.0; Some(shown) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_lies_in_the_middle_or_fills_all() {
        assert_eq!(place(16.0 / 9.0, (1920, 1080), false), rect(0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(place(2.39, (1920, 1080), false), rect(0.0, 139.0, 1920.0, 803.0));
        assert_eq!(place(2.39, (1920, 1080), true), rect(-331.0, 0.0, 2581.0, 1080.0));
        assert_eq!(place(4.0 / 3.0, (1920, 1080), false), rect(240.0, 0.0, 1440.0, 1080.0));
        assert_eq!(place(4.0 / 3.0, (1920, 1080), true), rect(0.0, -180.0, 1920.0, 1440.0));
        // 1920 by 1088, or 853 by 480: no line of black.
        assert_eq!(place(853.0 / 480.0, (1920, 1080), false), rect(0.0, 0.0, 1920.0, 1080.0));
        for odd in [f64::NAN, 0.0, -1.0] { assert_eq!(place(odd, (640, 360), false), rect(0.0, 0.0, 640.0, 360.0)) }
        assert_eq!(place(1.0, (0, 0), false).w, 0.0);
    }

    #[test]
    fn a_window_of_another_size_never_stretches_the_film() {
        for (old, new) in [((1600, 900), (1920, 1080)), ((1000, 900), (1920, 1080)), ((1920, 1080), (300, 900)), ((800, 200), (801, 1000))] {
            for shape in [2.39, 16.0 / 9.0, 4.0 / 3.0, 0.5625] {
                for fills in [false, true] {
                    let film = place(shape, old, fills);
                    let all = stretched(old, film, shape, new, fills);
                    let (across, down) = (all.w / old.0 as f64, all.h / old.1 as f64);
                    assert!((across - down).abs() < 1e-9);
                    let to = place(shape, new, fills);
                    assert!((all.x + film.x * across - to.x).abs() < 1e-6 && (film.w * across - to.w).abs() < 1e-6);
                    assert!((film.h * down - to.h).abs() < 2.0 * across.max(1.0) + 2.0, "{old:?} {new:?} {shape} {fills}");
                }
            }
        }
    }
}
