//! Films to line up while another one plays.

use pplay_base::tr;
use rustc_hash::FxHashSet;

use crate::core::Poster;
use crate::queue::FilmQueue;

/// Films to line up while another one plays: what waits in the library and what is like this one, or whatever the viewer looks for.
pub struct AddFilmsPanel;

impl AddFilmsPanel {
    /// The parts of the list, each with its name. What is in the library doesn't come again below.
    /// - `found`: what was found for the words in the field, or `None` while nothing is written there.
    pub fn parts<'a>(found: Option<&'a [Poster]>, library: &'a [Poster], alike: &'a [Poster], playing: Option<&str>) -> Vec<(Option<String>, Vec<&'a Poster>)> {
        let mut parts = match found {
            Some(found) => vec![(None, AddFilmsPanel::films(found, playing))],
            None => {
                let library = AddFilmsPanel::films(library, playing);
                let mut alike = AddFilmsPanel::films(alike, playing);
                alike.retain(|film| !library.iter().any(|kept| kept.id == film.id));
                vec![(Some(tr!("Waiting in your library")), library), (Some(tr!("More like this")), alike)]
            }
        };
        parts.retain(|(_, films)| !films.is_empty());
        parts
    }

    /// What it says when there is nothing in it.
    /// - `words`: in the field, without the spaces around them.
    pub fn lack(words: &str, is_done: bool) -> String {
        if words.is_empty() { return tr!("Search for a film to add it.") }
        if is_done { tr!("Nothing found") } else { tr!("Searching") }
    }

    /// Each only once, and not what plays.
    pub fn films<'a>(all: &'a [Poster], playing: Option<&str>) -> Vec<&'a Poster> {
        let mut seen: FxHashSet<(&str, &str)> = FxHashSet::default();
        all.iter().filter(|film| FilmQueue::takes(&film.r#type) && Some(film.id.as_str()) != playing).filter(|film| seen.insert((&film.r#type, &film.id)))
            .take(40).collect()
    }
}
