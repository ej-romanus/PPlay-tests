//! How many posters stand beside each other, and how large they are.

use crate::look::{Measures, MeasuresKind, Theme};
use pplay_draw::{Size, size};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PosterGrid {
    pub columns: usize,
    pub poster: Size,
    /// Between the columns. What is left over from whole points goes in there, so that the last one ends at the margin.
    pub gap: f64,
}

impl PosterGrid {
    /// - `width`: between the margins.
    /// - `scale`: how large the viewer wants them.
    pub fn new(width: f64, gap: f64, is_phone: bool, scale: f64) -> PosterGrid {
        let columns = (((width + gap) / (if is_phone { 100.0 } else { 160.0 } * scale + gap)) as usize).max(if scale > 1.0 { 2 } else { 3 });
        let (count, gaps) = (columns as f64, (columns - 1) as f64);
        let side = ((width - gap * gaps) / count).floor().max(1.0);
        PosterGrid { columns, poster: size(side, (side * 1.5).round()), gap: gap.max((width - side * count) / gaps) }
    }

    /// Of a page full of them, such as the library. It is no wider than this.
    pub fn of(measures: &Measures, theme: &Theme) -> PosterGrid {
        PosterGrid::new(measures.grid() - 2.0 * measures.margin(), theme.gap, measures.kind() == MeasuresKind::Phone, measures.poster_scale * measures.growth())
    }
}
