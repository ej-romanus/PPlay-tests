//! The numbers of a small neural network that PPlay trained itself.

use std::sync::LazyLock;

use pplay_base::places;

/// The numbers of a small neural network that PPlay trained itself. It is told how the speech in a film goes, and says of
/// each moment how much speaks for a line that is shown then, for one that begins and for one that ends. How it was trained
/// is in scripts/speech/README.md.
pub struct LineNet {
    layers: [Layer; 3],
    /// How much there has to be before it counts for more than chance, and how much more with each root of a second.
    doubt: (f32, f32),
}

struct Layer { count: usize, from: usize, to: usize, weights: Vec<f32>, bias: Vec<f32> }

const WIDE: usize = 16;

impl LineNet {
    /// What it is told of each moment: how likely speech is, twice, how fast the loudness changes, and how loud it is.
    pub const TOLD: usize = 4;

    /// The one from the app's files. Reading it takes a moment, so ask for it away from the window's thread.
    pub fn shared() -> Option<&'static LineNet> {
        static SHARED: LazyLock<Option<LineNet>> = LazyLock::new(|| LineNet::new(&places::resource("Lines.bin")?));
        SHARED.as_ref()
    }

    pub fn new(data: &[u8]) -> Option<LineNet> {
        let sizes = [(13, LineNet::TOLD, WIDE), (9, WIDE, WIDE), (25, WIDE, 3)];
        let count = sizes.iter().fold(2, |sum, (count, from, to)| sum + count * from * to + to);
        let numbers = data.strip_prefix(b"LNN1").filter(|numbers| numbers.len() == 4 * count)?;
        let mut numbers = numbers.chunks_exact(4).map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]]));
        let mut take = |many: usize| -> Vec<f32> { numbers.by_ref().take(many).collect() };
        let layers = sizes.map(|(count, from, to)| Layer { count, from, to, weights: take(count * from * to), bias: take(to) });
        let rest = take(2);
        Some(LineNet { layers, doubt: (rest[0], rest[1]) })
    }

    /// How much has to speak for a place before a file that belongs to another film is less likely.
    pub fn doubt(&self, seconds: f64) -> f64 { f64::from(self.doubt.0) + f64::from(self.doubt.1) * seconds.sqrt() }

    /// Three numbers for each moment: shown, begins, ends.
    pub fn worth(&self, told: Vec<f32>) -> Vec<f32> {
        let mut line = told;
        for (place, layer) in self.layers.iter().enumerate() {
            let (moments, half) = (line.len() / layer.from, layer.count / 2);
            let mut next = layer.bias.repeat(moments);
            for step in 0..layer.count {
                // What was there that many moments before or after. There is nothing beyond the ends.
                let (begins, ends) = (half.saturating_sub(step), moments.min((moments + half).saturating_sub(step)));
                if ends <= begins { continue }
                let heard = &line[(begins + step - half) * layer.from..(ends + step - half) * layer.from];
                let weights = &layer.weights[step * layer.from * layer.to..(step + 1) * layer.from * layer.to];
                let to = &mut next[begins * layer.to..ends * layer.to];
                // How many there are is known beforehand, so that several are done at once.
                if layer.to == WIDE { Many::add::<WIDE>(heard, weights, to, layer.from) } else { Many::add::<3>(heard, weights, to, layer.from) }
            }
            if place < self.layers.len() - 1 { next.iter_mut().for_each(|value| *value = value.tanh()) }
            line = next;
        }
        line
    }
}

/// Many numbers at once.
pub(super) struct Many;

/// So many are done together in sums and searches.
const LANES: usize = 8;

impl Many {
    /// to += line x times, as matrices.
    fn add<const COLUMNS: usize>(line: &[f32], times: &[f32], to: &mut [f32], inner: usize) {
        for (row, into) in line.chunks_exact(inner).zip(to.as_chunks_mut::<COLUMNS>().0) {
            for (value, from) in row.iter().zip(times.as_chunks::<COLUMNS>().0) { for column in 0..COLUMNS { into[column] += value * from[column] } }
        }
    }

    /// Each times one number and one more, and a part of the ones beside it as they were before.
    /// - `before`: room for them.
    pub fn spread(line: &mut [f32], before: &mut Vec<f32>, times: f32, plus: f32, beside: f32) {
        before.clear();
        before.extend_from_slice(line);
        for value in line.iter_mut() { *value = *value * times + plus }
        let last = line.len() - 1;
        for (value, old) in line[1..].iter_mut().zip(&before[..last]) { *value += old * beside }
        for (value, old) in line[..last].iter_mut().zip(&before[1..]) { *value += old * beside }
    }

    /// Each times e to the power of its other, less most.
    pub fn raise(line: &mut [f32], powers: &[f32], most: f32) { for (value, power) in line.iter_mut().zip(powers) { *value *= exp(power - most) } }

    pub fn sum(line: &[f32]) -> f32 {
        let (many, rest) = line.as_chunks::<LANES>();
        let mut sums = [0.0f32; LANES];
        for eight in many { for lane in 0..LANES { sums[lane] += eight[lane] } }
        sums.iter().sum::<f32>() + rest.iter().sum::<f32>()
    }

    pub fn most(line: &[f32]) -> f32 {
        let (many, rest) = line.as_chunks::<LANES>();
        let mut most = [f32::NEG_INFINITY; LANES];
        for eight in many { for lane in 0..LANES { most[lane] = if eight[lane] > most[lane] { eight[lane] } else { most[lane] } } }
        most.iter().chain(rest).copied().fold(f32::NEG_INFINITY, f32::max)
    }

    pub fn scale(line: &mut [f32], times: f32) { for value in line { *value *= times } }
}

/// e to that power, to a few parts in ten millions, in steps that a processor can do for several numbers at once. A call for each would take most of
/// the time of the whole search. Only for what isn't above 0.
#[inline(always)]
fn exp(power: f32) -> f32 {
    /// Adding it leaves a whole number in the lowest bits.
    const ROUNDS: f32 = 12_582_912.0;
    let power = if power > -87.0 { power } else { -87.0 };
    let shifted = power * std::f32::consts::LOG2_E + ROUNDS;
    let whole = shifted - ROUNDS;
    // ln 2 in two parts, so that nothing of it gets lost.
    let rest = power - whole * 0.693_359_4 + whole * 2.121_944_4e-4;
    let near = 1.0 + rest * (1.0 + rest * (0.5 + rest * (0.166_666_67 + rest * (0.041_666_65 + rest * (0.008_333_6 + rest * 0.001_389)))));
    near * f32::from_bits((shifted.to_bits() << 23).wrapping_add(127 << 23))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powers_are_exact_enough() {
        for step in 0..8700 {
            let power = -(step as f32) / 100.0;
            let (found, right) = (f64::from(exp(power)), f64::from(power).exp());
            assert!((found / right - 1.0).abs() < 1e-6, "{power}: {found} and {right}");
        }
        assert!(exp(-1000.0) < 1e-37 && exp(f32::NEG_INFINITY) >= 0.0);
    }

    #[test]
    fn many_are_as_one() {
        let line: Vec<f32> = (0..29).map(|place| ((place * 7) % 29) as f32).collect();
        assert_eq!((Many::sum(&line), Many::most(&line)), (406.0, 28.0));
        let (mut spread, mut room) = (vec![1.0, 2.0, 4.0], Vec::new());
        Many::spread(&mut spread, &mut room, 2.0, 1.0, 0.5);
        assert_eq!(spread, [4.0, 7.5, 10.0]);
    }
}
