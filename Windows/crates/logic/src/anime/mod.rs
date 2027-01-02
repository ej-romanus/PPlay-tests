//! What is known about anime, and how its episodes are counted.

mod anime_advice;
mod anime_counts;
mod anime_index;
mod anime_release;
mod anime_sequel;
mod kept_answers;

pub use anime_advice::{AnimeAdvice, ReleaseLibrary};
pub use anime_counts::AnimeCounts;
pub use anime_index::{AnimeEntry, AnimeIndex, AnimeNumber, Site};
pub use anime_release::{AnimeRelease, Rank, ReleaseAdvice, ReleaseFile};
pub(crate) use anime_release::{ending_of, lines_of};
pub use anime_sequel::AnimeSequel;
pub use kept_answers::{Fetch, KeptAnswers, Now, PublicList};

#[cfg(test)]
mod tests;
