//! Public lists of films and series: what they are, where they are found, and what is in them.

mod found_lists;
mod kept_lists;
mod list_card;
mod list_finder;
mod list_page;
mod list_reader;
mod list_words;
mod loose;
mod mdblist;
mod rater;
mod title_list;

pub use found_lists::{Found, FoundLists, KeyLine, LinkedList, ListIdeas};
pub use kept_lists::KeptLists;
pub use list_card::ListCard;
pub use list_finder::{AddonList, ListFinder};
pub use list_page::{ListLack, ListPage};
pub use list_reader::{ListReader, ListState, ListWish};
pub use list_words::{LinkedTo, ListFit, ListWords};
pub use loose::Loose;
pub use mdblist::{MdbFailure, MdbFetch, MdbList, MdbPage};
pub use rater::Rater;
pub use title_list::{ListKind, ListOrder, ListedPage, ListedTitle, TitleList};

#[cfg(test)]
mod tests;
