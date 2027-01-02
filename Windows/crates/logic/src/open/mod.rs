//! Links and files that someone opens with PPlay.

mod film_file;
mod recent_links;

pub use film_file::FilmFile;
pub use recent_links::{RecentLink, RecentLinks};

#[cfg(test)]
mod tests;
