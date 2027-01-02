//! Openings, recaps and credits: where they are, and how they are left out.

mod anime_numbers;
mod skip_finder;
mod skip_lists;
mod skip_memory;
mod skip_names;
mod skip_part;
mod skip_vote;
mod skipper;

pub use anime_numbers::{AnimeNumbers, AskJson, FoundNumbers};
pub use skip_finder::{AskData, FoundParts, SkipFinder};
pub use skip_lists::{SkipAnswer, SkipList};
pub use skip_memory::SkipMemory;
pub use skip_names::SkipNames;
pub use skip_part::{SkipKind, SkipPart, VideoNumber};
pub use skip_vote::SkipVote;
pub use skipper::{SkipOffer, Skipper};

#[cfg(test)]
mod tests;
