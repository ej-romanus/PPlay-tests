//! A network that draws lines crisper than the film has them now and then takes a shade beside a line for the line's own blur, and draws it as part of the line. So what it made is
//! compared with the film: made small again and as blurred as the film is, it has to be the film. What is missing is given back (`shaders/drawn.hlsl`). For that the film's blur has
//! to be known, and how much of what it shows is only noise. Both are found here.

/// `blur` is how wide the bell is that makes ours as soft as the film, in dots of the film, and `noise` how much a dot differs from those around it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Fit { pub blur: f32, pub noise: f32 }
impl Fit {
    pub fn any(&self) -> bool { self.blur > 0.0 }
    /// An old, soft film isn't equally soft all over, and its lines fade out further than a bell. What a wider one explains is no shade that the network left out but the film's own
    /// haze, and stays out. A crisp film has none of that, and there every shade counts.
    pub fn widest(&self) -> f32 { self.blur * (1.0 + 0.6 * (2.0 * self.blur - 1.5).clamp(0.0, 1.0)) }
    /// A film is about as soft from one picture to the next. Another scene may not be, and is believed at once.
    pub fn settled(before: Fit, now: Fit) -> Fit {
        if !before.any() || !now.any() { return if now.any() { now } else { before } }
        if (now.blur - before.blur).abs() > 0.2 || now.noise > before.noise * 2.0 + 0.001 || before.noise > now.noise * 2.0 + 0.001 { return now }
        Fit { blur: before.blur + (now.blur - before.blur) / 4.0, noise: before.noise + (now.noise - before.noise) / 4.0 }
    }
}

/// How bold lines get. From one side of an edge to the other it is `narrow` dots of the large picture, the edge gets at most `most` times as steep, one that is softer than `soft`
/// dots is meant to be soft, and a dark line gets deeper by the share `deep` of what it differs from its surroundings, or paler.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lines { pub narrow: f32, pub most: f32, pub soft: f32, pub deep: f32 }
impl Lines {
    /// For the places of the slider, from as drawn (-2) to boldest (2).
    pub fn of(bold: i32) -> Lines {
        let (narrow, most, soft, deep) = match bold.clamp(-2, 2) {
            -2 => (1.6, 4.0, 2.9, -0.16),
            -1 => (1.3, 4.0, 2.9, -0.08),
            1 => (1.0, 4.0, 2.9, 0.07),
            2 => (0.9, 5.0, 3.1, 0.15),
            _ => (1.1, 4.0, 2.9, 0.0),
        };
        Lines { narrow, most, soft, deep }
    }
}
/// The network for anime. It is the same one for all places of the slider, and they only finish its lines in another way.
const DRAWS_LINES: &str = "ArtCNN_C4F16_Anime";
/// Which network a name stands for, and which place of the slider where it is the one for anime.
pub fn named(name: &str) -> (&str, Option<i32>) {
    let name = name.strip_suffix(".glsl").unwrap_or(name);
    let bold = name.strip_prefix(DRAWS_LINES).and_then(|rest| match rest { "_S2" => Some(-2), "_S1" => Some(-1), "" => Some(0), "_B1" => Some(1), "_B2" => Some(2), _ => None });
    (if bold.is_some() { DRAWS_LINES } else { name }, bold)
}

const LEAST: f32 = 0.2;
const STEP: f32 = 0.075;
/// As many blurs are tried, and none looks further than that.
const STEPS: usize = 20;
pub const REACH: usize = 6;

/// A bell with its middle first. All of it together is 1.
pub fn bell(wide: f32, reach: usize) -> [f32; 8] {
    let mut out = [0.0; 8];
    for (i, v) in out.iter_mut().enumerate().take(reach + 1) { *v = (-((i * i) as f32) / (2.0 * wide * wide)).exp() }
    let sum = out[0] + 2.0 * out[1..].iter().sum::<f32>();
    out.map(|v| v / sum)
}
pub fn blurred(a: &[f32], w: usize, h: usize, wide: f32, reach: usize, spare: &mut [f32], out: &mut [f32]) {
    let k = bell(wide, reach);
    // Beyond its edge a picture goes on as it ends.
    for (from, to) in a.chunks_exact(w).zip(spare.chunks_exact_mut(w)).take(h) {
        for (to, from) in to.iter_mut().zip(from) { *to = k[0] * from }
        for (i, k) in k.iter().enumerate().take(reach + 1).skip(1) {
            for x in 0..i.min(w) { to[x] += k * (from[x.saturating_sub(i)] + from[(x + i).min(w - 1)]) }
            for x in w.saturating_sub(i).max(i)..w { to[x] += k * (from[x - i] + from[w - 1]) }
            if w > 2 * i { for ((to, a), b) in to[i..w - i].iter_mut().zip(&from[..w - 2 * i]).zip(&from[2 * i..]) { *to += k * (a + b) } }
        }
    }
    for (y, to) in out.chunks_exact_mut(w).enumerate().take(h) {
        for (to, from) in to.iter_mut().zip(&spare[y * w..]) { *to = k[0] * from }
        for (i, k) in k.iter().enumerate().take(reach + 1).skip(1) {
            let (above, below) = (&spare[y.saturating_sub(i) * w..][..w], &spare[(y + i).min(h - 1) * w..][..w]);
            for ((to, a), b) in to.iter_mut().zip(above).zip(below) { *to += k * (a + b) }
        }
    }
}

/// The busiest field of a picture, and what ours became there, as small as the film.
#[derive(Clone, Debug, Default)]
pub struct Field { pub w: usize, pub h: usize, pub film: Vec<f32>, pub ours: Vec<f32>, pub noise: f32 }
/// How large that field is at most.
pub const FIELD: (usize, usize) = (384, 216);
/// Where the noise is looked at: every so many dots.
pub const APART: usize = 11;
/// The middle one of all differences between a dot and those around it.
pub fn middle(all: &mut [f32]) -> f32 { let half = all.len() / 2; if all.is_empty() { 0.0 } else { *all.select_nth_unstable_by(half, f32::total_cmp).1 } }

/// Which bell makes ours the film there. This one takes some milliseconds.
pub fn measure(field: &Field) -> Fit {
    let (w, h) = (field.w, field.h);
    if w < 64 || h < 64 || field.film.len() < w * h || field.ours.len() < w * h { return Fit::default() }
    let (mut spare, mut soft, mut near) = (vec![0.0; w * h], vec![0.0; w * h], vec![0.0; w * h]);
    let mut far = [-1.0f32; STEPS];
    let mut off = |i: i32| {
        if !(0..STEPS as i32).contains(&i) { return f32::INFINITY }
        let i = i as usize;
        if far[i] >= 0.0 { return far[i] }
        blurred(&field.ours, w, h, LEAST + STEP * i as f32, REACH, &mut spare, &mut soft);
        for (soft, film) in soft.iter_mut().zip(&field.film) { *soft -= film }
        blurred(&soft, w, h, 0.8, 2, &mut spare, &mut near);
        far[i] = (4..h - 4).map(|y| f64::from(near[y * w + 4..(y + 1) * w - 4].iter().map(|v| v * v).sum::<f32>())).sum::<f64>() as f32;
        far[i]
    };
    // It gets better up to the right one and then worse again, so not all are tried.
    let mut best = 1;
    for i in (1..STEPS as i32).step_by(3) { if off(i) < off(best) { best = i } }
    for i in [best - 2, best - 1, best + 1, best + 2] { if off(i) < off(best) { best = i } }
    Fit { blur: LEAST + STEP * best as f32, noise: field.noise }
}

/// A few dots from all over a picture, by which another scene is told from the same one going on.
pub const SPOTS: (usize, usize) = (32, 18);
pub fn is_cut(before: &[f32], now: &[f32]) -> bool { before.iter().zip(now).map(|(a, b)| (a - b).abs()).sum::<f32>() > 0.06 * (SPOTS.0 * SPOTS.1) as f32 }
