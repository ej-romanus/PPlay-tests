//! The films that the viewer has lined up.

use crate::core::{Episode, Poster};
use crate::shell::TitleRef;
use pplay_base::tidy::Saved;
use pplay_base::{Settings, Signal, shared};
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// The films that the viewer has lined up. When a film is over, or a series has no episode left, the first of them plays. It leaves the queue once
/// it does. Saved on this device.
pub struct FilmQueue {
    /// In the order in which they play.
    films: Signal<Arc<Vec<TitleRef>>>,
}

shared!(FilmQueue);

impl FilmQueue {
    pub const KEY: &'static str = "FilmQueue";

    pub fn new() -> FilmQueue {
        let films = Saved::list(Settings::data(FilmQueue::KEY).as_deref(), &TitleRef::new("movie", "", ""), &["id"]).0;
        FilmQueue { films: Signal::new(Arc::new(films)) }
    }

    /// A series has an order of its own.
    pub fn takes(r#type: &str) -> bool { r#type == "movie" }

    pub fn films(&self) -> Arc<Vec<TitleRef>> { self.films.get() }
    pub fn holds(&self, id: &str) -> bool { self.films.with(|films| films.iter().any(|film| film.id == id)) }

    /// The one to play after this title, which can be in here too.
    /// - `lost`: nobody has these now, so one that can play goes first.
    pub fn first(&self, after: Option<&str>, lost: &FxHashSet<String>) -> Option<TitleRef> {
        self.films.with(|films| {
            let others = || films.iter().filter(|film| Some(film.id.as_str()) != after);
            others().find(|film| !lost.contains(film.played_id())).or_else(|| others().next()).cloned()
        })
    }

    pub fn add(&self, film: TitleRef) {
        if !FilmQueue::takes(&film.r#type) || self.has(&film.id) { return }
        self.change(|films| films.push(film));
    }

    /// Back to where it was, if it isn't in there again already.
    pub fn insert(&self, film: TitleRef, place: usize) {
        if self.has(&film.id) { return }
        self.change(|films| films.insert(place.min(films.len()), film));
    }

    pub fn remove(&self, id: &str) { self.change(|films| films.retain(|film| film.id != id)) }
    pub fn remove_all(&self, ids: &FxHashSet<String>) { self.change(|films| films.retain(|film| !ids.contains(&film.id))) }

    /// In or out.
    pub fn toggle(&self, film: TitleRef) { if self.has(&film.id) { self.remove(&film.id) } else { self.add(film) } }

    pub fn move_to(&self, id: &str, place: usize) {
        self.change(|films| {
            let Some(at) = films.iter().position(|film| film.id == id) else { return };
            let film = films.remove(at);
            films.insert(place.min(films.len()), film);
        })
    }

    /// As a list says it that the viewer has moved something in.
    /// - `shown`: what the list has. The one that plays isn't in it, and goes to the end.
    /// - `from`: the places of those that move, in order.
    /// - `to`: before which place of the list as it was.
    pub fn move_shown(&self, shown: &[TitleRef], from: &[usize], to: usize) {
        self.change(|films| {
            let goes = |place: &usize| from.contains(place);
            let stay = |places: std::ops::Range<usize>| places.filter(|place| !goes(place)).map(|place| shown[place].clone());
            let to = to.min(shown.len());
            let mut next: Vec<TitleRef> = stay(0..to).collect();
            next.extend((0..shown.len()).filter(goes).map(|place| shown[place].clone()));
            next.extend(stay(to..shown.len()));
            next.extend(films.iter().filter(|film| !shown.iter().any(|one| one.id == film.id)).cloned());
            *films = next;
        })
    }

    fn has(&self, id: &str) -> bool { self.films.peek_with(|films| films.iter().any(|film| film.id == id)) }

    fn change(&self, change: impl FnOnce(&mut Vec<TitleRef>)) {
        let before = self.films.peek();
        let mut next = Vec::clone(&before);
        change(&mut next);
        if next == *before { return }
        if next.is_empty() { Settings::remove(FilmQueue::KEY) } else { Settings::set_json(FilmQueue::KEY, &next) }
        self.films.set(Arc::new(next));
    }
}

impl Default for FilmQueue { fn default() -> FilmQueue { FilmQueue::new() } }

/// A film in the place of an episode, for what comes next in the player.
impl From<&TitleRef> for Episode {
    fn from(film: &TitleRef) -> Episode {
        Episode { id: film.played_id().into(), title: film.name.clone(), thumbnail: film.background.clone(), ..Episode::default() }
    }
}

impl From<&TitleRef> for Poster {
    fn from(film: &TitleRef) -> Poster {
        Poster {
            id: film.id.clone(), r#type: film.r#type.clone(), name: film.name.clone(), poster: film.poster.clone(), background: film.background.clone(),
            ..Poster::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Url;

    fn film(id: &str) -> TitleRef {
        TitleRef { poster: Url::parse(&format!("https://films.example/{id}.jpg")).ok(), ..TitleRef::new("movie", id, &format!("Film {id}")) }
    }
    fn queue(films: &[&str]) -> FilmQueue {
        Settings::alone();
        let queue = FilmQueue::new();
        for id in films { queue.add(film(id)) }
        queue
    }
    fn ids(queue: &FilmQueue) -> Vec<String> { queue.films().iter().map(|film| film.id.clone()).collect() }

    #[test]
    fn keeps_its_order_after_a_restart() {
        let queue = queue(&["1", "2", "3", "1"]);
        assert_eq!(ids(&queue), ["1", "2", "3"]);
        queue.move_to("3", 0);
        assert_eq!(*FilmQueue::new().films(), [film("3"), film("1"), film("2")]);
        queue.toggle(film("1"));
        assert_eq!(ids(&FilmQueue::new()), ["3", "2"]);
        queue.toggle(film("1"));
        assert_eq!(ids(&queue), ["3", "2", "1"]);
        for id in ["1", "2", "3"] { queue.remove(id) }
        assert!(Settings::data(FilmQueue::KEY).is_none());
    }

    #[test]
    fn what_is_taken_out_goes_back_to_its_place() {
        let queue = queue(&["1", "2", "3", "4"]);
        queue.remove("2");
        queue.insert(film("2"), 1);
        assert_eq!(ids(&queue), ["1", "2", "3", "4"]);
        queue.insert(film("2"), 0);
        assert_eq!(ids(&queue), ["1", "2", "3", "4"], "it is there already");
        queue.remove_all(&["1", "3", "4"].map(str::to_owned).into_iter().collect());
        queue.insert(film("4"), 9);
        assert_eq!(ids(&queue), ["2", "4"]);
    }

    #[test]
    fn only_takes_films() {
        let queue = queue(&[]);
        queue.add(TitleRef::new("series", "s", "Series"));
        assert!(queue.films().is_empty());
    }

    #[test]
    fn the_film_that_plays_is_not_next() {
        let (queue, none) = (queue(&["1"]), FxHashSet::default());
        let first = |after: Option<&str>, lost: &FxHashSet<String>| queue.first(after, lost).map(|film| film.id);
        assert!(first(Some("1"), &none).is_none() && first(None, &none).as_deref() == Some("1"));
        queue.add(film("2"));
        assert!(first(Some("1"), &none).as_deref() == Some("2") && first(Some("9"), &none).as_deref() == Some("1"));
        // Nobody has the first one now.
        let lost = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<FxHashSet<_>>();
        assert!(first(None, &lost(&["1"])).as_deref() == Some("2") && first(None, &lost(&["1", "2"])).as_deref() == Some("1"));
    }

    #[test]
    fn moves_as_the_list_shows_it() {
        let queue = queue(&["1", "2", "3", "4"]);
        // The first one plays, so the list doesn't have it.
        queue.move_shown(&queue.films()[1..], &[2], 0);
        assert_eq!(ids(&queue), ["4", "2", "3", "1"]);
        queue.move_to("4", 99);
        assert_eq!(ids(&queue), ["2", "3", "1", "4"]);
    }

    #[test]
    fn what_it_offers_to_add() {
        let poster = |id: &str, r#type: &str| Poster::from(&TitleRef::new(r#type, id, id));
        let all = [poster("1", "movie"), poster("2", "series"), poster("3", "movie"), poster("1", "movie"), poster("4", "movie")];
        let offered: Vec<&str> = crate::player::next::AddFilmsPanel::films(&all, Some("3")).iter().map(|film| film.id.as_str()).collect();
        assert_eq!(offered, ["1", "4"]);
    }
}
