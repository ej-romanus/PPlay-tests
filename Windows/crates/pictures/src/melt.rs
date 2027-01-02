//! How large artwork goes over into the page below its words and buttons: at its lower edge, and on the side where the words are. The store
//! makes this once as a part of the picture, so the page has nothing to lay over it or cut while it moves.

use pplay_draw::{Color, Fill, Stop, Unit};

pub struct Melt;

/// How much is there, and where.
type Step = (f64, f64);

impl Melt {
    pub const DOWN: [Step; 5] = [(1.0, 0.0), (1.0, 0.46), (0.62, 0.73), (0.2, 0.9), (0.0, 1.0)];
    pub const ACROSS: [Step; 6] = [(0.05, 0.0), (0.17, 0.2), (0.34, 0.38), (0.6, 0.52), (0.85, 0.64), (1.0, 0.78)];

    /// Takes away of what is drawn there.
    pub(crate) fn melt(pixels: &mut [u8], width: u32, height: u32) {
        let side = |steps: &[Step], count: u32| -> Vec<f32> { (0..count).map(|at| Melt::at(steps, (at as f64 + 0.5) / count as f64) as f32).collect() };
        let (down, across) = (side(&Melt::DOWN, height), side(&Melt::ACROSS, width));
        for (line, down) in pixels.chunks_exact_mut(width as usize * 4).zip(down) {
            if down <= 0.0 { line.fill(0); continue }
            for (pixel, across) in line.as_chunks_mut::<4>().0.iter_mut().zip(&across) {
                let there = (down * across * 65536.0) as u32;
                for part in pixel { *part = ((*part as u32 * there + 32768) >> 16) as u8 }
            }
        }
    }

    fn at(steps: &[Step], place: f64) -> f64 {
        let Some(next) = steps.iter().position(|step| step.1 > place) else { return steps[steps.len() - 1].0 };
        if next == 0 { return steps[0].0 }
        let (before, after) = (steps[next - 1], steps[next]);
        before.0 + (after.0 - before.0) * (place - before.1) / (after.1 - before.1)
    }

    /// The same for what isn't a finished picture yet, or is drawn because there is none: a mask of the first fill, which is itself masked by the
    /// second one.
    pub fn shade() -> (Fill, Fill) { (gradient(&Melt::DOWN, Unit::TOP, Unit::BOTTOM), gradient(&Melt::ACROSS, Unit::LEADING, Unit::TRAILING)) }
}

fn gradient(steps: &[Step], from: Unit, to: Unit) -> Fill {
    Fill::Linear { stops: steps.iter().map(|(there, at)| Stop { color: Color::BLACK.opacity(*there), at: *at as f32 }).collect(), from, to }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_over_into_the_page() {
        let (width, height) = (200, 100);
        let mut pixels = vec![255; width * height * 4];
        Melt::melt(&mut pixels, width as u32, height as u32);
        let there = |x: usize, y: usize| pixels[(y * width + x) * 4 + 3];
        assert_eq!(there(190, 10), 255);
        assert!(there(190, 99) < 4);
        assert!((10..16).contains(&there(0, 10)));
        assert!((156..162).contains(&there(190, 72)), "{}", there(190, 72));
        assert_eq!(pixels[(72 * width + 190) * 4], there(190, 72));
    }
}
