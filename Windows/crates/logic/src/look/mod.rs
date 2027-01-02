//! How everything looks: colours, themes and sizes as plain values. What draws them is in `crates/app`.

mod format_badge;
#[allow(clippy::module_inception)]
mod look;
mod measures;
mod theme;
mod title_fit;
mod tone;

pub use format_badge::{BadgeNamePlace, BadgeShape, FormatBadge};
pub use look::Look;
pub use measures::{Measures, MeasuresKind, PosterSize};
pub use theme::{Border, Fade, Lettering, Stop, Theme, ThemeName};
pub use title_fit::TitleFit;
pub use tone::Tone;

#[cfg(test)]
mod tests;
