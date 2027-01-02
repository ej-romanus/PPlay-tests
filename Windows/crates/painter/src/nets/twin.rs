//! The networks once more, in plain arithmetic and without any art: what comes off the graphics card is held against this.

use super::model::{Act, Edge, End, Kind, Layer, Model, Source};

/// Values side by side: `parts` for each dot, row after row.
#[derive(Clone, Debug, PartialEq)]
pub struct Plane { pub width: usize, pub height: usize, pub parts: usize, pub values: Vec<f32> }

impl Plane {
    pub fn new(width: usize, height: usize, parts: usize) -> Plane { Plane { width, height, parts, values: vec![0.0; width * height * parts] } }
    pub fn of(width: usize, height: usize, parts: usize, mut value: impl FnMut(usize, usize, usize) -> f32) -> Plane {
        let mut made = Plane::new(width, height, parts);
        for (place, one) in made.values.iter_mut().enumerate() { *one = value(place / parts % width, place / parts / width, place % parts) }
        made
    }
    pub fn at(&self, x: usize, y: usize, part: usize) -> f32 { self.values[(y * self.width + x) * self.parts + part] }
    /// The picture's edge goes on beyond it.
    pub fn near(&self, x: isize, y: isize, part: usize) -> f32 { self.at(x.clamp(0, self.width as isize - 1) as usize,
        y.clamp(0, self.height as isize - 1) as usize, part) }
    fn put(&mut self, x: usize, y: usize, part: usize, value: f32) { if x < self.width
        && y < self.height { self.values[(y * self.width + x) * self.parts + part] = value } }
    /// Between the dots, each from 0 to 1 across the whole of it.
    fn between(&self, u: f32, v: f32, part: usize) -> f32 {
        let (x, y) = (u * self.width as f32 - 0.5, v * self.height as f32 - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (across, down, left, top) = (x - left, y - top, left as isize, top as isize);
        let row = |y| self.near(left, y, part) * (1.0 - across) + self.near(left + 1, y, part) * across;
        row(top) * (1.0 - down) + row(top + 1) * down
    }
    /// How far apart two of them are: at most, and on average.
    pub fn apart(&self, other: &Plane) -> (f32, f32) {
        assert_eq!((self.width, self.height, self.parts), (other.width, other.height, other.parts));
        let (mut most, mut sum) = (0f32, 0f64);
        for (one, two) in self.values.iter().zip(&other.values) { let apart = (one - two).abs();
            most = if apart.is_nan() { f32::INFINITY } else { most.max(apart) }; sum += apart as f64 }
        (most, (sum / self.values.len().max(1) as f64) as f32)
    }
}

/// What it gives: light or the whole picture, and colour, whichever it makes.
#[derive(Default)]
pub struct Made { pub light: Option<Plane>, pub colour: Option<Plane> }

/// - `light`: one value for each dot, or the whole picture with four.
/// - `colour`: blue and red around 0.5, half as large, for those that fold the film.
pub fn run(model: &Model, light: &Plane, colour: &Plane) -> Made {
    let folded = model.is_folded();
    let places = if folded { (light.width.div_ceil(2), light.height.div_ceil(2)) } else { (light.width, light.height) };
    let (mut made, mut done) = (Made::default(), Vec::<Plane>::new());
    for layer in &model.layers {
        match layer.kind {
            Kind::Convolution => {
                let seen = seen(layer, light, colour, places, &done);
                let values = values(layer, &seen, layer.skip.map(|skip| &done[skip]));
                place(layer, values, light, &mut made, &mut done);
            }
            Kind::GuessRows | Kind::GuessColumns => {
                let from = layer.from.first().map_or(light, |from| &done[*from]);
                let guessed = guessed(layer, from);
                done.push(guessed);
            }
            Kind::WeaveRows | Kind::WeaveColumns => {
                let guess = &done[done.len() - 1];
                let before = if done.len() > 1 { &done[done.len() - 2] } else { light };
                let woven = woven(before, guess, layer.kind == Kind::WeaveColumns);
                if layer.end != End::Planes { made.light = Some(woven.clone()) }
                done.push(woven);
            }
        }
    }
    made
}

fn seen(layer: &Layer, light: &Plane, colour: &Plane, (width, height): (usize, usize), done: &[Plane]) -> Plane {
    Plane::of(width, height, layer.into * 4, |x, y, part| {
        let (left, top) = (x as isize, y as isize);
        match layer.source {
            Source::Earlier => done[layer.from[part / 4 / layer.each]].at(x, y, part % (layer.each * 4)),
            Source::Light => if part == 0 { light.at(x, y, 0) } else { 0.0 },
            Source::Picture => light.at(x, y, part),
            Source::Folded if part < 4 => light.near(left * 2 + part as isize % 2, top * 2 + part as isize / 2, 0),
            Source::Folded if part < 6 => colour.near(left, top, part - 4) - 0.5,
            Source::Folded => 0.0,
        }
    })
}

fn values(layer: &Layer, seen: &Plane, skip: Option<&Plane>) -> Plane {
    let (half, wide) = (layer.size as isize / 2, layer.into * 4);
    Plane::of(seen.width, seen.height, layer.outs * 4, |x, y, out| {
        let mut sum = layer.bias[out] + skip.map_or(0.0, |skip| skip.at(x, y, out));
        for row in 0..layer.size {
            for dot in 0..layer.size {
                let (at, below) = (x as isize + dot as isize - half, y as isize + row as isize - half);
                let is_inside = at >= 0 && below >= 0 && at < seen.width as isize && below < seen.height as isize;
                if layer.edge == Edge::Zero && !is_inside { continue }
                for input in 0..wide {
                    let value = seen.near(at, below, input);
                    sum += if layer.split { layer.weight(out, input, row, dot) * value.max(0.0) + layer.weight(out, wide + input, row, dot) * value }
                        else { layer.weight(out, input, row, dot) * value };
                }
            }
        }
        match layer.act {
            Act::Plain => sum,
            Act::Cut => sum.max(0.0),
            Act::Capped => sum.clamp(0.0, 1.0),
            Act::Bent => sum.max(0.0) + layer.slope[out] * sum.min(0.0),
        }
    })
}

fn place(layer: &Layer, values: Plane, film: &Plane, made: &mut Made, done: &mut Vec<Plane>) {
    let (width, height) = (film.width, film.height);
    let by = |times: usize| ((width * times) as f32, (height * times) as f32);
    match layer.end {
        End::Planes => done.push(values),
        End::Double | End::DoubleAbove => made.light = Some(Plane::of(width * 2, height * 2, 1, |x, y, _| {
            let value = values.at(x / 2, y / 2, y % 2 * 2 + x % 2);
            if layer.end == End::Double { value.clamp(0.0, 1.0) } else { value + film.between((x as f32 + 0.5) / by(2).0, (y as f32 + 0.5) / by(2).1, 0) }
        })),
        End::Quadruple => made.light = Some(Plane::of(width * 2, height * 2, 1, |x, y, _| values.at(x / 4, y / 4, y % 4 * 4 + x % 4))),
        End::Tone => made.colour = Some(Plane::of(width, height, 2, |x, y, part| values.at(x / 2, y / 2, (y % 2 * 2 + x % 2) * 2 + part) + 0.5)),
        End::OnPicture => made.light = Some(Plane::of(width, height, 4, |x, y,
            part| if part == 3 { 1.0 } else { values.at(x, y, part) + film.at(x, y, part) })),
        End::OneAbove | End::ThreeAbove => made.light = Some(Plane::of(width * 2, height * 2, 4, |x, y, part| {
            if part == 3 { return 1.0 }
            let own = if layer.end == End::OneAbove { 0 } else { part };
            values.at(x / 2, y / 2, own * 4 + y % 2 * 2 + x % 2) + film.between((x as f32 + 0.5) / by(2).0, (y as f32 + 0.5) / by(2).1, part)
        })),
        End::Colour => made.colour = Some(Plane::of(width, height, 2, |x, y, part| values.at(x, y, part).clamp(0.0, 1.0))),
    }
}

/// How NNEDI3 finds a dot between two rows, from the 8x4 around it. Each neuron has a guess and says how much it counts here.
fn guessed(layer: &Layer, film: &Plane) -> Plane {
    let across = layer.kind == Kind::GuessColumns;
    // Each four of them has 16 matrices, and then there are two fours of constants.
    let neurons = layer.weights.len() / 66;
    let bias = &layer.weights[neurons * 64..];
    Plane::of(film.width, film.height, 1, |x, y, _| {
        let mut v = [0f32; 32];
        for (place, one) in v.iter_mut().enumerate() {
            let (i, k) = (place as isize / 4, place as isize % 4);
            let (left, top) = if across { (i / 2 - 1, (i & 1) * 4 + k - 3) } else { (i - 3, k - 1) };
            *one = film.near(x as isize + left, y as isize + top, 0);
        }
        let mean = v.iter().sum::<f32>() / 32.0;
        v.iter_mut().for_each(|one| *one -= mean);
        let spread = (v.iter().map(|one| one * one).sum::<f32>() / 32.0).sqrt();
        if spread < 3.5e-4 { return mean }
        let (mut guess, mut all) = (0.0, 0.0);
        for neuron in 0..neurons {
            let (four, own) = (neuron / 4, neuron % 4);
            let sum = |kind: usize| bias[(four * 2 + kind) * 4 + own] + (0..32)
                .map(|place| layer.weights[(four * 16 + place / 4 * 2 + kind) * 16 + place % 4 * 4 + own] * v[place] / spread).sum::<f32>();
            let (counts, guesses) = (sum(0).exp(), sum(1));
            all += counts;
            guess += counts * guesses / (1.0 + guesses.abs());
        }
        (mean + 5.0 * guess / all * spread).clamp(0.0, 1.0)
    })
}

/// How much the dots count from which one is made that lies between them, from the middle on.
pub const BETWEEN: [f32; 4] = [0.618_877_4, -0.166_011_4, 0.059_764_1, -0.012_630_2];

/// Rows and guesses by turns, and all of it half a row further up, where the film is.
fn woven(film: &Plane, guess: &Plane, across: bool) -> Plane {
    let size = if across { (film.width * 2, film.height) } else { (film.width, film.height * 2) };
    Plane::of(size.0, size.1, 1, |x, y, _| {
        let at = |by: isize| {
            let place = if across { x } else { y } as isize + by;
            let (from, place) = (if place.rem_euclid(2) == 0 { film } else { guess }, place.div_euclid(2));
            if across { from.near(place, y as isize, 0) } else { from.near(x as isize, place, 0) }
        };
        let (one, two) = (at(-1), at(0));
        let sum: f32 = BETWEEN.iter().enumerate().map(|(k, share)| share * (at(-1 - k as isize) + at(k as isize))).sum();
        sum + (sum.clamp(one.min(two), one.max(two)) - sum) * 0.8
    })
}
