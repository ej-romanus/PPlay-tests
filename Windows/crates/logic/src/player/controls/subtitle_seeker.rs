//! Looks on the internet for what a film doesn't have in the viewer's language, without being asked, and says so when there is nothing.

use crate::player::tracks::{FoundSubtitle, SearchState, SubtitleSearch};
use pplay_base::exec::sleep;
use pplay_base::{TaskSlot, clock};
use std::rc::Rc;
use std::time::Duration;

/// What it asks of the player's model and of what plays with it.
pub trait SoughtFilm {
    /// The film would have subtitles in the viewer's language, and has none.
    fn seeks_subtitles(&self) -> bool;
    /// These were found for it.
    fn knows(&self, found: &[FoundSubtitle]);
    /// What the film's file is called.
    fn file_name(&self) -> String;
    /// The add-ons that were asked for subtitles haven't all answered.
    fn is_asking_addons(&self) -> bool;
    /// No panel is open, and the film isn't a clip that stands in for one.
    fn may_be_told(&self) -> bool;
    /// Says that there are none, with a way to look for them.
    fn tell_of_missing_subtitles(&self);
}

pub struct SubtitleSeeker { film: Rc<dyn SoughtFilm>, search: Rc<SubtitleSearch>, waiting: TaskSlot }

impl SubtitleSeeker {
    /// Everyone who was asked gets a moment to answer.
    const PATIENCE: Duration = Duration::from_secs(8);
    const LOOKS: Duration = Duration::from_millis(500);

    pub fn new(film: Rc<dyn SoughtFilm>, search: Rc<SubtitleSearch>) -> SubtitleSeeker { SubtitleSeeker { film, search, waiting: TaskSlot::new() } }

    /// Call it when this changes, and at the start.
    /// - `is_open`: the film is ready, and its sound tracks or subtitles are known.
    /// - `is_showing`: it has begun to move.
    pub fn changed(&self, is_open: bool, is_showing: bool) {
        if is_open && self.search.knows_film() && self.film.seeks_subtitles() { self.search.look(&self.film.file_name()) }
        if !(is_open && is_showing) { return self.waiting.cancel() }
        let (film, search) = (self.film.clone(), self.search.clone());
        self.waiting.start(async move {
            let end = clock::now() + SubtitleSeeker::PATIENCE;
            loop {
                sleep(SubtitleSeeker::LOOKS).await;
                let is_asking = search.state.peek() == SearchState::Seeking || film.is_asking_addons();
                if !is_asking || clock::now() >= end { break }
            }
            if film.may_be_told() { film.tell_of_missing_subtitles() }
        });
    }

    /// Call it when the search's state changes.
    pub fn searched(&self) {
        // What the viewer looks for under another name isn't for this film.
        if self.search.state.peek() == SearchState::Done && self.search.other.peek_with(Option::is_none) { self.film.knows(&self.search.found.peek()) }
    }
}
