//! Who plays in titles and who made them, what else they did, and the films that belong together.

mod cast_strip;
mod faces;
mod film_order;
mod people_finder;
mod person;
mod person_page;
mod wikidata;
mod works;

pub use cast_strip::CastStrip;
pub use faces::Faces;
pub use film_order::{FilmOrder, FilmOrderRow, Member};
pub use people_finder::{FoundPeople, PeopleFinder};
pub use person::Person;
pub use person_page::PersonPage;
pub use wikidata::Wikidata;
pub use works::{Job, Work, WorkRow, WorkRows, Works};

#[cfg(test)]
mod tests;
