//! Which pictures belong to what. So far only what an episode's own picture is looked up by, and where the usual ones are. Fetching and
//! keeping them is in `pplay_pictures`.

mod usual;
mod wanted_still;

pub use usual::usual;
pub use wanted_still::WantedStill;
