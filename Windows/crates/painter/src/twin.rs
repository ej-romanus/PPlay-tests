//! The same sums as in `shaders/common.hlsl`, in the same order, in plain Rust. Only for the tests: they compare it with the numbers that are known, and the shaders with it.

use crate::light;
use crate::look::Recipe;
use crate::work::{Row, Work, nits, way};

fn dot(row: &Row, v: [f32; 3]) -> f32 { row[0] * v[0] + row[1] * v[1] + row[2] * v[2] }
fn all(m: &[Row; 3], v: [f32; 3]) -> [f32; 3] { std::array::from_fn(|i| dot(&m[i], v) + m[i][3]) }

impl Work {
    /// The same sums as mpv's, on the numbers that the film is stored in.
    fn adjusted(&self, c: [f32; 3]) -> [f32; 3] {
        let y = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
        let d = [(c[2] - y) / 1.8556 * self.colours[2], (c[0] - y) / 1.5748 * self.colours[2]];
        let t = [d[0] * self.turn[0] - d[1] * self.turn[1], d[0] * self.turn[1] + d[1] * self.turn[0]];
        let (red, blue) = (y + t[1] * 1.5748, y + t[0] * 1.8556);
        [red, (y - red * 0.2126 - blue * 0.0722) / 0.7152, blue].map(|v| (v * self.colours[1] + self.colours[0]).max(0.0).powf(self.colours[3]))
    }
    /// Red, green and blue from light and colour as the film has them, still bent.
    pub fn joined(&self, ycc: [f32; 3]) -> [f32; 3] {
        if !self.has(way::CONSTANT) { return all(&self.rows, ycc) }
        // Blue and red are differences from light itself here, and green is what is left of that.
        let blue = ycc[0] + ycc[1] * if ycc[1] <= 0.0 { 1.9404 } else { 1.5816 };
        let red = ycc[0] + ycc[2] * if ycc[2] <= 0.0 { 1.7184 } else { 0.9936 };
        let lit = |v: f32| if v < 0.08145 { v / 4.5 } else { ((v + 0.0993) / 1.0993).powf(1.0 / 0.45) };
        let green = (lit(ycc[0]) - 0.2627 * lit(red) - 0.0593 * lit(blue)) / 0.6780;
        [red, if green < 0.018054 { green * 4.5 } else { 1.0993 * green.powf(0.45) - 0.0993 }, blue]
    }
    /// How much brighter an ordinary film gets. `tone` is the dot itself and `near` what is around it, `bright` how much of the scene is bright.
    fn lifted(&self, tone: [f32; 3], near: [f32; 3], bright: f32) -> f32 {
        let y = |c: [f32; 3]| c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
        let most = |c: [f32; 3]| c[0].max(c[1]).max(c[2]);
        let is_near = self.has(way::NEAR);
        let strong = |c: [f32; 3]| {
            let (high, low) = (most(c), c[0].min(c[1]).min(c[2]));
            self.lift[3] * smooth(if is_near { 0.6 } else { 0.45 }, 0.9, (high - low) / high.max(0.001))
        };
        if self.has(way::RECIPE) {
            let level = |c: [f32; 3]| y(c) + (most(c) - y(c)) * 0.4 * strong(c);
            let own = level(tone);
            let v = if is_near { level(near).clamp(own - 0.04, own + 0.04) } else { own };
            return self.recipe[0] + self.recipe[1] / (v + self.recipe[2]) + self.recipe[3] * v.clamp(0.0, 1.0).powf(self.lift[0])
        }
        let from = self.lift[2];
        let level = |c: [f32; 3]| ((y(c) + (most(c) - y(c)) * 0.8 * strong(c) - from) / (1.0 - from)).clamp(0.0, 1.0);
        let own = level(tone);
        let much = if is_near { level(near).clamp((own - 0.15).max(0.0), (own + 0.15).min(1.0)) } else { own };
        1.0 + (self.lift[1] - 1.0) * (1.0 - 0.65 * smooth(0.1, 0.7, bright)) * much.powf(3.0)
    }
    /// What the screen gets for a dot of the film, from 0 to 1. `near` is what is around it, and `bright` how much of the scene is.
    pub fn shown(&self, ycc: [f32; 3], near: [f32; 3], bright: f32, tints: Option<&Recipe>) -> [f32; 3] {
        let mut c = self.joined(ycc);
        let is_hdr = self.has(way::PQ | way::HLG);
        if self.has(way::STRAIGHT) { return if self.has(way::COLOURS) { self.adjusted(c) } else { c }.map(|v| v.clamp(0.0, 1.0)) }
        if !is_hdr {
            if self.has(way::COLOURS) { c = self.adjusted(c) }
            let c = c.map(|v| v.max(0.0));
            let mut times = 1.0;
            let mut made = c.map(|v| v.powf(self.more[2]));
            if self.has(way::RECIPE | way::LIGHTS) {
                let near = if self.has(way::COLOURS) { self.adjusted(self.joined(near)) } else { self.joined(near) };
                times = self.lifted(c.map(|v| v.min(1.0)), near.map(|v| v.clamp(0.0, 1.0)), bright);
            }
            made = all(&self.light, made.map(|v| v * times));
            if let Some(recipe) = tints && self.has(way::TINTS) { let by = tinted(recipe, c); made = std::array::from_fn(|i| made[i] * by[i].exp()) }
            made = self.warmed(made);
            return self.stored(all(&self.to_screen, made))
        }
        let mut lit = if self.has(way::HLG) {
            let scene = all(&self.light, c.map(|v| { let v = v.max(0.0); if v <= 0.5 { v * v / 3.0 } else { (((v - 0.55991073) / 0.17883277).exp() + 0.28466892) / 12.0 } }));
            // The curve of a screen with 1000 nits.
            let y = (scene[0] * 0.2627 + scene[1] * 0.6780 + scene[2] * 0.0593).max(0.0);
            scene.map(|v| v * 0.1 * y.max(1e-6).powf(0.2))
        } else { all(&self.light, c.map(nits)) };
        lit = self.warmed(lit);
        if self.has(way::TONE) { lit = self.toned(lit) }
        if self.has(way::COLOURS) { lit = self.adjusted(lit.map(stored)).map(nits) }
        let mut made = all(&self.to_screen, lit);
        if self.has(way::NARROW) { made = narrowed(made) }
        self.stored(made)
    }
    fn warmed(&self, c: [f32; 3]) -> [f32; 3] {
        if self.turn[2] == 1.0 { return c }
        let made = [c[0] * self.turn[2], c[1], c[2] * self.turn[3]];
        // As bright as it was.
        let y = |c: [f32; 3]| (c[0] * 0.2627 + c[1] * 0.6780 + c[2] * 0.0593).max(1e-7);
        let by = y(c) / y(made);
        made.map(|v| v * by)
    }
    fn stored(&self, c: [f32; 3]) -> [f32; 3] { if self.has(way::TO_PQ) { c.map(stored) } else { c.map(|v| v.clamp(0.0, 1.0).powf(self.more[3])) } }
    /// Bends how bright a dot is, and leaves its colour.
    fn toned(&self, c: [f32; 3]) -> [f32; 3] {
        let eye = light::apply(&light::TO_EYE, c.map(f64::from)).map(|v| stored(v as f32));
        let [i, t, p] = light::apply(&light::ICTCP, eye.map(f64::from)).map(|v| v as f32);
        let x = i.min(self.high[3]) - self.low[0];
        let bent = self.low[1] + if x > 0.0 { ((self.high[0] * x + self.high[1]) * x + self.high[2]) * x } else { (self.low[2] * x + self.low[3]) * x };
        let bent = (bent.max(0.0) * self.wish[1] + self.wish[2]).clamp(0.0, 1.0).powf(self.wish[3]).min(self.wish[0]);
        // Colours get weaker with it where the eye would see them stronger, on both sides of where nothing changes.
        let hull = |v: f32| ((v - 6.0) * v + 9.0) * v;
        let by = (i / bent.max(1e-4)).min(hull(bent) / hull(i).max(1e-4)).max(0.0) * self.more[0] * (1.0 + self.more[1] * (i - bent).max(0.0));
        let (t, p) = (t * by, p * by);
        let eye = [bent + 0.00860904 * t + 0.11102963 * p, bent - 0.00860904 * t - 0.11102963 * p, bent + 0.56003134 * t - 0.32062717 * p];
        from_eye(eye.map(nits))
    }
}
fn from_eye(c: [f32; 3]) -> [f32; 3] {
    [3.4366066 * c[0] - 2.5064522 * c[1] + 0.0698454 * c[2], -0.7913296 * c[0] + 1.9836005 * c[1] - 0.1922709 * c[2], -0.0259499 * c[0] - 0.0989137 * c[1] + 1.1248636 * c[2]]
}
/// Colours that an ordinary screen doesn't have move towards grey of the same brightness, the more the further out they are. Those that it has stay, but for the last fifth.
fn narrowed(c: [f32; 3]) -> [f32; 3] {
    let y = (c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722).clamp(0.0, 1.0);
    // How far out the worst of the three is, where 1 is the edge.
    let far = c.map(|v| { let d = v - y; if d > 0.0 { d / (1.0 - y).max(1e-4) } else { -d / y.max(1e-4) } }).into_iter().fold(0.0f32, f32::max);
    if far <= 0.8 { return c }
    let by = (0.8 + 0.2 * (1.0 - (-(far - 0.8) / 0.2).exp())) / far;
    c.map(|v| y + (v - y) * by)
}
pub(crate) fn smooth(from: f32, to: f32, at: f32) -> f32 { let t = ((at - from) / (to - from)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
pub(crate) fn stored(light: f32) -> f32 { let p = light.clamp(0.0, 1.0).powf(0.159_301_76); ((0.8359375 + 18.8515625 * p) / (1.0 + 18.6875 * p)).powf(78.84375) }
/// Between the eight entries around a colour. The middles of the first and the last step are black and full.
fn tinted(recipe: &Recipe, c: [f32; 3]) -> [f32; 3] {
    let Some(tints) = recipe.tints() else { return [0.0; 3] };
    let side = Recipe::SIDE;
    let at = c.map(|v| v.clamp(0.0, 1.0) * (side - 1) as f32);
    let low = at.map(|v| (v as usize).min(side - 2));
    std::array::from_fn(|k| (0..8).map(|corner| {
        let far = [corner & 1, corner >> 1 & 1, corner >> 2];
        let share: f32 = (0..3).map(|i| { let f = at[i] - low[i] as f32; if far[i] == 1 { f } else { 1.0 - f } }).product();
        let entry = (low[0] + far[0]) + (low[1] + far[1]) * side + (low[2] + far[2]) * side * side;
        share * f32::from(tints[entry * 3 + k]) / 127.0
    }).sum())
}
