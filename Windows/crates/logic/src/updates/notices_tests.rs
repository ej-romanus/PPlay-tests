use super::*;
use crate::core::{CalendarMonth, Coming, LoadState};
use crate::downloads::Download;
use crate::shell::{FilmAbout, TitleRef};
use crate::platform::Later;
use pplay_base::exec::run_until;
use pplay_base::{AppLanguage, Calendar, Date, Settings};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Keeps what it is given instead of showing it.
struct FakeNotes { notes: RefCell<BTreeMap<String, Note>>, allows: bool }

impl FakeNotes {
    fn new(allows: bool) -> Rc<FakeNotes> { Rc::new(FakeNotes { notes: RefCell::default(), allows }) }
}

impl NoteCenter for FakeNotes {
    fn ask(&self) -> Later<bool> { let allows = self.allows; Box::pin(async move { allows }) }
    fn waiting(&self) -> Later<Vec<String>> { let ids = self.notes.borrow().keys().cloned().collect(); Box::pin(async { ids }) }
    fn put(&self, note: Note) -> Later<()> { self.notes.borrow_mut().insert(note.id.clone(), note); Box::pin(async {}) }
    fn remove(&self, ids: Vec<String>) -> Later<()> { for id in ids { self.notes.borrow_mut().remove(&id); } Box::pin(async {}) }
}

fn calendar() -> Calendar { Calendar::new("Europe/Amsterdam", 1) }
fn time(day: i64, hour: i64) -> Date { calendar().date(2026, 5, day, hour, 0, 0).unwrap() }

fn episode(number: i64, title: &str, season: i64, released: Date) -> Coming {
    Coming {
        id: format!("{title}:{season}:{number}"), title: title.into(), r#type: "series".into(), name: format!("Series {title}"), poster: None, episode_name: None,
        season: Some(season), episode: Some(number), released,
    }
}

fn month(episodes: Vec<Coming>) -> CalendarMonth { CalendarMonth { year: 2026, month: 5, state: LoadState::Ready, episodes, ..CalendarMonth::default() } }
fn notes(episodes: Vec<Coming>) -> Vec<Note> { AppLanguage::set("en"); Notices::notes(&[month(episodes)], time(10, 12), &calendar()) }
fn texts(notes: &[Note]) -> Vec<&str> { notes.iter().map(|note| note.text.as_str()).collect() }

#[test]
fn only_what_is_still_to_come_is_told() {
    let found = notes(vec![episode(2, "tt1", 2, time(12, 20)), episode(1, "tt1", 2, time(9, 20)), episode(1, "tt2", 0, time(12, 20))]);
    assert_eq!(found.iter().map(|note| note.title.as_str()).collect::<Vec<_>>(), ["Series tt1"]);
    assert_eq!((found[0].text.as_str(), found[0].date), ("S2 E2 is out.", Some(time(12, 20))));
    assert_eq!(found[0].opens, Some(TitleRef { video: Some("tt1:2:2".into()), ..TitleRef::new("series", "tt1", "Series tt1") }));
}

#[test]
fn nobody_is_woken_up() {
    for (released, told) in [(time(12, 3), time(12, 9)), (time(12, 23), time(13, 9)), (time(12, 9), time(12, 9))] {
        assert_eq!(notes(vec![episode(1, "tt1", 2, released)])[0].date, Some(told));
    }
}

#[test]
fn a_season_on_one_day_is_one_message() {
    let mut all: Vec<Coming> = (1..=8).map(|number| episode(number, "tt1", 2, time(12, 10))).collect();
    all.extend([episode(9, "tt1", 2, time(13, 10)), episode(1, "tt2", 2, time(12, 11))]);
    let found = notes(all);
    assert_eq!(texts(&found), ["8 new episodes are out.", "S2 E1 is out.", "S2 E9 is out."]);
    assert!(found[0].id != found[1].id && found[1].id != found[2].id && found[0].id != found[2].id);
    // An episode at the edge of two months is in both.
    let edge = month(vec![episode(1, "tt1", 2, time(31, 10))]);
    assert_eq!(texts(&Notices::notes(&[edge.clone(), edge], time(10, 12), &calendar())), ["S2 E1 is out."]);
    assert_eq!(notes((1..=80).map(|number| episode(1, &format!("tt{number}"), 2, time(12, 10))).collect()).len(), 50);
}

#[test]
fn they_are_off_until_the_viewer_wants_them() {
    run_until(async {
        let center = FakeNotes::new(true);
        let notices = Notices::with(center.clone());
        let count = || center.notes.borrow().len();
        assert!(NoticeSubject::ALL.iter().all(|subject| !notices.wants(*subject)));
        notices.say(&Download::example()).await;
        notices.give(notes(vec![episode(1, "tt1", 2, time(12, 10))])).await;
        assert_eq!(count(), 0);

        for subject in NoticeSubject::ALL { notices.set(subject, true).await }
        let again = Notices::with(center.clone());
        assert!(NoticeSubject::ALL.iter().all(|subject| notices.wants(*subject) && again.wants(*subject)));
        notices.say(&Download::example()).await;
        notices.give(notes(vec![episode(1, "tt1", 2, time(12, 10)), episode(2, "tt1", 2, time(13, 10))])).await;
        assert_eq!(count(), 3);
        // The series left the library, or the day changed.
        notices.give(notes(vec![episode(2, "tt1", 2, time(14, 10))])).await;
        assert_eq!(center.notes.borrow().values().filter_map(|note| note.date).collect::<Vec<_>>(), [time(14, 10)]);
        assert_eq!(count(), 2);
        notices.set(NoticeSubject::Episodes, false).await;
        assert!(count() == 1 && center.notes.borrow().values().all(|note| note.date.is_none()));
    })
}

#[test]
fn a_refusal_is_said() {
    run_until(async {
        let notices = Notices::with(FakeNotes::new(false));
        notices.set(NoticeSubject::Downloads, true).await;
        assert!(notices.is_refused() && !notices.wants(NoticeSubject::Downloads) && Settings::bool(NoticeSubject::Downloads.key()) == Some(false));
    })
}

#[test]
fn a_download_says_what_it_is() {
    AppLanguage::set("en");
    let mut download = Download::example();
    download.title = TitleRef::new("series", "tt1", "Kestrel Station");
    download.about = FilmAbout { title: "Kestrel Station".into(), detail: Some("S1 E4, Airlock".into()), ..FilmAbout::default() };
    let note = Notices::note(&download);
    assert_eq!((note.text.as_str(), note.title.as_str(), note.opens), ("Season 1, episode 4 is ready to watch.", "Kestrel Station", None));
}
