//! What a network is made of: its layers with plain weights, as `shaders/nets/pack.py` takes them from the files of the Swift app.

use super::halves::to_float;

/// All of them, in the program itself. Unpacked only when one is opened, which never happens on the window's thread.
static PACK: &[u8] = include_bytes!("../../shaders/nets/weights.bin");
/// What is small in a list of earlier layers and stands for none.
const NOTHING: u8 = 255;

macro_rules! kinds {
    ($(#[$about:meta])* $name:ident { $($(#[$each:meta])* $case:ident),+ $(,)? }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name { $($(#[$each])* $case),+ }
        impl $name { fn read(number: u8) -> Option<$name> { [$($name::$case),+].get(number as usize).copied() } }
    };
}

kinds!(
    /// What a layer does.
    Kind {
        /// Each value from the dots around it, by weights.
        Convolution,
        /// NNEDI3 guesses the rows between those that there are, and then puts them there. The same for columns.
        GuessRows, WeaveRows, GuessColumns, WeaveColumns,
    }
);
kinds!(
    /// What it sees.
    Source {
        /// What earlier layers made.
        Earlier,
        /// The film's light, one value for each dot.
        Light,
        /// Four dots of light and the blue and red that they share, as one place.
        Folded,
        /// The whole picture, with three values for each dot.
        Picture,
    }
);
kinds!(
    /// What lies beyond the picture.
    Edge { Zero, GoesOn }
);
kinds!(
    /// What becomes of a value that is made.
    Act {
        Plain,
        /// Nothing below zero.
        Cut,
        /// Nothing below zero and above one.
        Capped,
        /// What falls below zero is scaled down.
        Bent,
    }
);
kinds!(
    /// Where the values of the layer go.
    End {
        /// To the layers after it.
        Planes,
        /// Four values are the light of the four dots that take a dot's place.
        Double,
        /// The same on top of the film, enlarged the plain way.
        DoubleAbove,
        /// Sixteen values are the light of 4x4 dots, for a layer that sees the film folded.
        Quadruple,
        /// Blue and red of each dot, for the same.
        Tone,
        /// Added to the picture that came in.
        OnPicture,
        /// Four values for four dots, on top of all colours of the enlarged picture. And twelve, four for each colour.
        OneAbove, ThreeAbove,
        /// Blue and red, for a layer that sees every dot.
        Colour,
    }
);

/// Values always go in fours, as a graphics card likes them.
#[derive(Clone, Debug)]
pub struct Layer {
    pub kind: Kind,
    /// How many dots it looks at each way: 1, 3 or 5.
    pub size: usize,
    /// It has weights for what is above zero, and then others for all of it. Two layers in one, as Anime4K's are.
    pub split: bool,
    pub source: Source,
    pub edge: Edge,
    pub act: Act,
    pub end: End,
    /// What that layer made is added before `act`.
    pub skip: Option<usize>,
    /// How many fours it makes, and sees.
    pub outs: usize, pub into: usize,
    /// How many values of the last four that it sees count.
    pub used: usize,
    /// The layers that it sees, and how many fours each of them has.
    pub from: Vec<usize>, pub each: usize,
    /// For each value that it makes: for each that it sees (twice with `split`), row after row.
    pub weights: Vec<f32>,
    pub bias: Vec<f32>,
    /// Only with [`Act::Bent`].
    pub slope: Vec<f32>,
}

impl Layer {
    /// How many values it sees, with both halves of a split one.
    pub fn inputs(&self) -> usize { self.into * 4 * if self.split { 2 } else { 1 } }
    pub fn weight(&self, out: usize, input: usize, row: usize, dot: usize) -> f32 {
        self.weights[((out * self.inputs() + input) * self.size + row) * self.size + dot] }
    /// How far it looks to each side.
    pub fn reach(&self) -> u32 { if self.kind == Kind::Convolution { self.size as u32 / 2 } else { 4 } }
}

#[derive(Clone, Debug)]
pub struct Model { pub layers: Vec<Layer> }

impl Model {
    pub fn names() -> impl Iterator<Item = &'static str> { Table::new().into_iter().flatten().map(|(name, _)| name) }
    pub fn knows(name: &str) -> bool { Model::names().any(|one| one == name) }

    /// Unpacks one of them.
    pub fn read(name: &str) -> Option<Model> {
        let mut from = Reader(Table::new()?.find(|(one, _)| *one == name)?.1);
        let count = from.byte()?;
        let layers = (0..count).map(|_| from.layer()).collect::<Option<Vec<_>>>()?;
        Some(Model { layers })
    }

    /// It sees the film folded, so its layers have half as many places each way.
    pub fn is_folded(&self) -> bool { self.layers[0].source == Source::Folded }
    pub fn sees_picture(&self) -> bool { self.layers[0].source == Source::Picture }
    pub fn has_colour(&self) -> bool { self.layers.iter().any(|layer| matches!(layer.end, End::Tone | End::Colour)) }
    /// How many dots there are for one of the film, each way.
    pub fn scale(&self) -> u32 {
        let keeps = |layer: &Layer| matches!(layer.end, End::Planes | End::OnPicture | End::Colour | End::Tone);
        if self.layers.iter().all(keeps) { 1 } else { 2 }
    }
    pub fn is_guesser(&self) -> bool { self.layers[0].kind != Kind::Convolution }
    /// For each layer how far what it makes is seen, in places of the layers.
    pub fn beyond(&self) -> Vec<u32> {
        let mut beyond = vec![0u32; self.layers.len()];
        for (number, layer) in self.layers.iter().enumerate().rev() {
            let far = beyond[number] + layer.reach();
            for from in &layer.from { beyond[*from] = beyond[*from].max(far) }
            if let Some(skip) = layer.skip { beyond[skip] = beyond[skip].max(beyond[number]) }
        }
        beyond
    }
    /// How far a change of the film can be seen in what comes out, in places of the layers.
    pub fn reach(&self) -> u32 { self.layers.iter().zip(self.beyond()).filter(|(layer, _)| layer.source != Source::Earlier)
        .map(|(layer, beyond)| layer.reach() + beyond).max().unwrap_or(0) }
    /// Multiplications for one place, without Winograd's way.
    pub fn work(&self) -> usize { self.layers.iter().map(|layer| layer.weights.len()).sum() }
}

struct Table { from: Reader, left: u16, bodies: &'static [u8] }
impl Table {
    fn new() -> Option<Table> {
        let mut from = Reader(PACK);
        if from.take(4)? != b"PPN1" { return None }
        let (left, size) = (from.short()?, from.long()? as usize);
        Some(Table { bodies: from.0.get(size..)?, from, left })
    }
}
impl Iterator for Table {
    type Item = (&'static str, &'static [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        self.left = self.left.checked_sub(1)?;
        let length = self.from.byte()? as usize;
        let name = std::str::from_utf8(self.from.take(length)?).ok()?;
        let (start, size) = (self.from.long()? as usize, self.from.long()? as usize);
        Some((name, self.bodies.get(start..start + size)?))
    }
}

struct Reader(&'static [u8]);
impl Reader {
    fn take(&mut self, count: usize) -> Option<&'static [u8]> { let (first, rest) = self.0.split_at_checked(count)?; self.0 = rest; Some(first) }
    fn byte(&mut self) -> Option<u8> { Some(self.take(1)?[0]) }
    fn short(&mut self) -> Option<u16> { Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?)) }
    fn long(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }

    fn layer(&mut self) -> Option<Layer> {
        let [kind, size, split, source, edge, act, end, skip, outs, into, used, each, count, _, _] = *self.take(15)? else { return None };
        let from = self.take(count as usize)?.iter().map(|one| *one as usize).collect();
        let bytes = self.long()? as usize;
        let mut numbers: Vec<f32> = self.take(bytes)?.chunks_exact(2).map(|two| to_float(u16::from_le_bytes([two[0], two[1]]))).collect();
        let (kind, act, values) = (Kind::read(kind)?, Act::read(act)?, outs as usize * 4);
        let (mut bias, mut slope) = (Vec::new(), Vec::new());
        if kind == Kind::Convolution {
            if act == Act::Bent { slope = numbers.split_off(numbers.len().checked_sub(values)?) }
            bias = numbers.split_off(numbers.len().checked_sub(values)?);
        }
        let layer = Layer {
            kind, size: size as usize, split: split != 0, source: Source::read(source)?, edge: Edge::read(edge)?, act, end: End::read(end)?,
            skip: (skip != NOTHING).then_some(skip as usize), outs: outs as usize, into: into as usize, used: used as usize, from, each: each as usize,
                weights: numbers, bias, slope,
        };
        (kind != Kind::Convolution || layer.weights.len() == values * layer.inputs() * layer.size * layer.size).then_some(layer)
    }
}
