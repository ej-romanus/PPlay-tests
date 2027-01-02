//! The page of Settings for the profile on Letterboxd, and the sheet with Letterboxd's own page.

use super::{LetterboxdDiary, Purpose};
use pplay_base::tr;

pub struct LetterboxdPage;

impl LetterboxdPage {
    pub fn brings_in(films: &LetterboxdDiary) -> String { if films.brought_in.is_none() { tr!("Bring in all your films") } else { tr!("Bring in all your films again") } }

    /// At the top of the sheet.
    pub fn name(purpose: &Purpose) -> String {
        match purpose {
            Purpose::SignIn => tr!("Sign in to Letterboxd"),
            Purpose::Look | Purpose::Lists(_) => "Letterboxd".to_owned(),
            Purpose::BringIn => tr!("Bring in all your films"),
            Purpose::Film(film) => film.name.clone(),
        }
    }

    /// Above the page, where something has to be done there.
    pub fn advice(purpose: &Purpose) -> Option<String> {
        (*purpose == Purpose::BringIn).then(|| tr!("Click Export your data on this page, and PPlay takes the file. You don’t have to save or open it."))
    }

    /// Over the page while something is read.
    pub fn reading(purpose: &Purpose) -> String { if *purpose == Purpose::BringIn { tr!("Bringing in your films") } else { tr!("Getting your picture") } }
}
