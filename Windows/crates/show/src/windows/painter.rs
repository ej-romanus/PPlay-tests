//! The painter that films are drawn with.

use std::sync::Arc;

use pplay_painter::{Look, Painter, Part, Placing, Screen};
use pplay_reel::Frame;

use super::{Paint, Target};

impl Paint for Painter {
    type Look = Look;
    const MEASURES: bool = true;
    fn set(&mut self, look: &Look) { Painter::set(self, look) }
    fn forget(&mut self) { Painter::forget(self) }
    fn prepare(&mut self, frame: &Arc<Frame>, size: (u32, u32)) { Painter::prepare(self, frame, size) }
    fn draw(&mut self, frame: &Arc<Frame>, target: &Target) -> windows::core::Result<bool> {
        let (fit, facts) = (target.fit, &target.facts);
        let area = Part::new(0.0, 0.0, f64::from(target.size.0), f64::from(target.size.1));
        let screen = Screen { is_hdr: target.form.is_hdr(), peak: facts.peak, full: facts.full, least: facts.least, white: facts.white };
        let to = pplay_painter::Target {
            view: target.view, size: target.size, film: Placing { area, shape: fit.shape, fills: fit.fills, zoom: fit.zoom, moved: fit.moved }, screen, words: target.words, fade: fit.fade,
        };
        Painter::draw(self, frame, &to).map(|drawn| drawn.wants_again)
    }
    fn ease(&mut self, is_hot: bool, drops: u32) { Painter::ease(self, is_hot, drops) }
    fn took(&self) -> f64 { self.state().millis / 1000.0 }
}
