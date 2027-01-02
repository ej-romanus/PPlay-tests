//! Films or series that are most like one.

use crate::core::Poster;
use crate::letterboxd::SeenTitles;

/// Films or series that are most like this one, without those that the viewer has seen or begun. Left out when there are too few.
pub struct MoreLikeThis;

const FEWEST: usize = 3;
const MOST: usize = 20;

impl MoreLikeThis {
    pub fn shown<'a>(found: &'a [Poster], seen: &SeenTitles) -> Vec<&'a Poster> {
        let new: Vec<&Poster> = found.iter().filter(|poster| !seen.contains_poster(poster)).take(MOST).collect();
        if new.len() < FEWEST { vec![] } else { new }
    }
}
