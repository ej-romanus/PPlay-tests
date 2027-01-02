//! Rows below each other in a list that only makes what is in sight. The posters that a flick sideways or a scroll down brings next are made
//! while one looks at a row, so that they are there at once and don't fade in.

use std::time::Duration;

/// Which posters to make while one looks at a row.
pub struct PosterRows;

impl PosterRows {
    /// Not for a row that only flies past. Nor without a connection, under a film, or while data is dear.
    pub const WAIT: Duration = Duration::from_millis(250);

    /// How many posters stand beside each other on a page, and one that is partly seen.
    pub fn columns(page: f64, poster: f64, gap: f64) -> usize { (page / (poster + gap)) as usize + 1 }

    /// - `own`: the row's.
    /// - `below`: of the first row after this one that has some.
    pub fn next<'a, P>(own: &'a [P], below: &'a [P], columns: usize) -> impl Iterator<Item = &'a P> {
        own.iter().skip(columns).take(6).chain(below.iter().take(columns))
    }

    /// The posters of the first row after this one that has some.
    pub fn below<'a, R, P>(rows: &'a [R], row: usize, posters: impl Fn(&'a R) -> &'a [P]) -> &'a [P] {
        rows.iter().skip(row + 1).map(posters).find(|found| !found.is_empty()).unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_next_is_beside_and_below() {
        let rows: [Vec<i32>; 4] = [(0..20).collect(), vec![], (100..120).collect(), vec![]];
        let columns = PosterRows::columns(370.0, 116.0, 8.0);
        assert_eq!(columns, 3);
        let below = PosterRows::below(&rows, 0, |row| row);
        assert_eq!(PosterRows::next(&rows[0], below, columns).copied().collect::<Vec<_>>(), [3, 4, 5, 6, 7, 8, 100, 101, 102]);
        assert!(PosterRows::below(&rows, 2, |row| row).is_empty());
    }
}
