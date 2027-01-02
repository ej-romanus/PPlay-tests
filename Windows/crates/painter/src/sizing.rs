//! How a film is made larger and smaller: which dots go into each of the screen's, and how much each of them counts (`PPSizing.h`, and `lineFrom` in `SMPVMetalGraph.mm`).
//!
//! A film with more dots than the screen gets a sinc cut off by Kaiser's window, which lets through 99% of the finest detail that the screen can show, where Mitchell kept 78%
//! and the plain way of players 89%. One with fewer gets Lanczos with three dots to each side.

use std::f64::consts::PI;

fn bessel(x: f64) -> f64 {
    let (mut sum, mut part) = (1.0, 1.0);
    for k in 1..20 { let by = x / 2.0 / f64::from(k); part *= by * by; sum += part }
    sum
}
/// How much a dot counts that is so many dots of the screen away.
pub fn kaiser(x: f64, reach: f64) -> f64 {
    let x = x.abs();
    if x >= reach { return 0.0 }
    let at = PI * 1.04 * x;
    (if at < 1e-4 { 1.0 } else { at.sin() / at }) * bessel(4.0 * (1.0 - x / reach * (x / reach)).sqrt())
}
/// The same, closer to a sinc that never ends: waves that were fitted to films. Only as far as they were fitted for, which is every film up to twice as large as the screen has.
/// For a larger one, and for other lengths, it is Kaiser's.
pub fn fitted(x: f64, reach: f64) -> f64 {
    const LIGHT: [f64; 8] = [0.08327692, 0.16802312, 0.16470869, 0.16945526, 0.16259465, 0.17328906, 0.08348217, -0.00664444];
    const COLOUR: [f64; 8] = [0.12479903, 0.25575259, 0.24089960, 0.26471258, 0.12201845, -0.01013610, 0.00499391, -0.00188000];
    let waves = if (reach - 6.0).abs() < 1e-6 { &LIGHT } else if (reach - 4.0).abs() < 1e-6 { &COLOUR } else { return kaiser(x, reach) };
    let x = x.abs();
    if x >= reach { return 0.0 }
    waves.iter().enumerate().map(|(k, wave)| wave * (PI * k as f64 * x / reach).cos()).sum()
}
fn lanczos(x: f64) -> f64 {
    let x = x.abs();
    if x < 1e-4 { return 1.0 }
    if x >= 3.0 { return 0.0 }
    let x = x * PI;
    3.0 * x.sin() * (x / 3.0).sin() / (x * x)
}
fn mitchell(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 { ((7.0 * x - 12.0) * x * x + 16.0 / 3.0) / 6.0 } else if x < 2.0 { (((-7.0 / 3.0 * x + 12.0) * x - 20.0) * x + 32.0 / 3.0) / 6.0 } else { 0.0 }
}

/// How what gets smaller is added up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    /// A film's numbers as they are: six dots of the screen to each side.
    Whole,
    /// While they are light. The eye adds up light, and the numbers that a film is stored in are not light: halfway between a black and a white one is a grey that is much too
    /// dark. Kaiser's window with a reach of 4 is as good as with 6 there, and the fitted waves are not better.
    Lit,
    /// Colour needs less than light, which has twice as many dots in a film. In full this keeps 92% of its fine detail and 84% of the finest.
    Colour,
    /// What a network made twice as large has no finer detail than the film, so a window of three dots comes closest.
    Crisp,
    /// Mitchell, for networks that sharpen as well.
    Soft,
}
impl Way {
    fn reach(self) -> f64 { match self { Way::Whole => 6.0, Way::Lit | Way::Colour => 4.0, Way::Crisp => 3.0, Way::Soft => 2.0 } }
    fn share(self, x: f64, reach: f64) -> f64 { match self { Way::Whole | Way::Colour => fitted(x, reach), Way::Lit | Way::Crisp => kaiser(x, reach), Way::Soft => mitchell(x) } }
    fn is_wide(self) -> bool { matches!(self, Way::Whole | Way::Lit | Way::Colour | Way::Crisp) }
}
/// Never more dots of the film than this to each side (covers down to ratio 0.083, e.g. 4K -> 320 px).
const MOST: f64 = 48.0;
/// A dot that lies on one of the film's may come out a hair beside it, and must not count as between two for that.
const HAIR: f64 = 1e-4;

/// One direction. For each dot of the screen there is a row: where the dots begin that go into it, the first and the last one that it has to stay between, so that edges get no
/// halos, and what each of them counts.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Line { pub taps: usize, pub numbers: Vec<f32>, /// How much is taken back of what goes beyond the dots around it, and how much at least of what goes below.
    pub held: f32, pub under: f32 }

impl Line {
    pub fn row(&self) -> usize { self.taps + 3 }
    /// The film has `length` dots, and the picture `count`, which are `step` dots of the film apart. The first is at `begin`, which may be between two.
    /// Makes use of the memory that it has, as a film that is being zoomed needs new numbers for every picture.
    pub fn set(&mut self, length: usize, count: usize, step: f64, begin: f64, way: Way) {
        let length = length.max(1);
        let last = length as i64 - 1;
        let is_larger = step < 1.0;
        let is_same = (step - 1.0).abs() < 1e-9 && (begin - begin.round()).abs() < HAIR;
        let wide = step.max(1.0);
        let reach = if is_same { 0.0 } else if is_larger { 3.0 } else { (way.reach() * wide).min(MOST) };
        let all = if is_same { 1 } else if is_larger { 6 } else { (2.0 * reach).floor() as usize + 1 };
        self.taps = all.min(length);
        (self.held, self.under) = if is_same { (0.0, 0.0) } else if is_larger { (0.8, 0.8) } else if way.is_wide() { (0.5, if way == Way::Lit { 1.0 } else { 0.5 }) } else { (0.0, 0.0) };
        let row = self.row();
        self.numbers.clear();
        self.numbers.resize(count * row, 0.0);
        let mut parts = [0f64; MOST as usize * 2 + 2];
        for (at, own) in self.numbers.chunks_exact_mut(row).enumerate() {
            let centre = begin + at as f64 * step;
            let from = if is_same { centre.round() as i64 } else if is_larger { centre.floor() as i64 - 2 } else { (centre - reach).ceil() as i64 };
            let start = from.max(0).min(last + 1 - self.taps as i64);
            parts.fill(0.0);
            let mut total = 0.0;
            // Beyond the picture its edge goes on, so that counts more often.
            for i in from..from + all as i64 {
                let far = i as f64 - centre;
                let share = if is_same { 1.0 } else if is_larger { lanczos(far) } else if far.abs() > reach { 0.0 } else { way.share(far / wide, reach / wide) };
                parts[(i.clamp(0, last) - start).clamp(0, self.taps as i64 - 1) as usize] += share;
                total += share;
            }
            // Of a film that gets smaller, cover the main lobe so strong downscales don't clamp fine detail.
            let more = if !is_larger && !is_same && way.is_wide() { (0.5 * wide).ceil().max(1.0) as i64 } else { 0 };
            own[0] = start as f32;
            own[1] = (((centre + HAIR).floor() as i64 - more).clamp(0, last) - start) as f32;
            own[2] = (((centre - HAIR).ceil() as i64 + more).clamp(0, last) - start) as f32;
            for (to, part) in own[3..].iter_mut().zip(&parts) { *to = (part / total) as f32 }
        }
    }
    /// One dot of the screen: the twin of `sized` in `common.hlsl`.
    pub fn of(&self, at: usize, read: impl Fn(usize) -> f32) -> f32 {
        let own = &self.numbers[at * self.row()..][..self.row()];
        let (mut sum, mut low, mut high) = (0.0, f32::INFINITY, f32::NEG_INFINITY);
        for i in 0..self.taps {
            let value = read(own[0] as usize + i);
            sum += value * own[3 + i];
            if i as f32 >= own[1] && i as f32 <= own[2] { low = low.min(value); high = high.max(value) }
        }
        if self.held == 0.0 { return sum }
        let kept = sum.clamp(low, high);
        sum + (kept - sum) * if sum < low { self.under } else { self.held }
    }
}

/// Catmull-Rom's four shares for a place between two dots.
pub fn curve(t: f32) -> [f32; 4] { [((-0.5 * t + 1.0) * t - 0.5) * t, (1.5 * t - 2.5) * t * t + 1.0, ((-1.5 * t + 2.0) * t + 0.5) * t, (0.5 * t - 0.5) * t * t] }
/// Between the dots of a plane, whose middles are whole numbers: the twin of `curved`.
pub fn curved(read: &impl Fn(i32, i32) -> [f32; 2], x: f32, y: f32) -> [f32; 2] {
    let (left, top) = (x.floor(), y.floor());
    let (across, down) = (curve(x - left), curve(y - top));
    let mut sum = [0.0; 2];
    for (j, b) in down.iter().enumerate() { for (i, a) in across.iter().enumerate() {
        let value = read(left as i32 + i as i32 - 1, top as i32 + j as i32 - 1);
        for k in 0..2 { sum[k] += value[k] * a * b }
    } }
    sum
}
