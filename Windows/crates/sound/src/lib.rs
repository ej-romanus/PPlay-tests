//! Shapes sound and gives it to the speakers. See `docs/engine.md`.

pub mod bursts;
mod clock;
pub mod ear;
mod line;
pub mod mix;
mod output;
pub mod resample;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod ring;
pub mod shape;
mod speaker;
pub mod speech_net;
pub mod stretch;
#[cfg(windows)]
pub mod windows;

pub use clock::{Clock, LOCK, Reading};
pub use ear::{Ear, Memory};
pub use line::{Line, Manner};
pub use output::{Counting, Format, Kind, Output, OutputWish, Played, Way};
pub use shape::Look;
pub use speaker::{News, Speaker};
