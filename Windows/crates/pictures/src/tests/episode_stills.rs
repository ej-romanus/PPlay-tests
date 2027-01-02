use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pplay_base::dates::Date;
use pplay_base::exec::run_until;
use pplay_base::net::Url;
use pplay_logic::anime::{AnimeIndex, Fetch, Now};
use pplay_logic::pictures::WantedStill;

use super::{Folder, url};
use crate::{EpisodeStills, Listed, PictureFinder, TVmaze};

/// Shaped as TVmaze answers.
const EPISODES: &[u8] = br#"
    [{"id": 1, "name": "The First Finger", "season": 1, "number": 1, "airstamp": "2020-10-02T16:25:00+00:00",
      "image": {"medium": "https://pictures.example/m/1.jpg", "original": "https://pictures.example/1.jpg"}},
     {"id": 2, "name": "Hidden Stock", "season": 2, "number": 1, "airstamp": "2023-07-06T14:56:00+00:00",
      "image": {"medium": "https://pictures.example/m/2.jpg", "original": "https://pictures.example/2.jpg"}},
     {"id": 3, "name": "Hidden Stock, Part 2", "season": 2, "number": 2, "airstamp": "2023-07-13T14:56:00+00:00", "image": null}]"#;

/// Stands in for TVmaze. It counts what it is asked.
struct List { asked: RefCell<Vec<String>>, status: Cell<u16>, now: Cell<Date>, folder: Folder }

impl List {
    fn new() -> Rc<List> {
        Rc::new(List { asked: RefCell::default(), status: Cell::new(200), now: Cell::new(Date::from_1970(1_800_000_000.0)), folder: Folder::new() })
    }

    fn answer(&self, address: &Url) -> (u16, Vec<u8>) {
        self.asked.borrow_mut().push(address.to_string());
        if self.status.get() != 200 { return (self.status.get(), vec![]) }
        if address.path() == "/lookup/shows" { return if address.query() == Some("imdb=tt12343534") { (200, br#"{"id": 48450, "name": "Curses"}"#.to_vec()) }
            else { (404, b"null".to_vec()) } }
        (200, EPISODES.to_vec())
    }

    fn now(self: &Rc<Self>) -> Now { let list = self.clone(); Rc::new(move || list.now.get()) }

    fn maze(self: &Rc<Self>) -> Rc<TVmaze> {
        let list = self.clone();
        let fetch: Fetch = Rc::new(move |address| { let answer = list.answer(&address); Box::pin(async move { Some(answer) }) });
        Rc::new(TVmaze::with(self.folder.0.clone(), fetch.clone(), AnimeIndex::with(self.folder.0.join("Anime.json"), fetch, self.now()), self.now()))
    }

    fn stills(self: &Rc<Self>) -> Rc<EpisodeStills> { Rc::new(EpisodeStills::with(self.maze(), self.now())) }
}

fn day(text: &str) -> Date { Date::from_iso(&format!("{text}T15:00:00Z")).unwrap() }

fn wanted(season: i64, episode: i64, name: &str) -> WantedStill {
    WantedStill { id: format!("tt12343534:{season}:{episode}"), name: name.into(), season: Some(season), episode: Some(episode), released: None, given: None,
        is_drawn: false }
}
fn on(wanted: WantedStill, released: &str) -> WantedStill { WantedStill { released: Some(day(released)), ..wanted } }
fn given(wanted: WantedStill, given: &str) -> WantedStill { WantedStill { given: Some(url(given)), ..wanted } }
fn drawn(wanted: WantedStill) -> WantedStill { WantedStill { is_drawn: true, ..wanted } }

fn listed(season: i64, number: Option<i64>, name: &str, aired: Option<&str>) -> Listed {
    Listed { name: name.into(), season: Some(season), number, aired: aired.map(|aired| day(aired).since_1970()),
        picture: Some(url(&format!("https://pictures.example/{season}-{}.jpg", number.unwrap_or(0)))) }
}
fn aired(season: i64, number: i64, name: &str, day: &str) -> Listed { listed(season, Some(number), name, Some(day)) }

fn matching(wanted: WantedStill, all: &[Listed]) -> Option<String> {
    TVmaze::matching(&wanted, all).map(|one| format!("{}x{}", one.season.unwrap_or(0), one.number.unwrap_or(0)))
}

// MARK: Which episode it is

#[test]
fn an_episode_is_known_by_its_name() {
    // Counted by year there, with a sign more here.
    let long = [aired(1999, 1, "I'm Luffa!", "1999-10-20"), aired(1999, 2, "The Great Swordsman", "1999-11-17")];
    assert_eq!(matching(wanted(1, 2, "Great Swordsman"), &long).as_deref(), Some("1999x2"));
    assert_eq!(matching(wanted(1, 1, "I’m Lúffa"), &long).as_deref(), Some("1999x1"));
    // The add-on gives every episode the same day.
    let two = [aired(7, 25, "Search Committee (1)", "2011-05-19"), aired(7, 26, "Search Committee (2)", "2011-05-19")];
    assert_eq!(matching(on(wanted(7, 26, "Search Committee, Part 2"), "2001-01-31"), &two).as_deref(), Some("7x26"));
}

#[test]
fn a_name_that_comes_twice_needs_its_number_or_its_day() {
    let twice = [aired(1, 4, "Home", "2020-01-04"), aired(3, 9, "Home", "2022-01-04")];
    assert_eq!(matching(wanted(3, 9, "Home"), &twice).as_deref(), Some("3x9"));
    assert_eq!(matching(on(wanted(5, 1, "Home"), "2022-01-05"), &twice).as_deref(), Some("3x9"));
    assert_eq!(matching(wanted(5, 1, "Home"), &twice), None);
}

#[test]
fn a_name_of_another_season_needs_its_day() {
    // The list calls the later one something else.
    let all = [aired(2005, 28, "Reunion", "2005-07-19"), aired(2007, 5, "Together Again", "2007-02-07")];
    assert_eq!(matching(on(wanted(6, 5, "Reunion"), "2007-02-08"), &all).as_deref(), Some("2007x5"));
    assert_eq!(matching(on(wanted(6, 5, "Reunion"), "2009-02-08"), &all), None);
    // The lists can be weeks apart, and more if the add-on's day is made up.
    assert_eq!(matching(on(wanted(6, 5, "Together Again"), "2007-03-08"), &all).as_deref(), Some("2007x5"));
    assert_eq!(matching(on(wanted(3, 12, "Salesmen"), "2001-01-31"), &[aired(3, 13, "Salesmen", "2007-01-11")]).as_deref(), Some("3x13"));
}

#[test]
fn a_name_in_another_language_needs_a_day_of_its_own() {
    let weekly = [aired(2, 1, "Avsnitt ett", "2013-09-22"), aired(2, 2, "Det andra", "2013-09-29")];
    assert_eq!(matching(on(wanted(2, 2, "The Second One"), "2013-09-30"), &weekly).as_deref(), Some("2x2"));
    assert_eq!(matching(on(wanted(2, 2, "The Second One"), "2013-10-06"), &weekly), None);
    assert_eq!(matching(wanted(2, 2, "The Second One"), &weekly), None);
    let at_once = [aired(1, 1, "Uno", "2017-05-02"), aired(1, 2, "Dos", "2017-05-02")];
    assert_eq!(matching(on(wanted(1, 2, "Two"), "2017-05-02"), &at_once), None);
}

#[test]
fn episodes_without_names_need_both_number_and_day() {
    let plain = [aired(1, 1, "Episode 1", "2017-05-02"), aired(1, 2, "Episode 2", "2017-05-02")];
    assert_eq!(matching(on(wanted(1, 2, "Episode 2"), "2017-05-02"), &plain).as_deref(), Some("1x2"));
    assert_eq!(matching(wanted(1, 2, "Episode 2"), &plain), None);
    assert_eq!(matching(wanted(4, 1, "Episode 1"), &plain), None);        // not out yet
    // The lists are a week apart.
    let bridge = [aired(1, 1, "Avsnitt 1", "2011-09-28"), aired(1, 2, "Avsnitt 2", "2011-10-05")];
    assert_eq!(matching(on(wanted(1, 2, "Episode 2"), "2011-09-28"), &bridge), None);
    assert_eq!(matching(on(wanted(1, 2, "Episode 2"), "2011-10-05"), &bridge).as_deref(), Some("1x2"));
}

#[test]
fn a_special_is_not_the_episode_of_its_day() {
    let all = [aired(1, 1, "Pilot", "2020-01-01"), listed(1, None, "Behind the Pilot", Some("2020-01-01"))];
    assert_eq!(matching(on(wanted(0, 1, "Making of"), "2020-01-01"), &all), None);
    assert_eq!(matching(on(wanted(0, 1, "Behind the Pilot"), "2020-01-01"), &all).as_deref(), Some("1x0"));
    assert_eq!(matching(on(wanted(1, 1, "Der Anfang"), "2020-01-01"), &all).as_deref(), Some("1x1"));
}

// MARK: Where its picture is

const DEAD: &str = "https://episodes.metahub.space/tt12343534/2/1/w780.jpg";

/// What is shown in the end, when only TVmaze's pictures are there.
fn shown(wanted: WantedStill, stills: &Rc<EpisodeStills>) -> Option<String> {
    let stills = stills.clone();
    run_until(async move {
        let mut search = stills.search(&wanted);
        while !search.is_over() && search.address.as_ref().and_then(Url::host_str) != Some("pictures.example") { search = stills.next(search, &wanted).await }
        search.address.map(|address| address.path().trim_start_matches('/').to_owned())
    })
}

fn picture(maze: &Rc<TVmaze>, wanted: WantedStill) -> Option<Option<Url>> {
    let maze = maze.clone(); run_until(async move { maze.picture(&wanted).await.map(|found| found.picture) })
}

#[test]
fn a_picture_that_is_there_asks_nobody() {
    let list = List::new();
    let search = list.stills().search(&given(wanted(2, 1, "Hidden Stock"), "https://films.example/2-1.jpg"));
    assert!(search.address.as_ref().unwrap().host_str() == Some("films.example") && !search.is_asking() && !search.is_over());
    assert!(list.asked.borrow().is_empty());
}

#[test]
fn a_dead_address_is_replaced_from_the_list() {
    let list = List::new();
    let (stills, first) = (list.stills(), given(wanted(2, 1, "Hidden Stock"), DEAD));
    assert_eq!(shown(first.clone(), &stills).as_deref(), Some("2.jpg"));
    assert_eq!(*list.asked.borrow(), ["https://api.tvmaze.com/lookup/shows?imdb=tt12343534", "https://api.tvmaze.com/shows/48450/episodes?specials=1"]);
    // Known at once the next time.
    assert_eq!(stills.search(&first).address.unwrap().path(), "/2.jpg");
    // The list has this one, but no picture of it.
    assert_eq!(shown(given(wanted(2, 2, "Hidden Stock (2)"), DEAD), &stills), None);
    assert_eq!(list.asked.borrow().len(), 2);
    // Kept on the device, also when the list can't be reached.
    super::wait("nothing is written", || { pplay_base::exec::run_due(); list.folder.0.join("TVmazeEpisodes.json").exists()
        && list.folder.0.join("TVmazeShows.json").exists() });
    list.status.set(503);
    assert_eq!(shown(first, &list.stills()).as_deref(), Some("2.jpg"));
}

#[test]
fn later_seasons_of_drawn_series_ask_the_list_first() {
    let list = List::new();
    let stills = list.stills();
    assert!(stills.search(&drawn(given(wanted(2, 1, "Hidden Stock"), DEAD))).is_asking());
    assert!(stills.search(&drawn(given(wanted(1, 1, "The First Finger"), DEAD))).address.is_some());
    assert!(stills.search(&drawn(given(wanted(2, 1, "Hidden Stock"), "https://films.example/2-1.jpg"))).address.is_some());
    // Without an answer it is what the add-on said, and only then nothing.
    let unknown = drawn(given(wanted(3, 1, "Unheard Of"), DEAD));
    let (inner, asked) = (stills.clone(), unknown.clone());
    let (found, rest) = run_until(async move { let found = inner.next(inner.search(&asked), &asked).await;
        let rest = inner.next(found.clone(), &asked).await; (found, rest) });
    assert!(found.address == unknown.given && found.left.is_empty());
    assert!(rest.is_over());
    assert!(stills.search(&unknown).is_over());
    // It is looked for again after a while.
    list.now.set(list.now.get() + 11.0 * 60.0);
    assert!(!stills.search(&unknown).is_over());
}

#[test]
fn what_is_hidden_from_the_viewer_is_not_looked_for() {
    let stills = List::new().stills();
    assert!(stills.search(&wanted(2, 1, "")).is_over());
    assert!(stills.search(&wanted(2, 1, "Hidden Stock")).is_asking());
}

#[test]
fn a_series_the_list_does_not_have_is_asked_about_once() {
    let list = List::new();
    let (maze, of) = (list.maze(), |id: &str, episode| WantedStill { id: id.into(), ..wanted(1, episode, "A") });
    for episode in 1..=3 { assert_eq!(picture(&maze, of(&format!("tt5:1:{episode}"), episode)), Some(None)) }        // that is an answer too
    assert_eq!(list.asked.borrow().len(), 1);
    // Ids that aren't IMDb's are nobody's business.
    assert_eq!(picture(&maze, of("home:3:1", 1)), Some(None));
    assert_eq!(list.asked.borrow().len(), 1);
}

#[test]
fn a_list_that_cannot_be_reached_is_left_alone_for_a_moment() {
    let list = List::new();
    list.status.set(500);
    let maze = list.maze();
    for episode in 1..=5 { assert_eq!(picture(&maze, wanted(2, episode, "A")), None) }
    assert_eq!(list.asked.borrow().len(), 1);
    list.status.set(200);
    list.now.set(list.now.get() + 16.0 * 60.0);
    assert!(picture(&maze, wanted(2, 1, "Hidden Stock")).flatten().is_some());
}
