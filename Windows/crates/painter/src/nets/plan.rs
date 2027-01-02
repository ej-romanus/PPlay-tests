//! From the layers of a network to what a graphics card does for them: which shader, made with which numbers, and the weights as that shader wants them.

use super::model::{Act, Edge, End, Kind, Layer, Model, Source};

/// Places of the cells in which changes are looked for, each way.
pub const CELL: u32 = 32;
/// More than these fours don't fit into one table of weights.
const MOST_WEIGHTS: usize = 4096;

/// How 3x3 dots are added up. See `shaders/nets/layer.hlsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sums { Plain, Early, Late }

/// One way to draw a network. All of them give the same picture, and which is the quickest differs from card to card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Form {
    pub sums: Sums,
    /// How many places across each thread makes, 2 or 4, in two rows.
    pub wide: usize,
    /// How many fours are made at once, at most.
    pub part: usize,
    /// Calculates in sixteen bits, where the card has them.
    pub half: bool,
    /// What layers make is kept in buffers instead of textures.
    pub buffers: bool,
}

const fn form(sums: Sums, wide: usize, part: usize, half: bool, buffers: bool) -> Form { Form { sums, wide, part, half, buffers } }
/// Those that are tried, the likeliest first. The plain ones are only for comparing.
///
/// Four places across in sixteen bits is left out: with numbers that small, single dots beside hard lines came out up to 9 of 255 steps wrong, and with two
/// across 2.5 at most and a tenth of one on average.
pub const FORMS: [Form; 9] = [
    form(Sums::Late, 2, 4, true, false), form(Sums::Early, 2, 4, true, false), form(Sums::Late, 2, 4, true, true),
    form(Sums::Early, 2, 4, false, false), form(Sums::Late, 2, 2, false, false), form(Sums::Late, 4, 2, false, false), form(Sums::Late, 2, 2, false, true),
    form(Sums::Plain, 2, 4, true, false), form(Sums::Plain, 2, 4, false, false),
];
/// The one that every card can do well enough, when nothing could be measured.
pub const SAFE: Form = FORMS[3];

impl Form {
    /// Such as "late 4x2 half", for tables, and for remembering it.
    pub fn name(&self) -> String {
        let sums = match self.sums { Sums::Plain => "plain", Sums::Early => "early", Sums::Late => "late" };
        format!("{sums} {}x2 {}{}", self.wide, if self.half { "half" } else { "float" }, if self.buffers { " buffers" } else { "" })
    }
    pub fn named(name: &str) -> Option<Form> { FORMS.into_iter().find(|form| form.name() == name) }
}

/// A shader with the numbers that it is made with.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Program { pub file: &'static str, pub numbers: Vec<(&'static str, u32)> }

impl Program {
    /// What it is found by among those that were made ahead.
    pub fn key(&self) -> u64 {
        let mut sum = 0xcbf2_9ce4_8422_2325u64;
        let mut add = |bytes: &[u8]| for byte in bytes { sum = (sum ^ *byte as u64).wrapping_mul(0x100_0000_01b3) };
        add(self.file.as_bytes());
        for (name, number) in &self.numbers { add(name.as_bytes()); add(&number.to_le_bytes()) }
        sum
    }
}

/// One that belongs to no layer, and has several steps in one file.
pub fn part(file: &'static str, step: u32) -> Program { Program { file, numbers: vec![("STEP", step)] } }

/// One dispatch.
#[derive(Clone, Debug)]
pub struct Step {
    pub program: Program,
    pub layer: usize,
    /// The first four that it makes of its layer.
    pub first: usize,
    /// How many places a group of threads makes.
    pub covers: (u32, u32),
    /// A row for each value that is seen, with what it adds to four values.
    pub weights: Vec<[f32; 4]>,
    /// What is added to each value, and then how much of it stays below zero.
    pub ends: Vec<[f32; 4]>,
}

/// All of a network's dispatches, in the order in which they run.
pub fn steps(model: &Model, form: Form) -> Vec<Step> {
    model.layers.iter().enumerate().flat_map(|(number, layer)| match layer.kind {
        Kind::Convolution => convolution(number, layer, form),
        Kind::GuessRows | Kind::GuessColumns => {
            let neurons = layer.weights.len() / 66;
            let numbers = vec![
                ("HALF", form.half as u32), ("BUFFERS", 0), ("NEURONS", neurons as u32), ("SOURCE", layer.source as u32),
                    ("COLUMNS", (layer.kind == Kind::GuessColumns) as u32),
            ];
            let weights = layer.weights.chunks_exact(4).map(|four| [four[0], four[1], four[2], four[3]]).collect();
            vec![Step { program: Program { file: "guess", numbers }, layer: number, first: 0, covers: (8, 8), weights, ends: Vec::new() }]
        }
        Kind::WeaveRows | Kind::WeaveColumns => {
            // The first one puts its rows between those of the film, and the second between what the first one made.
            let source = if number == 1 { Source::Light } else { Source::Earlier };
            let numbers = vec![("BUFFERS", 0), ("SOURCE", source as u32), ("COLUMNS", (layer.kind == Kind::WeaveColumns) as u32),
                ("END", (layer.end != End::Planes) as u32)];
            vec![Step { program: Program { file: "weave", numbers }, layer: number, first: 0, covers: (8, 8), weights: Vec::new(), ends: Vec::new() }]
        }
    }).collect()
}

fn convolution(number: usize, layer: &Layer, form: Form) -> Vec<Step> {
    // Only 3x3 dots have a way with fewer multiplications.
    let (sums, wide) = if layer.size == 3 { (form.sums, form.wide) } else { (Sums::Plain, 2) };
    let matrices = match sums { Sums::Plain => layer.size * layer.size, _ => 4 * (wide + 2) } * layer.into * if layer.split { 2 } else { 1 } * 4;
    // What belongs to one dot of the picture is made at once.
    let is_one = !matches!(layer.end, End::Planes | End::Quadruple | End::Tone);
    let part = if is_one { layer.outs } else { form.part.min(MOST_WEIGHTS / matrices).max(1) };
    (0..layer.outs).step_by(part).map(|first| {
        let part = part.min(layer.outs - first);
        let weights = weights(layer, sums, wide, first, part);
        let mut ends: Vec<[f32; 4]> = (first..first + part).map(|out| std::array::from_fn(|one| layer.bias[out * 4 + one])).collect();
        ends.extend((first..first + part).map(|out| std::array::from_fn(|one| layer.slope.get(out * 4 + one).copied().unwrap_or(1.0))));
        let froms = layer.from.len();
        let numbers = vec![
            ("HALF", form.half as u32), ("BUFFERS", form.buffers as u32), ("ZERO", (layer.edge == Edge::Zero) as u32), ("FORM", sums as u32),
                ("WIDE", wide as u32),
            ("SIZE", layer.size as u32), ("SPLIT", layer.split as u32), ("INTO", layer.into as u32), ("PART", part as u32), ("COUNT", weights.len() as u32),
            ("FROMS", if layer.source == Source::Earlier { froms as u32 } else { 0 }), ("EACH", layer.each as u32),
                ("USED", if layer.into == 1 { layer.used as u32 } else { 4 }),
            ("SOURCE", layer.source as u32), ("SKIP", layer.skip.is_some() as u32), ("END", layer.end as u32), ("ACT", layer.act as u32),
        ];
        let program = Program { file: "layer", numbers };
        debug_assert!(layer.act != Act::Bent || !layer.slope.is_empty());
        Step { program, layer: number, first, covers: (wide as u32 * 8, 16), weights, ends }
    }).collect()
}

/// How a row of weights is made ready for Winograd's way: for two places at once, and for four.
const TWO: [[f64; 3]; 4] = [[1.0, 0.0, 0.0], [0.5, 0.5, 0.5], [0.5, -0.5, 0.5], [0.0, 0.0, 1.0]];
const FOUR: [[f64; 3]; 6] = [
    [1.0 / 4.0, 0.0, 0.0], [-1.0 / 6.0, -1.0 / 6.0, -1.0 / 6.0], [-1.0 / 6.0, 1.0 / 6.0, -1.0 / 6.0],
    [1.0 / 24.0, 1.0 / 12.0, 1.0 / 6.0], [1.0 / 24.0, -1.0 / 12.0, 1.0 / 6.0], [0.0, 0.0, 1.0],
];

fn weights(layer: &Layer, sums: Sums, wide: usize, first: usize, part: usize) -> Vec<[f32; 4]> {
    let (sets, seen) = (if layer.split { 2 } else { 1 }, layer.into * 4);
    let across: &[[f64; 3]] = if wide == 2 { &TWO } else { &FOUR };
    let (rows, columns) = if sums == Sums::Plain { (layer.size, layer.size) } else { (4, across.len()) };
    let mut made = Vec::with_capacity(layer.into * sets * rows * columns * part * 4);
    for four in 0..layer.into {
        for set in 0..sets {
            for f in 0..rows {
                for g in 0..columns {
                    for out in first..first + part {
                        for input in 0..4 {
                            let input = set * seen + four * 4 + input;
                            made.push(std::array::from_fn(|one| {
                                let out = out * 4 + one;
                                if sums == Sums::Plain { return layer.weight(out, input, f, g) }
                                let mut sum = 0.0;
                                for (row, down) in TWO[f].iter().enumerate() {
                                    for (dot, side) in across[g].iter().enumerate() { sum += down * side * layer.weight(out, input, row, dot) as f64 }
                                }
                                sum as f32
                            }));
                        }
                    }
                }
            }
        }
    }
    made
}

/// What a layer makes stays in one of these until nobody needs it any more, and then the next one takes its place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelves {
    /// How many slices each of them has, and how large it is.
    pub all: Vec<(usize, (u32, u32))>,
    /// Which one each layer's are in. None for those that make a picture.
    pub of: Vec<Option<usize>>,
}

/// Places of what each layer makes.
pub fn sizes(model: &Model, film: (u32, u32)) -> Vec<(u32, u32)> {
    let places = if model.is_folded() { (film.0.div_ceil(2), film.1.div_ceil(2)) } else { film };
    let mut now = places;
    model.layers.iter().map(|layer| {
        match layer.kind { Kind::WeaveRows => now.1 *= 2, Kind::WeaveColumns => now.0 *= 2, _ => {} }
        now
    }).collect()
}

pub fn shelves(model: &Model, film: (u32, u32)) -> Shelves {
    let sizes = sizes(model, film);
    let count = model.layers.len();
    // Until which layer each is needed. Those that weave need what was before the guess as well.
    let mut until = vec![0; count];
    for (number, layer) in model.layers.iter().enumerate() {
        for from in layer.from.iter().chain(&layer.skip) { until[*from] = number }
        if matches!(layer.kind, Kind::WeaveRows | Kind::WeaveColumns) { for before in number.saturating_sub(2)..number { until[before] = number } }
    }
    let (mut made, mut taken) = (Shelves::default(), Vec::<usize>::new());
    for (number, layer) in model.layers.iter().enumerate() {
        if layer.end != End::Planes { made.of.push(None); continue }
        let need = (layer.outs.max(1), sizes[number]);
        let free = (0..made.all.len()).find(|shelf| made.all[*shelf] == need && taken[*shelf] < number);
        let shelf = free.unwrap_or_else(|| { made.all.push(need); taken.push(0); made.all.len() - 1 });
        taken[shelf] = until[number].max(number);
        made.of.push(Some(shelf));
    }
    made
}

/// For each layer how many dots around what is drawn again it has to make, and how far from a change something else comes out.
pub fn reaches(model: &Model) -> (Vec<u32>, u32) {
    let dots = if model.is_folded() { 2 } else { 1 };
    (model.beyond().iter().map(|beyond| beyond * dots).collect(), model.reach() * dots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_network_fits() {
        let mut seen = 0;
        for name in Model::names() {
            let model = Model::read(name).expect(name);
            seen += 1;
            for form in FORMS {
                let steps = steps(&model, form);
                let made: usize = steps.iter().filter(|step| model.layers[step.layer].kind == Kind::Convolution).map(|step| step.ends.len() / 2).sum();
                assert_eq!(made, model.layers.iter().map(|layer| layer.outs).sum::<usize>(), "{name}");
                for step in &steps {
                    assert!(step.weights.len() <= MOST_WEIGHTS, "{name}: {}", step.weights.len());
                    assert!(CELL % step.covers.0 == 0 && CELL % step.covers.1 == 0);
                }
            }
        }
        assert_eq!(seen, 40);
    }

    #[test]
    fn nothing_is_written_over_while_it_is_needed() {
        for name in Model::names() {
            let model = Model::read(name).unwrap();
            let shelves = shelves(&model, (64, 48));
            for (number, layer) in model.layers.iter().enumerate() {
                for from in layer.from.iter().chain(&layer.skip) {
                    let shelf = shelves.of[*from].expect(name);
                    assert!((from + 1..=number).all(|other| shelves.of[other] != Some(shelf)), "{name}: {number} sees {from}");
                }
            }
        }
        // Two in turn, and the first one, which is seen once more at the end.
        assert_eq!(super::shelves(&Model::read("ArtCNN_C4F16").unwrap(), (64, 48)).all.len(), 3);
    }

    /// Each of them is compiled ahead and lies in the app, so there shouldn't be too many.
    #[test]
    fn few_shaders_do_for_all() {
        let mut all = std::collections::HashSet::new();
        for name in Model::names() { for form in FORMS { for step in steps(&Model::read(name).unwrap(), form) { all.insert(step.program.key()); } } }
        println!("{} shaders", all.len());
        assert!(all.len() < 450);
    }

    #[test]
    fn forms_have_names() { for form in FORMS { assert_eq!(Form::named(&form.name()), Some(form)) } }

    #[test]
    fn work_of_the_large_ones() {
        // For a dot of the film: they see it folded, so there are a quarter as many places.
        let work = |name| Model::read(name).unwrap().work() as f64;
        assert!(work("PPlay_Film") / 4.0 < 45_000.0 && work("ArtCNN_C4F32") > 40_000.0, "{} {}", work("PPlay_Film") / 4.0, work("ArtCNN_C4F32"));
    }
}
