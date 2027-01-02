//! Some studios move red and blue away from green by a part of a dot, everywhere in the picture, for the look of a lens: Frieren has red 0.45 dots further right and down. Beside every
//! line that leaves pink on one side and blue on the other, and enlarging makes it wider. Here it is found.

/// What a film stores of colour is half as large as its light, so of the finest edges only two thirds of a shift are left to see. That was measured with pictures without one that
/// were shifted by a known part of a dot and stored that way.
const KEPT: f32 = 1.5;

/// How far red and blue lie from green, in dots of the film, to the right and down.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Shift { pub red: [f32; 2], pub blue: [f32; 2] }
impl Shift {
    pub fn any(&self) -> bool { *self != Shift::default() }
    fn all(&self) -> [f32; 4] { [self.red[0], self.red[1], self.blue[0], self.blue[1]] }
    pub fn apart(&self, other: &Shift) -> f32 { self.all().iter().zip(other.all()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max) }
    /// Less than a seventh of a dot between two answers is chance.
    fn is_like(&self, other: &Shift) -> bool { self.any() == other.any() && self.apart(other) <= 0.15 }
    fn along(&self, other: &Shift) -> f32 { self.all().iter().zip(other.all()).map(|(a, b)| a * b).sum() }
}

/// The middle of the picture is looked at, in fields, and each has its say. So a bright lamp doesn't decide for all.
pub const WIDE: usize = 960;
pub const HIGH: usize = 540;
const ACROSS: usize = 5;
const DOWN: usize = 3;

/// Fine detail of one colour: a little softer, and then what stands out.
fn detail(a: &mut [f32], w: usize, h: usize, b: &mut Vec<f32>) {
    // A bell 1.2 dots wide.
    const T: [f32; 4] = [0.33268, 0.23509, 0.08295, 0.01462];
    b.clear();
    b.resize(w * h, 0.0);
    for y in 0..h { for x in 3..w - 3 { let at = y * w + x; b[at] = T[0] * a[at] + T[1] * (a[at - 1] + a[at + 1]) + T[2] * (a[at - 2] + a[at + 2]) + T[3] * (a[at - 3] + a[at + 3]) } }
    for at in 3 * w..(h - 3) * w { a[at] = T[0] * b[at] + T[1] * (b[at - w] + b[at + w]) + T[2] * (b[at - 2 * w] + b[at + 2 * w]) + T[3] * (b[at - 3 * w] + b[at + 3 * w]) }
    b.fill(0.0);
    for y in 4..h - 4 { for at in y * w + 4..(y + 1) * w - 4 { b[at] = a[at - 1] + a[at + 1] + a[at - w] + a[at + w] - 4.0 * a[at] } }
}

/// The middle of a picture: light, and for every four dots of it blue and red, all of them as they are once they are numbers from 0 to 1 and around 0.
pub struct Middle<'a> { pub w: usize, pub h: usize, pub light: &'a [f32], pub tint: &'a [[f32; 2]] }

/// None where the picture has too few edges to tell, and no shift where it has none. `mix` is how colour goes into the three: red's into red, blue's and red's out of green, blue's into
/// blue.
pub fn measure(film: &Middle, mix: [f32; 4]) -> Option<Shift> {
    let (w, h) = (film.w, film.h);
    if w < 320 || h < 180 || w % 2 == 1 || h % 2 == 1 || film.light.len() < w * h || film.tint.len() < w * h / 4 { return None }
    let mut part = [vec![0f32; w * h], vec![0f32; w * h], vec![0f32; w * h]];
    let half = w / 2;
    for y in 0..h {
        // Colour lies on the left one of two dots, and between two rows.
        let row = y / 2;
        let other = if y & 1 == 1 { (row + 1).min(h / 2 - 1) } else { row.saturating_sub(1) };
        let (near, far) = (&film.tint[row * half..][..half], &film.tint[other * half..][..half]);
        for x in 0..w {
            let (at, next) = (x / 2, (x / 2 + (x & 1)).min(half - 1));
            let [blue, red] = [0, 1].map(|k| 0.375 * (near[at][k] + near[next][k]) + 0.125 * (far[at][k] + far[next][k]));
            let light = film.light[y * w + x];
            (part[0][y * w + x], part[1][y * w + x], part[2][y * w + x]) = (light + red * mix[0], light - blue * mix[1] - red * mix[2], light + blue * mix[3]);
        }
    }
    let mut spare = Vec::new();
    for part in &mut part { detail(part, w, h, &mut spare); std::mem::swap(part, &mut spare) }
    let [red, green, blue] = &part;
    let mut said: Vec<[f32; 4]> = Vec::new();
    for j in 0..DOWN { for i in 0..ACROSS {
        // The least squares of colour = k * (green moved by a little), for both at once: green, and how it rises to the right and down.
        let (x0, x1, y0, y1) = ((i * w / ACROSS).max(5), ((i + 1) * w / ACROSS).min(w - 5), (j * h / DOWN).max(5), ((j + 1) * h / DOWN).min(h - 5));
        let mut all = [0f64; 12];
        for y in y0..y1 {
            let mut row = [0f32; 12];
            for at in y * w + x0..y * w + x1 {
                let (g, gx, gy, r, b) = (green[at], (green[at - 1] - green[at + 1]) / 2.0, (green[at - w] - green[at + w]) / 2.0, red[at], blue[at]);
                let add = [g * g, g * gx, g * gy, gx * gx, gx * gy, gy * gy, r * g, r * gx, r * gy, b * g, b * gx, b * gy];
                for (row, add) in row.iter_mut().zip(add) { *row += add }
            }
            for (all, row) in all.iter_mut().zip(row) { *all += f64::from(row) }
        }
        let dots = ((x1 - x0) * (y1 - y0)).max(1) as f64;
        // Nothing but flat colour.
        if all[0] / dots < 0.004 * 0.004 { continue }
        let a = [[all[0], all[1], all[2]], [all[1], all[3], all[4]], [all[2], all[4], all[5]]];
        let of = |m: &[[f64; 3]; 3]| {
            m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
        };
        let whole = of(&a);
        // Edges that all run one way say nothing of how far it is along them.
        if whole.is_nan() || whole <= 1e-3 * a[0][0] * a[1][1] * a[2][2] { continue }
        let (mut way, mut is_like) = ([0f32; 4], true);
        for k in 0..2 {
            let parts: [f64; 3] = std::array::from_fn(|c| of(&std::array::from_fn(|y| std::array::from_fn(|x| if x == c { all[6 + k * 3 + y] } else { a[y][x] }))) / whole);
            // Or that colour has other edges than green here.
            is_like &= parts[0] > 0.3;
            (way[2 * k], way[2 * k + 1]) = (KEPT * (parts[1] / parts[0]) as f32, KEPT * (parts[2] / parts[0]) as f32);
        }
        if is_like { said.push(way) }
    } }
    if said.len() < 5 { return None }
    // Fields have to agree on it, three of five, or nearly all have to point the same way and half of them be near. A field with few edges is often far off by itself, though the whole is
    // plain to see. In 910 pictures of 52 anime and cartoons the first found 73 and both together 95. Each of the 22 has less colour beside its lines once it is put back, up to 38% less,
    // and in the shows that have none not one more is found.
    let each: [f32; 4] = std::array::from_fn(|k| crate::kept::middle(&mut said.iter().map(|one| one[k]).collect::<Vec<_>>()));
    let of = |v: &[f32; 4]| Shift { red: [v[0], v[1]], blue: [v[2], v[3]] };
    let all = of(&each);
    let mut off: Vec<f32> = said.iter().map(|one| of(one).apart(&all)).collect();
    off.sort_by(f32::total_cmp);
    let far = all.apart(&Shift::default());
    let same = said.iter().filter(|one| of(one).along(&all) > 0.4 * all.along(&all)).count();
    let agree = off[(off.len() * 3 - 1) / 5] <= (0.35 * far).max(0.1) || (off[(off.len() - 1) / 2] <= 0.5 * far && same * 20 >= off.len() * 17);
    Some(if (0.2..1.5).contains(&far) && agree { all } else { Shift::default() })
}

/// Steps of 255 between two pictures, on average, when the second is of another shot.
const NEW: f32 = 12.0;
/// So many pictures into a shot, one answer is enough.
const EARLY: u32 = 24;
/// Some films have it in all their shots and some only in a few, so each shot is looked at by itself.
#[derive(Default)]
pub struct Watch { before: Vec<f32>, since: u32, shot: u32, now: Shift, /// What the last answer said, if that was something new in the middle of a shot, and when the next picture is asked.
    other: Option<Shift>, again: u32 }
impl Watch {
    pub fn shift(&self) -> Shift { self.now }
    /// Which shot it is in. An answer takes some milliseconds, and the next shot can have begun by then.
    pub fn shot(&self) -> u32 { self.shot }
    /// Whether this picture should be measured: the first of a shot, two soon after it, which may have begun with a flash, and then one now and then. By a few dots from all over it.
    pub fn wants(&mut self, spots: &[f32]) -> bool {
        let far: f32 = self.before.iter().zip(spots).map(|(a, b)| (a - b).abs()).sum::<f32>() * 255.0;
        if self.before.len() != spots.len() || far > NEW * spots.len() as f32 { (self.since, self.other) = (0, None); self.shot = self.shot.wrapping_add(1) }
        self.before.clear();
        self.before.extend_from_slice(spots);
        let at = self.since;
        self.since += 1;
        at == 0 || at == 3 || at == 12 || at % 96 == 48 || (self.other.is_some() && at == self.again)
    }
    /// It stays as it is while answers are alike, so that colours don't move as long as a shot goes on. Later in a shot a flash, or something out of focus that goes by, can hide it for a
    /// moment, so there two pictures have to say the same before anything changes.
    pub fn add(&mut self, one: Shift, of: u32) {
        if of != self.shot { return }
        if one.is_like(&self.now) { self.other = None; return }
        if self.since <= EARLY || self.other.is_some_and(|other| one.is_like(&other)) { (self.now, self.other) = (one, None); return }
        (self.other, self.again) = (Some(one), self.since + 6);
    }
}
