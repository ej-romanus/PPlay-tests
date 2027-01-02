//! Which of a few networks a film gets here: the largest that is done in time, and a smaller one when it turns out not to be.

/// After `Adaptive` in Engine/PlaybackPolicy.h. Asked once a second while the film plays, and not while it jumps or waits for the net.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pace { pressure: u32, stable: u32, cooldown: u32 }

/// How much of the time between two pictures to spend on one, as on the Mac (PicturePlan.allowance). The rest is for everything else, and for a quiet fan.
const SPENT: f64 = 0.7;

impl Pace {
    /// More than this for three looks in a row is too much.
    pub const MOST: f64 = 0.93;
    /// How much of a picture's time is used. As long as some pictures are there before their time and none came too late, a few slow seconds are no reason for
    /// a smaller one. They aren't time to spare either.
    pub fn used(took: f64, time: f64, waiting: u32, late: u32) -> f64 {
        let used = took / time.max(0.1);
        if waiting >= 2 && late == 0 { used.min(Pace::MOST) } else { used }
    }
    /// - `next`: how much of the time the next larger one would take, as far as anyone knows. One that won't fit isn't tried, or it would come and go.
    pub fn choose(&mut self, level: usize, most: usize, used: f64, late: u32, next: Option<f64>) -> usize {
        if self.cooldown > 0 { self.cooldown -= 1; return level }
        self.pressure = if used > Pace::MOST || late >= 2 { self.pressure + 1 } else { 0 };
        self.stable = if used > 0.0 && used < 0.46 && late == 0 { self.stable + 1 } else { 0 };
        if self.pressure >= 3 {
            *self = Pace { cooldown: 8, ..Pace::default() };
            return level.saturating_sub(1);
        }
        if self.stable >= 30 {
            if level >= most || next.is_some_and(|next| next > SPENT) { self.stable = 30; return level }
            *self = Pace { cooldown: 12, ..Pace::default() };
            return level + 1;
        }
        level
    }
}

/// The same work with less of it, the lightest first and this one last. The names are those of the shader files, without what they end with.
pub fn ladder(name: &str) -> Vec<&'static str> {
    let name = plain(name);
    let Some(own) = super::model::Model::names().find(|one| *one == name) else { return Vec::new() };
    let known = |name: String| super::model::Model::names().find(|one| *one == name);
    // PPlay's own are there twice: as large as the Mac has them for its neural engine, and as small as its shaders.
    match own {
        "PPlay_Film" | "ArtCNN_C4F16_Film" => return vec!["ArtCNN_C4F16_Film", "PPlay_Film"],
        "PPlay_Anime" => return vec!["ArtCNN_C4F16_Anime", "PPlay_Anime"],
        // All places of the slider "Lines" are one network there, and only the finish of its lines differs.
        _ if own.starts_with("ArtCNN_C4F16_Anime") => return vec![own, "PPlay_Anime"],
        _ => {}
    }
    if let Some((start, size)) = own.starts_with("Anime4K").then(|| own.rsplit_once('_')).flatten() {
        let sizes = ["S", "M", "L", "VL", "UL"];
        let place = sizes.iter().position(|one| *one == size).unwrap_or(0);
        // What the smallest makes isn't the same any more.
        return (1.min(place)..=place).filter_map(|size| known(format!("{start}_{}", sizes[size]))).collect();
    }
    for (heavy, light) in [("ArtCNN_C4F32", "ArtCNN_C4F16"), ("CuNNy-8x32", "CuNNy-4x16"), ("nns128", "nns64")] {
        if own.contains(heavy) && !own.contains("_Chroma") { return known(own.replace(heavy, light)).into_iter().chain([own]).collect() }
    }
    vec![own]
}

pub fn plain(name: &str) -> &str { name.strip_suffix(".glsl").unwrap_or(name) }

/// Where to begin: the largest that is done within this much of a picture's time, and the smallest where none is.
pub fn begins(took: &[f64], time: f64) -> usize { (0..took.len()).rev().find(|one| took[*one] <= time * SPENT).unwrap_or(0) }

#[cfg(test)]
mod tests {
    use super::*;

    /// As in Tests/PlaybackPolicyTests: three looks are too much, thirty calm ones are enough.
    #[test]
    fn goes_down_soon_and_up_late() {
        let (mut pace, mut level) = (Pace::default(), 3);
        for _ in 0..3 { level = pace.choose(level, 3, 1.2, 2, None) }
        assert_eq!(level, 2);
        for _ in 0..37 { level = pace.choose(level, 3, 0.28, 0, None) }
        assert_eq!(level, 2);
        level = pace.choose(level, 3, 0.28, 0, None);
        assert_eq!(level, 3);
        let after = |took: f64, waiting, late, looks| { let (mut one, mut set) = (Pace::default(), 2);
            for _ in 0..looks { set = one.choose(set, 3, Pace::used(took * 0.95, 33.3, waiting, late), 0, None) } set };
        assert!(after(32.9, 4, 0, 10) == 2 && after(32.9, 2, 0, 60) == 2 && after(40.0, 4, 0, 60) == 2);
        assert!(after(32.9, 0, 0, 10) == 1 && after(32.9, 1, 0, 10) == 1 && after(32.9, 4, 1, 10) == 1);
        assert_eq!(after(10.0, 4, 0, 31), 3);
    }

    #[test]
    fn what_will_not_fit_is_not_tried() {
        let (mut pace, mut level) = (Pace::default(), 0);
        for _ in 0..300 { level = pace.choose(level, 1, 0.2, 0, Some(1.1)) }
        assert_eq!(level, 0);
        level = pace.choose(level, 1, 0.2, 0, Some(0.5));
        assert_eq!(level, 1);
        // And the smallest stays, however slow it is.
        for _ in 0..100 { level = pace.choose(level, 1, 3.0, 5, None) }
        assert_eq!(level, 0);
    }

    #[test]
    fn ladders() {
        assert_eq!(ladder("ArtCNN_C4F16_Film.glsl"), ["ArtCNN_C4F16_Film", "PPlay_Film"]);
        assert_eq!(ladder("ArtCNN_C4F16_Anime_B2.glsl"), ["ArtCNN_C4F16_Anime_B2", "PPlay_Anime"]);
        assert_eq!(ladder("ArtCNN_C4F32_DS.glsl"), ["ArtCNN_C4F16_DS", "ArtCNN_C4F32_DS"]);
        assert_eq!(ladder("ArtCNN_C4F32_Chroma.glsl"), ["ArtCNN_C4F32_Chroma"]);
        assert_eq!(ladder("CuNNy-8x32-DS.glsl"), ["CuNNy-4x16-DS", "CuNNy-8x32-DS"]);
        assert_eq!(ladder("nnedi3-nns128-win8x4.glsl"), ["nnedi3-nns64-win8x4", "nnedi3-nns128-win8x4"]);
        assert_eq!(ladder("Anime4K_Restore_CNN_Soft_VL.glsl"), ["Anime4K_Restore_CNN_Soft_M", "Anime4K_Restore_CNN_Soft_L", "Anime4K_Restore_CNN_Soft_VL"]);
        assert_eq!(ladder("Anime4K_Upscale_CNN_x2_S.glsl"), ["Anime4K_Upscale_CNN_x2_S"]);
        assert!(ladder("ravu-zoom-ar-r3.glsl").is_empty());
        assert_eq!((begins(&[5.0, 20.0], 41.7), begins(&[5.0, 35.0], 41.7), begins(&[50.0, 90.0], 41.7)), (1, 0, 0));
    }
}
