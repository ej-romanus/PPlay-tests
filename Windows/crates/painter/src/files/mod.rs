//! The viewer's shaders: files that were written for mpv, in the format of libplacebo (https://libplacebo.org/custom-shaders/). They are read here, translated on the viewer's own
//! computer and kept, so that a film waits for that once at most, and never stands still for it.

#[cfg(all(test, windows))]
mod card_tests;
#[cfg(windows)]
mod make;
mod reader;
#[cfg(windows)]
mod run;
#[cfg(any(windows, test))]
mod translate;
#[cfg(test)]
mod tests;

pub use reader::Problem;
#[cfg(windows)]
pub(crate) use reader::WRONG;
#[cfg(windows)]
pub(crate) use run::{Card, Files, Kept, Parts};

/// Why a file can't be used, as far as reading it shows that. Quick enough for a list of them. What only its translation finds is in [`crate::State::problem`] once it is used.
pub fn problem(file: &[u8]) -> Option<Problem> { reader::read(&String::from_utf8_lossy(file)).err() }

/// One that the painter does in a pass or two less when it is left out: it makes a picture smaller for the network that enlarges it once more, and without one after it only detail would be lost.
#[cfg(any(windows, test))]
fn counts(names: &[&str], at: usize) -> bool {
    names[at] != "Anime4K_AutoDownscalePre_x4.glsl" || !names[..at].iter().any(|name| name.starts_with("Anime4K_Upscale")) || names[at + 1..].iter().any(|name| name.starts_with("Anime4K_Upscale"))
}
/// How what a file made larger is sized: as crisp as it is, or softer. The ones that sharpen as well (DS) are closer with the softer way, and so is what nobody knows.
#[cfg(any(windows, test))]
fn is_crisp(name: &str) -> Option<bool> {
    let enlarges = !name.contains("Chroma") && ["ArtCNN", "FSRCNNX", "CuNNy", "nnedi3", "ravu"].iter().any(|start| name.starts_with(start));
    enlarges.then(|| !name.trim_end_matches(".glsl").ends_with("DS"))
}
