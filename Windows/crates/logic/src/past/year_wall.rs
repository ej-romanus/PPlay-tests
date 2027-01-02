//! How many posters stand beside each other so that all of them fit, and how large they are.

use super::{Year, YearTitle};
use pplay_draw::{Size, size};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YearWall { pub columns: usize, pub poster: Size }

impl YearWall {
    pub const GAP: f64 = 6.0;
    /// More would be too small to see, and take their time to load.
    pub const MOST: usize = 60;

    pub fn new(count: usize, room: Size) -> YearWall {
        let (gap, count) = (YearWall::GAP, count.max(1));
        let mut columns = 3;
        let width = loop {
            let rows = count.div_ceil(columns) as f64;
            let width = ((room.w - gap * (columns - 1) as f64) / columns as f64).floor();
            // As high as the rows are, or else no wider than the height lets them be.
            if columns >= count || rows * width * 1.5 + (rows - 1.0) * gap <= room.h || width < 24.0 {
                break width.min(((room.h - (rows - 1.0) * gap) / rows / 1.5).floor())
            }
            columns += 1;
        }.max(1.0);
        YearWall { columns, poster: size(width, (width * 1.5).floor()) }
    }

    /// Those that stand on it.
    pub fn titles(year: &Year) -> &[YearTitle] { &year.titles()[..year.titles().len().min(YearWall::MOST)] }
}

/// The year as one picture to send, 1080 x 1920. It is only drawn once someone sends it, with the posters that the page has already. It has titles and
/// numbers, and nobody's name.
pub struct YearShare;

impl YearShare {
    pub const SIZE: Size = Size { w: 360.0, h: 640.0 };
    /// So many of the picture's points for each of these.
    pub const SCALE: f64 = 3.0;
    /// Of the JPEG.
    pub const QUALITY: f64 = 0.9;
    pub const SIDE: f64 = 24.0;
    /// Above and below everything.
    pub const EDGE: f64 = 44.0;

    pub fn wall(year: &Year) -> YearWall { YearWall::new(YearWall::titles(year).len(), size(YearShare::SIZE.w - 2.0 * YearShare::SIDE, 420.0)) }
}
