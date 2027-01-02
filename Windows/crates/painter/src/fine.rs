//! The numbers for `finer.rs`, which were fitted to films.

/// What light and colour from 0 to 1 are in steps of ten bits.
pub const LIGHT: f32 = 876.0;
pub const COLOUR: f32 = 896.0;

/// As finer.hlsl takes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Soft {
    /// Where the first dot of the screen lies among the blocks, and how far the next is.
    pub start: [f32; 2], pub by: [f32; 2],
    /// How much of light goes to a dot of colour: one dot before it, its own, and one after it.
    pub over: [f32; 4], pub down: [f32; 4],
    /// Makes light as soft as colour is on this screen (each axis independently), and then as soft as the nine dots around one.
    pub near_across: [f32; 4], pub near_down: [f32; 4], pub wide_across: [f32; 4], pub wide_down: [f32; 4],
    pub scale: [f32; 2],
    /// `more` is how much more colour gets where it is too soft, `sharp` the same for what is finest of all, and `instead` how much of colour's own finest detail light's takes the place
    /// of. `most` is the most that changes, of 1023. `least` is fine detail that is too little to tell, and `trust` how soon the two are taken to go together, once they do by more than
    /// `go` of 1. `damp` damps large slopes on noisy edges, `comp`/`bg` drive dual-scale HDR compression recovery.
    pub more: f32, pub sharp: f32, pub instead: f32, pub most: f32, pub least: f32, pub trust: f32, pub go: f32, pub damp: f32, pub comp: f32, pub bg: f32,
    pub from: [i32; 2], pub size: [i32; 2], pub tint_from: [i32; 2], pub tint_size: [i32; 2], pub one_dot: [f32; 2], pub one_tint: [f32; 2],
    /// Zero-point shift from raw film codes into screen-aligned ten-bit steps for dual-scale HDR (`[code[1]*LIGHT - 0.5*LIGHT, code[3]*COLOUR]`).
    pub offset: [f32; 2], pub pad: [f32; 2],
}
impl Soft {
    /// As for other drawn films, only that light counts in one, and not its finest detail by itself. With twice as much of `more` colour goes too far beyond what is around it
    /// (31 December).
    pub const LED: Soft = Soft { start: [0.0; 2], by: [0.0; 2], over: [0.0; 4], down: [0.0; 4], near_across: [0.0; 4], near_down: [0.0; 4], wide_across: [0.0; 4], wide_down: [0.0; 4],
        scale: [0.0; 2], more: 0.5, sharp: 0.0, instead: 0.0, most: 0.0, least: 10.0, trust: 4.0, go: 0.0, damp: 0.0, comp: 0.0, bg: 0.0,
        from: [0; 2], size: [0; 2], tint_from: [0; 2], tint_size: [0; 2], one_dot: [0.0; 2], one_tint: [0.0; 2], offset: [0.0; 2], pad: [0.0; 2] };
    fn axis(step: f64, grows: bool) -> ([f32; 4], [f32; 4]) {
        const LARGER: [[f64; 3]; 6] = [[0.4, 0.5118, -0.0399], [0.5, 0.4073, -0.0573], [0.6, 0.3369, -0.0609], [0.7, 0.2630, -0.0542], [0.7934, 0.2046, -0.0453], [0.9, 0.1549, -0.0366]];
        const SMALLER: [[f64; 3]; 8] = [[1.0, 0.3270, -0.0372], [1.11, 0.3334, -0.0616], [1.25, 0.3059, -0.0671], [1.4, 0.2707, -0.0652], [1.5868, 0.2307, -0.0603], [1.8, 0.1904, -0.0494], [2.0, 0.1664, -0.0423],
            [2.4, 0.1518, -0.0378]];
        let all: &[[f64; 3]] = if grows { &LARGER } else { &SMALLER };
        let step = step.clamp(all[0][0], all[all.len() - 1][0]);
        let at = all.iter().position(|fit| fit[0] >= step).unwrap_or(0);
        let (a, b) = (all[at.saturating_sub(1)], all[at]);
        let part = if b[0] > a[0] { (step - a[0]) / (b[0] - a[0]) } else { 0.0 };
        let (beside, two) = ((a[1] + (b[1] - a[1]) * part) as f32, (a[2] + (b[2] - a[2]) * part) as f32);
        let middle = 1.0 - 2.0 * (beside + two);
        ([middle, beside, two, 0.0], [(middle + 2.0 * beside) / 3.0, (middle + beside + two) / 3.0, (beside + 2.0 * two) / 3.0, 0.0])
    }
    /// How soft colour is along each axis depends on how many dots of the film there are for one of the screen.
    fn of(step: [f64; 2], grows: bool) -> Soft {
        let (near_across, wide_across) = Soft::axis(step[0], grows && step[0] < 1.0);
        let (near_down, wide_down) = Soft::axis(step[1], grows && step[1] < 1.0);
        Soft { near_across, near_down, wide_across, wide_down, ..Soft::LED }
    }
    /// In a film with real people, cloth of two colours can be equally light. Red then changes a lot with next to nothing in light, and the grain in light, which colour never had, becomes
    /// teeth of red and green along the edge. So there the two have to go together before anything is done, and large slopes where light doesn't explain colour are damped by slope squared.
    fn kept_from_grain(self) -> Soft { Soft { go: 0.2, trust: 4.0, damp: 2.0, ..self } }
    /// In 1080p a dot of colour is six of this screen's, so more of it is missing. HDR downscaling uses the dual-scale guided path (`comp`/`bg`, `most = 120`).
    pub fn of_hdr(step: [f64; 2], grows: bool, sharper: f32, is_drawn: bool) -> Soft {
        let (more, sharp, least, trust) = if grows { (1.5, 4.0, 10.0, 6.5) } else { (1.0, 3.0, 3.0, 10.0) };
        let soft = if !grows {
            Soft { more, least, trust, most: 120.0, instead: 1.0, sharp: sharp * sharper, comp: ((sharper - 1.0) / 0.30).clamp(0.0, 1.0), bg: 1.3, ..Soft::of(step, false) }
        } else {
            Soft { more, least, trust, most: 60.0, instead: 1.0, sharp: sharp * sharper, ..Soft::of(step, true) }
        };
        if is_drawn { soft } else { soft.kept_from_grain() }
    }
    /// Ordinary films keep more of their colour, and less of it is wrong. Smaller blocks and a smaller share do most for them, and in 4K half of that.
    pub fn of_ordinary(step: [f64; 2], grows: bool, sharper: f32, is_drawn: bool) -> Soft {
        let is_fine = step[0] > 1.0 && step[1] > 1.0;
        let soft = Soft { more: 1.0, sharp: if is_fine { 1.0 } else { 2.0 }, instead: if is_fine { 0.25 } else { 0.5 }, least: 10.0, trust: 4.0, most: 60.0, ..Soft::of(step, grows) };
        // With more of light's, more of its own goes as well. For HDR that is all of it from the start.
        if is_drawn { Soft { sharp: soft.sharp * sharper, instead: soft.instead * sharper.clamp(1.0, 2.0), ..soft } } else { soft.kept_from_grain() }
    }
}

/// As finer.hlsl takes it: how strong a wave has to be to keep about half, squared, in rows of eight from the coarsest wave on.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waves { pub weak: [[f32; 4]; 16], pub least: f32, pub more: f32, pub end: f32, pub none: f32 }
/// Strengths are of waves in 64ths.
const PART: f32 = 1.0 / 4096.0;
impl Waves {
    /// In steps of ten bits, for waves of up to a tenth, a fifth, a third of the finest that there is, and beyond.
    pub fn new(strength: f64, is_hdr: bool) -> Waves {
        let weak = |across: usize, down: usize| {
            let fine = ((down * down + across * across) as f64).sqrt();
            let weak = strength * if fine < 1.6 { 5.6 } else if fine < 3.2 { 7.0 } else if fine < 5.2 { 10.0 } else { 21.0 };
            // Never nothing, or an even area would be 0 divided by 0.
            ((weak * weak) as f32 * PART).max(1e-4)
        };
        // Strong ones get a twentieth more. In ordinary films that ends with the edges of white words, which would get a halo. In HDR it doesn't, because sparks and stars are what needs it
        // most.
        Waves { weak: std::array::from_fn(|row| std::array::from_fn(|k| weak(row % 2 * 4 + k, row / 2))), least: 0.1, more: 0.045, end: if is_hdr { 0.0 } else { 1.0 / (160.0 * 160.0 * PART) }, none: 0.0 }
    }
    /// How much of it a film gets: half for one with so many bits that little was left behind, all of it for a stream. `sharper` says which it is.
    pub fn strength(sharper: f32, is_hdr: bool, grows: bool) -> f64 {
        let (most, whole) = if is_hdr { (2.3, 0.7) } else { (3.0, if grows { 1.0 } else { 0.6 }) };
        whole * (0.5 + 0.5 * ((f64::from(sharper) - 1.0) / (most - 1.0)).clamp(0.0, 1.0))
    }
}
