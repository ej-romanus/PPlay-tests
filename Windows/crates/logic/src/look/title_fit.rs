//! How a big title goes on at most two lines.

/// How a big title goes on at most two lines: the largest of four sizes that fits, broken where both lines are most alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleFit {
    pub size: f64,
    /// How many words the first line has. `None` for one line, or when not even the smallest size fits.
    pub first_line: Option<usize>,
}

impl TitleFit {
    pub const SIZES: [f64; 4] = [1.0, 0.84, 0.7, 0.58];

    /// - `words`: the width of each word at full size.
    pub fn new(words: &[f64], space: f64, width: f64) -> TitleFit {
        let line = |part: &[f64]| part.iter().sum::<f64>() + space * part.len().saturating_sub(1) as f64;
        let whole = line(words);
        let best = (1..words.len()).map(|at| (at, line(&words[..at]).max(line(&words[at..])))).min_by(|one, other| one.1.total_cmp(&other.1));
        for size in TitleFit::SIZES {
            let room = width / size;
            if whole <= room { return TitleFit { size, first_line: None } }
            if let Some((at, longest)) = best && longest <= room { return TitleFit { size, first_line: Some(at) } }
        }
        TitleFit { size: TitleFit::SIZES[3], first_line: None }
    }
}
