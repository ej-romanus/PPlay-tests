//! Looks for pictures in one place after the other.

use pplay_base::net::Url;

/// How far the search for one picture is.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureSearch<Way> {
    /// The picture to show. `None` while the next place is asked, and when there is none anywhere.
    pub address: Option<Url>,
    /// The places that weren't tried yet.
    pub left: Vec<Way>,
}

impl<Way> PictureSearch<Way> {
    pub fn to_ask(left: Vec<Way>) -> Self { PictureSearch { address: None, left } }
    pub fn is_over(&self) -> bool { self.address.is_none() && self.left.is_empty() }
    pub fn is_asking(&self) -> bool { self.address.is_none() && !self.left.is_empty() }
    /// Nothing was at the address.
    pub fn without_address(self) -> Self { PictureSearch { address: None, ..self } }
}

/// Looks for pictures in one place after the other. Window's thread only.
///
/// A view goes on with it until a picture is there, or no place is left: it shows `address` of what it found last or else of [`PictureFinder::search`],
/// calls [`PictureFinder::next`] while the search `is_asking`, and when nothing was at the address goes on with [`PictureSearch::without_address`].
/// When that leaves no place, it calls `next` once more all the same, so that it is known the next time.
pub trait PictureFinder: 'static {
    type Wanted: Clone + PartialEq + 'static;
    type Way: Clone + PartialEq + 'static;

    /// Where the search is now, without asking anyone.
    fn search(&self, wanted: &Self::Wanted) -> PictureSearch<Self::Way>;
    /// Goes on to the next place that has a picture. Call it when there is no address, or when nothing was there.
    fn next(&self, search: PictureSearch<Self::Way>, wanted: &Self::Wanted) -> impl Future<Output = PictureSearch<Self::Way>>;
}
