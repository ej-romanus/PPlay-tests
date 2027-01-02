//! What Dolby Vision says about each picture, ready to calculate with: places are sums, and factors are plain numbers.

use std::sync::Arc;

/// The values for one picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Dolby {
    /// 5, 7 or 8, and 10 for AV1.
    pub profile: u8,
    /// What a player without Dolby Vision sees in it: 1 HDR10, 2 ordinary, 4 HLG, 0 nothing that makes sense.
    pub compatibility: u8,
    /// Stays the same `Arc` for as long as it says the same, so whoever made a table of it can keep the table.
    pub mapping: Arc<Mapping>,
    pub colour: DolbyColour,
    pub light: DolbyLight,
}

/// How the stored numbers become those of the film's makers, for light and both colours.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Mapping {
    /// How many bits the stored picture has, and the second layer, and the whole.
    pub base_bits: u8, pub layer_bits: u8, pub whole_bits: u8,
    pub curves: [Curve; 3],
    /// How the second layer is added. `None`: there is none, or it adds nothing.
    pub layer: Option<[Added; 3]>,
}
/// Goes from one place to the next, from 0 to 1, with one piece between each two.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Curve { pub places: Vec<f32>, pub pieces: Vec<Piece> }
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// a + b·x + c·x²
    Plain([f32; 3]),
    /// From all three numbers of a dot. For each order up to `order`: x, y, z, xy, xz, yz, xyz.
    Mixed { order: u8, constant: f32, factors: [[f32; 7]; 3] },
}
/// How the difference in the second layer is read, which Dolby calls NLQ. Places as in [`Curve`].
///
/// With `far` as the whole steps between a number of the second layer (0 to 2^`layer_bits` - 1) and `offset` · 2^`layer_bits`, what is added to the
/// bent base picture is 0 for no step, and else ±min((far - ½) · `slope` + `threshold`, `most`), which goes from 0 to 1 like the picture.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Added { pub offset: f32, pub most: f32, pub slope: f32, pub threshold: f32, /// Where in the base picture it holds.
    pub from: f32, pub to: f32 }

/// From the mapped numbers to light of three colours. Rows first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DolbyColour {
    pub to_lms: [[f32; 3]; 3], pub offset: [f32; 3],
    /// Already multiplied with what makes BT.2020 of it.
    pub to_rgb: [[f32; 3]; 3],
    pub is_full: bool,
}

/// How bright it is, and how it should look on a darker screen. Brightness in PQ, from 0 to 1.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DolbyLight {
    /// The display that it was made on.
    pub source_least: f32, pub source_most: f32,
    /// This picture: level 1.
    pub least: f32, pub most: f32, pub average: f32,
    /// Level 2 and 8: for a display of `target`, slope, offset, power, chroma weight, saturation, mid contrast.
    pub trims: Vec<Trim>,
    /// Level 5: black bars, in dots of the picture: left, right, top, bottom.
    pub bars: Option<[u16; 4]>,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Trim { pub target: f32, pub slope: f32, pub offset: f32, pub power: f32, pub chroma: f32, pub saturation: f32, pub contrast: f32 }

/// From Dolby's three kinds of light to red, green and blue of BT.2020, both linear. [`DolbyColour::to_rgb`] has it in it already.
pub const LMS_TO_RGB: [[f64; 3]; 3] = [
    [3.064396767855625, -2.165961226711146, 0.1015574148869036],
    [-0.6561313054026155, 1.7855694129834121, -0.1294395103014704],
    [0.017360633500538487, -0.047244531564539943, 1.0298894699757705],
];

impl Curve {
    /// Nothing is bent between here and there.
    pub fn is_straight(&self) -> bool { self.pieces.iter().all(|piece| *piece == Piece::Plain([0.0, 1.0, 0.0])) }
    /// What holds at this place, with a place that lies within. Of two ends at the same place the later one counts.
    pub fn piece(&self, at: f32) -> Option<(usize, &Piece, f32)> {
        let (&first, &last) = (self.places.first()?, self.places.last()?);
        // Past either end it stays level.
        let at = at.max(first).min(last);
        let inner = self.places.get(1..self.pieces.len())?;
        let number = inner.iter().rposition(|end| at >= *end).map_or(0, |found| found + 1);
        Some((number, self.pieces.get(number)?, at))
    }
}

impl Piece {
    /// From the three numbers of a dot, of which `own` is the one that is made. All lie within their curves already.
    pub fn of(&self, own: f32, dot: [f32; 3]) -> f32 {
        match self {
            Piece::Plain([a, b, c]) => a + own * (b + own * c),
            Piece::Mixed { order, constant, factors } => {
                let [x, y, z] = dot;
                let terms = [x, y, z, x * y, x * z, y * z, x * y * z];
                let mut powers = terms;
                let mut sum = *constant;
                for factors in factors.iter().take(*order as usize) {
                    for ((power, term), factor) in powers.iter_mut().zip(terms).zip(factors) { sum += factor * *power; *power *= term }
                }
                sum
            }
        }
    }
}

impl Mapping {
    /// The picture is used as it is stored.
    pub fn is_straight(&self) -> bool { self.layer.is_none() && self.curves.iter().all(Curve::is_straight) }
    /// The three numbers of a dot, each from 0 to 1, as the film's makers had them, before the second layer. The slow way, to compare others with.
    pub fn bend(&self, dot: [f32; 3]) -> [f32; 3] {
        let mut within = dot;
        for (value, curve) in within.iter_mut().zip(&self.curves) { if let Some((_, _, at)) = curve.piece(*value) { *value = at } }
        std::array::from_fn(|part| match self.curves[part].piece(dot[part]) {
            Some((_, piece, own)) => piece.of(own, within).clamp(0.0, 1.0),
            None => dot[part],
        })
    }
}

impl Added {
    /// What a number of the second layer adds, from -1 to 1.
    pub fn of(&self, code: u32, bits: u8) -> f32 {
        let far = code as f32 - (self.offset * (1u32 << bits) as f32).round();
        if far == 0.0 { return 0.0 }
        // The middle of the step it was rounded to.
        ((far.abs() - 0.5) * self.slope + self.threshold).min(self.most).min(1.0) * far.signum()
    }
}

/// Both layers of profile 7 put together with whole numbers, as `Engine/Apple/DolbyLayers.h` does it: the sums follow ETSI GS CCM 001. The graphics card does the
/// same; these are what it is measured against. The result has 12 bits, and for a screen 10.
pub mod layers {
    use super::{Mapping, Piece};

    /// Everything that depends on one number only, worked out ahead.
    pub struct Tables {
        /// Where each part of the first layer begins and ends, from 0 to 1.
        pub low: [f32; 3], pub high: [f32; 3],
        /// What the first layer becomes, in 12 bits, and what the second one adds.
        pub bent: Box<[[i16; 1024]; 3]>, pub rest: Box<[[i16; 1024]; 3]>,
        /// The colour depends on all three parts: 1 and which of `cross`, or 0.
        pub mixed: Box<[[u8; 1024]; 2]>,
        pub cross: [Vec<Piece>; 2],
        /// Every second picture has the opposite pattern.
        pub is_odd: bool,
    }

    fn within(v: i32, low: i32, high: i32) -> i32 { v.max(low).min(high) }
    /// Between four dots of the second layer, whose own are in the middle of four of the first.
    fn between(near: i32, beside: i32, above: i32, far: i32) -> i32 { (9 * near + 3 * beside + 3 * above + far + 8) >> 4 }
    /// The colours of both lie on the same corner, so every second one is there already. First down, then across.
    fn down(near: i32, far: i32) -> i32 { (192 * near + 64 * far + 128) >> 8 }
    fn across(c: [i32; 8]) -> i32 { within((22 * (c[0] + c[7]) + 94 * (c[1] + c[6]) - 524 * (c[2] + c[5]) + 2456 * (c[3] + c[4]) + 2048) >> 12, 0, 1023) }
    /// How bright the first layer is where a colour lies: three dots of each of two lines.
    pub fn centre(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 { (((a + 2 * b + c + 2) >> 2) + ((d + 2 * e + f + 2) >> 2) + 1) >> 1 }

    /// From 12 bits to the 10 that a screen gets. A pattern two dots wide keeps what is between them.
    pub fn fewer(v: i32, x: i32, y: i32, is_odd: bool, most: i32) -> i32 {
        let step = match (x & 1, y & 1) { (1, 1) => 1, (1, _) => 2, (_, 1) => 3, _ => 0 };
        within((v + if is_odd { 3 - step } else { step }) >> 2, 64, most)
    }

    impl Tables {
        /// For a first and a second layer of 10 bits, which all films have. `None` for others.
        pub fn new(mapping: &Mapping, is_odd: bool) -> Option<Tables> {
            if mapping.base_bits != 10 || (mapping.layer.is_some() && mapping.layer_bits != 10) { return None }
            let mut tables = Tables { low: [0.0; 3], high: [0.0; 3], bent: Box::new([[0; 1024]; 3]), rest: Box::new([[0; 1024]; 3]), mixed: Box::new([[0; 1024]; 2]),
                cross: [Vec::new(), Vec::new()], is_odd };
            for (part, curve) in mapping.curves.iter().enumerate() {
                (tables.low[part], tables.high[part]) = (*curve.places.first()?, *curve.places.last()?);
                if part > 0 { tables.cross[part - 1] = curve.pieces.clone() }
                for code in 0..1024 {
                    let (number, piece, at) = curve.piece(code as f32 / 1024.0)?;
                    match piece {
                        Piece::Mixed { .. } if part > 0 => tables.mixed[part - 1][code] = number as u8 + 1,
                        Piece::Mixed { .. } => return None,
                        Piece::Plain([a, b, c]) => {
                            let at = f64::from(at);
                            let value = (f64::from(*a) + at * (f64::from(*b) + at * f64::from(*c))) * 4096.0;
                            tables.bent[part][code] = (value.clamp(0.0, 4095.0) + 0.5).floor() as i16;
                        }
                    }
                    if let Some(layer) = &mapping.layer {
                        let added = layer[part].of(code as u32, 10) * 4096.0;
                        tables.rest[part][code] = (added.abs().floor().min(4095.0) * added.signum()) as i16;
                    }
                }
            }
            Some(tables)
        }

        /// What a colour becomes that depends on light and the other one too, in 12 bits.
        pub fn mix(&self, part: usize, which: usize, y: i32, u: i32, v: i32) -> i32 {
            let codes = [y, u, v];
            let dot: [f32; 3] = std::array::from_fn(|i| (codes[i] as f32 / 1024.0).max(self.low[i]).min(self.high[i]));
            let sum = self.cross[part][which].of(dot[part + 1], dot) * 4096.0 + 0.5;
            if sum > 0.0 { sum.min(4095.0) as i32 } else { 0 }
        }
        pub fn light(&self, y: i32, second: i32) -> i32 {
            within(i32::from(self.bent[0][within(y, 0, 1023) as usize]) + i32::from(self.rest[0][within(second, 0, 1023) as usize]), 0, 4095)
        }
        pub fn colour(&self, part: usize, y: i32, u: i32, v: i32, second: i32) -> i32 {
            let own = within(if part == 1 { v } else { u }, 0, 1023) as usize;
            let first = match self.mixed[part][own] { 0 => i32::from(self.bent[part + 1][own]), which => self.mix(part, which as usize - 1, y, u, v) };
            within(first + i32::from(self.rest[part + 1][within(second, 0, 1023) as usize]), 0, 4095)
        }

        /// Light at a dot of a picture of this size, in 10 bits. `first` and `second` read a dot of each layer.
        pub fn light_at(&self, first: impl Fn(i32, i32) -> i32, second: impl Fn(i32, i32) -> i32, (x, y): (i32, i32), (wide, high): (i32, i32)) -> i32 {
            let (near, row) = (x >> 1, y >> 1);
            let beside = within(near + if x & 1 == 1 { 1 } else { -1 }, 0, wide / 2 - 1);
            let over = within(row + if y & 1 == 1 { 1 } else { -1 }, 0, high / 2 - 1);
            let added = between(second(near, row), second(beside, row), second(near, over), second(beside, over));
            fewer(self.light(first(x, y), added), x, y, self.is_odd, 940)
        }
        /// Both colours. x and y count colours, and so do wide and high, which are those of the first layer.
        pub fn colour_at(&self, light: impl Fn(i32, i32) -> i32, first: impl Fn(i32, i32) -> [i32; 2], second: impl Fn(i32, i32) -> [i32; 2], (x, y): (i32, i32), (wide, high): (i32, i32)) -> [i32; 2] {
            let down_at = |x: i32| {
                let (x, near) = (within(x, 0, wide / 2 - 1), y >> 1);
                let (a, b) = (second(x, near), second(x, within(near + if y & 1 == 1 { 1 } else { -1 }, 0, high / 2 - 1)));
                [down(a[0], b[0]), down(a[1], b[1])]
            };
            let added = if x & 1 == 0 { down_at(x >> 1) } else {
                let c: [[i32; 2]; 8] = std::array::from_fn(|i| down_at((x >> 1) + i as i32 - 3));
                [across(c.map(|both| both[0])), across(c.map(|both| both[1]))]
            };
            let left = if x > 0 { 2 * x - 1 } else { 0 };
            let bright = centre(light(left, 2 * y), light(2 * x, 2 * y), light(2 * x + 1, 2 * y), light(left, 2 * y + 1), light(2 * x, 2 * y + 1), light(2 * x + 1, 2 * y + 1));
            let [u, v] = first(x, y);
            [fewer(self.colour(0, bright, u, v, added[0]), x + 1, y, self.is_odd, 960), fewer(self.colour(1, bright, u, v, added[1]), x + 1, y + 1, self.is_odd, 960)]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::layers::{Tables, centre, fewer};
    use super::*;

    /// Colours that depend on everything, light in three parts, and a second layer in steps of 1.5 of the 4096. As in scripts/converter-tests/DolbyLayers.cpp.
    fn film() -> Mapping {
        let mixed = |is_red: bool| {
            let mut factors = [[0.0; 7]; 3];
            for k in 0..21 { factors[k / 7][k % 7] = if k == 1 + usize::from(is_red) { 0.9 } else if k == 5 { 0.1 } else if k == 10 { -0.05 } else if k == 20 { 0.02 } else { 0.0 } }
            Curve { places: vec![0.0, 1023.0 / 1024.0], pieces: vec![Piece::Mixed { order: 3, constant: if is_red { -0.02 } else { 0.03 }, factors }] }
        };
        let light = Curve { places: [0.0, 0.0, 300.0, 1023.0].map(|code| code / 1024.0).to_vec(),
            pieces: vec![Piece::Plain([-3.0, 0.0, 0.0]), Piece::Plain([-0.0125, 0.9, 0.25]), Piece::Plain([-0.0145, 0.98, 0.0])] };
        Mapping { base_bits: 10, layer_bits: 10, whole_bits: 12, curves: [light, mixed(false), mixed(true)],
            layer: Some(std::array::from_fn(|part| Added { offset: (512 + part) as f32 / 1024.0, most: 0.125, slope: 1.5 / 4096.0, threshold: 0.0, from: 0.0, to: 1023.0 / 1024.0 })) }
    }

    #[test]
    fn of_two_ends_at_one_place_the_later_part_counts() {
        let film = film();
        assert_eq!(film.curves[0].piece(0.0).unwrap().0, 1);
        assert_eq!(film.curves[0].piece(0.5).unwrap().0, 2);
        assert_eq!(film.curves[0].piece(9.0).unwrap().2, 1023.0 / 1024.0);
        assert!(!film.is_straight() && Curve::default().piece(0.5).is_none());
    }

    #[test]
    fn straight_lines_leave_the_first_layer_as_it_is() {
        let mut plain = film();
        for curve in &mut plain.curves { *curve = Curve { places: vec![0.0, 1023.0 / 1024.0], pieces: vec![Piece::Plain([0.0, 1.0, 0.0])] } }
        for is_odd in [false, true] {
            let tables = Tables::new(&plain, is_odd).unwrap();
            for code in 64..=940 { for k in 0..4 { assert_eq!(fewer(tables.light(code, 512), k & 1, k >> 1, is_odd, 940), code) } }
        }
        let tables = Tables::new(&plain, false).unwrap();
        // Every step of the second one counts.
        assert_eq!([513, 514, 510, 522, 1023].map(|code| tables.rest[0][code]), [0, 2, -2, 14, 512]);
        assert_eq!(tables.rest[1][513], 0);
        for v in 400..404 { assert_eq!((0..4).map(|k| fewer(v, k & 1, k >> 1, false, 940)).sum::<i32>(), v) }
        plain.layer = None;
        assert!(plain.is_straight());
    }

    /// A film made the way a studio does: the picture in 12 bits, a first layer bent by the opposite of the curves, and what is missing in the second one.
    /// Together they have to come much closer to the picture than the first alone.
    #[test]
    fn both_layers_together_come_closer() {
        const W: i32 = 128;
        const H: i32 = 64;
        struct Plane(i32, Vec<i32>);
        impl Plane {
            fn new(w: i32, h: i32, of: impl Fn(i32, i32) -> i32) -> Plane { Plane(w, (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| of(x, y)).collect()) }
            fn at(&self, x: i32, y: i32) -> i32 { assert!(x >= 0 && x < self.0); self.1[(y * self.0 + x) as usize] }
        }
        let tables = Tables::new(&film(), false).unwrap();
        let light = Plane::new(W, H, |x, y| (1900.0 + 900.0 * (x as f64 * 0.05).sin() + 500.0 * (y as f64 * 0.07 + x as f64 * 0.02).cos()) as i32);
        let first = Plane::new(W, H, |x, y| {
            let poorer = light.at(x, y) - (90.0 * (x as f64 * 0.11 + y as f64 * 0.09).sin()) as i32;
            (0..1024).min_by_key(|code| (i32::from(tables.bent[0][*code as usize]) - poorer).abs()).unwrap()
        });
        let second = Plane::new(W / 2, H / 2, |x, y| {
            let missing: i32 = (0..4).map(|k| (2 * x + (k & 1), 2 * y + (k >> 1))).map(|(x, y)| light.at(x, y) - i32::from(tables.bent[0][first.at(x, y) as usize])).sum();
            ((f64::from(missing) / 4.0 / 1.5).round() as i32 + 512).clamp(0, 1023)
        });
        let colours = |x: i32, y: i32| [400 + x, 600 - y];
        let bright = |x: i32, y: i32| {
            let left = if x > 0 { 2 * x - 1 } else { 0 };
            centre(first.at(left, 2 * y), first.at(2 * x, 2 * y), first.at(2 * x + 1, 2 * y), first.at(left, 2 * y + 1), first.at(2 * x, 2 * y + 1), first.at(2 * x + 1, 2 * y + 1))
        };
        let alone = |part: usize, x: i32, y: i32| { let [u, v] = colours(x, y); tables.mix(part, 0, bright(x, y), u, v) };
        let whole: [Plane; 2] = [Plane::new(W / 2, H / 2, |x, y| alone(0, x, y) + (60.0 * (x as f64 * 0.06 + y as f64 * 0.03).sin()) as i32),
            Plane::new(W / 2, H / 2, |x, y| alone(1, x, y) + (60.0 * (x as f64 * 0.05 - y as f64 * 0.04).cos()) as i32)];
        // The colours of the second layer lie on every other one of the first, and between two lines.
        let more: [Plane; 2] = std::array::from_fn(|part| Plane::new(W / 4, H / 4, |x, y| {
            let missing: i32 = (0..2).map(|k| whole[part].at(2 * x, 2 * y + k) - alone(part, 2 * x, 2 * y + k)).sum();
            (f64::from(missing) / 2.0 / 1.5).round() as i32 + 513 + part as i32
        }));
        let (mut with, mut without) = ([0.0; 3], [0.0; 3]);
        for y in 0..H { for x in 0..W {
            let real = light.at(x, y);
            with[0] += (f64::from(tables.light_at(|x, y| first.at(x, y), |x, y| second.at(x, y), (x, y), (W, H)) * 4) + 1.5 - f64::from(real)).abs();
            without[0] += f64::from((i32::from(tables.bent[0][first.at(x, y) as usize]) - real).abs());
            if x >= W / 2 || y >= H / 2 { continue }
            let both = tables.colour_at(|x, y| first.at(x, y), colours, |x, y| [more[0].at(x, y), more[1].at(x, y)], (x, y), (W / 2, H / 2));
            for part in 0..2 {
                with[part + 1] += f64::from((both[part] * 4 - whole[part].at(x, y)).abs());
                without[part + 1] += f64::from((alone(part, x, y) - whole[part].at(x, y)).abs());
            }
        } }
        for part in 0..3 { assert!(with[part] * 8.0 < without[part], "part {part}: {} with the second layer, {} without", with[part], without[part]) }
    }

    #[test]
    fn light_and_colours_of_profile_8_cancel_out() {
        // The matrix that such films have, with 14 bits behind the point.
        let theirs = [[7222.0, 8771.0, 390.0], [2654.0, 12430.0, 1300.0], [0.0, 422.0, 15962.0]].map(|row: [f64; 3]| row.map(|v| v / 16384.0));
        for (y, row) in LMS_TO_RGB.iter().enumerate() {
            for x in 0..3 {
                let sum: f64 = (0..3).map(|k| row[k] * theirs[k][x]).sum();
                assert!((sum - f64::from(u8::from(x == y))).abs() < 2e-4);
            }
        }
    }
}
