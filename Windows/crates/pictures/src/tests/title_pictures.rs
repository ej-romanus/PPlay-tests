use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use pplay_base::dates::Date;
use pplay_base::exec::run_until;
use pplay_base::net::Url;
use pplay_logic::anime::{AnimeIndex, Fetch};
use pplay_logic::look::Tone;
use pplay_logic::shell::TitleRef;

use super::{Folder, url};
use crate::{Drawing, PictureFinder, PictureKind, PictureSearch, TVmaze, TitlePictures, TitleWay, WantedPicture};

/// Stands in for TVmaze and the list of anime. It counts what it is asked.
struct Lists { asked: RefCell<Vec<String>>, status: Cell<u16>, folder: Folder }

impl Lists {
    fn new() -> Rc<Lists> { Rc::new(Lists { asked: RefCell::default(), status: Cell::new(200), folder: Folder::new() }) }

    fn answer(&self, address: &Url) -> (u16, Vec<u8>) {
        self.asked.borrow_mut().push(address.to_string());
        if self.status.get() != 200 { return (self.status.get(), vec![]) }
        if address.host_str() == Some("arm.haglund.dev") { return (200, br#"{"kitsu": 42765, "imdb": "tt12343534"}"#.to_vec()) }
        match address.query() {
            Some("imdb=tt12343534") => (200, br#"{"id": 48450, "image": {"medium": "https://pictures.example/m/show.jpg", "original": "https://pictures.example/show.jpg"}}"#.to_vec()),
            Some("imdb=tt5") => (200, br#"{"id": 5, "image": null}"#.to_vec()),
            _ => (404, b"null".to_vec()),
        }
    }

    fn pictures(self: &Rc<Self>) -> TitlePictures {
        let lists = self.clone();
        let fetch: Fetch = Rc::new(move |address| { let answer = lists.answer(&address); Box::pin(async move { Some(answer) }) });
        let (folder, now) = (&self.folder.0, Rc::new(Date::now));
        TitlePictures::with(Rc::new(TVmaze::with(folder.clone(), fetch.clone(), AnimeIndex::with(folder.join("Anime.json"), fetch, now.clone()),
            now.clone())), now)
    }
}

fn wanted(id: &str, kind: PictureKind, r#type: &str, poster: Option<&str>, background: Option<&str>) -> WantedPicture {
    WantedPicture::new(&TitleRef { poster: poster.map(url), background: background.map(url), ..TitleRef::new(r#type, id, "A") }, kind)
}
fn series(id: &str, poster: Option<&str>) -> WantedPicture { wanted(id, PictureKind::Poster, "series", poster, None) }

/// Every address that is tried when nothing is at any of them.
fn tried(wanted: WantedPicture, pictures: TitlePictures) -> Vec<String> {
    run_until(async move {
        let (mut search, mut all) = (pictures.search(&wanted), vec![]);
        while !search.is_over() {
            if let Some(address) = &search.address { all.push(address.to_string()) }
            search = pictures.next(search, &wanted).await;
        }
        all
    })
}

fn listed(pictures: TitlePictures, wanted: WantedPicture) -> (PictureSearch<TitleWay>, PictureSearch<TitleWay>) {
    run_until(async move { let found = pictures.next(PictureSearch::to_ask(vec![TitleWay::Listed]), &wanted).await; (found, pictures.search(&wanted)) })
}

#[test]
fn a_poster_that_is_there_asks_nobody() {
    let lists = Lists::new();
    let search = lists.pictures().search(&series("tt1", Some("https://films.example/1.jpg")));
    assert!(search.address.as_ref().unwrap().host_str() == Some("films.example") && !search.is_asking() && !search.is_over());
    assert!(lists.asked.borrow().is_empty());
}

#[test]
fn a_poster_is_looked_for_in_every_place() {
    let lists = Lists::new();
    assert_eq!(tried(series("tt12343534", Some("https://films.example/1.jpg")), lists.pictures()),
               ["https://films.example/1.jpg", "https://images.metahub.space/poster/medium/tt12343534/img", "https://pictures.example/show.jpg"]);
    assert_eq!(*lists.asked.borrow(), ["https://api.tvmaze.com/lookup/shows?imdb=tt12343534"]);
}

#[test]
fn the_place_that_has_nothing_is_not_asked_twice() {
    let (lists, dead) = (Lists::new(), "https://images.metahub.space/poster/small/tt5/img");
    assert_eq!(tried(series("tt5", Some(dead)), lists.pictures()), [dead]);
    // TVmaze has no films, and nobody knows a number of the add-on's own.
    assert_eq!(tried(wanted("tt5", PictureKind::Poster, "movie", Some(dead), None), lists.pictures()), [dead]);
    assert!(tried(wanted("home:3", PictureKind::Poster, "movie", None, None), lists.pictures()).is_empty());
    assert_eq!(lists.asked.borrow().len(), 1);
}

#[test]
fn a_poster_stands_in_for_a_wide_picture() {
    let wanted = wanted("tt5", PictureKind::Wide, "movie", Some("https://films.example/p.jpg"), Some("https://films.example/b.jpg"));
    assert_eq!(tried(wanted, Lists::new().pictures()), ["https://films.example/b.jpg", "https://images.metahub.space/background/medium/tt5/img",
        "https://films.example/p.jpg",
                                                        "https://images.metahub.space/poster/medium/tt5/img"]);
}

#[test]
fn nothing_else_is_tried_while_more_may_become_known() {
    let lists = Lists::new();
    assert!(tried(wanted("tt12343534", PictureKind::Wide, "series", Some("https://films.example/p.jpg"), None).decided(false), lists.pictures()).is_empty());
    assert_eq!(tried(wanted("tt12343534", PictureKind::Wide, "series", None, Some("https://films.example/b.jpg")).decided(false), lists.pictures()),
        ["https://films.example/b.jpg"]);
    assert!(lists.asked.borrow().is_empty());
}

#[test]
fn a_season_of_an_anime_has_the_poster_of_its_series() {
    assert_eq!(tried(series("kitsu:42765", None), Lists::new().pictures()), ["https://pictures.example/show.jpg"]);
}

#[test]
fn what_was_found_is_kept() {
    let (lists, show) = (Lists::new(), Some("https://pictures.example/show.jpg".to_owned()));
    let (found, kept) = listed(lists.pictures(), series("tt12343534", None));
    assert_eq!((found.address.map(String::from), kept.address.map(String::from)), (show.clone(), show.clone()));
    // On the device too, for when the list can't be reached.
    super::wait("nothing is written", || { pplay_base::exec::run_due(); lists.folder.0.join("TVmazeShows.json").exists() });
    lists.status.set(503);
    assert_eq!(listed(lists.pictures(), series("tt12343534", None)).0.address.map(String::from), show);
}

#[test]
fn a_list_that_does_not_answer_is_asked_again() {
    let lists = Lists::new();
    lists.status.set(503);
    let (found, kept) = listed(lists.pictures(), series("tt5", None));
    assert!(found.is_over() && !kept.is_over());
}

#[test]
fn a_drawing_keeps_its_colours_and_words_can_be_read_on_it() {
    let names = ["Curses", "The Long Low Tide", "ナルト", "A", ""];
    for name in names {
        let drawing = Drawing::new(&TitleRef::new("series", "tt1", name));
        assert!(drawing.tones() == Drawing::new(&TitleRef::new("series", "tt1", name)).tones() && (0.0..1.0).contains(&drawing.hue()));
        for tone in drawing.tones() { assert!(tone.contrast(Tone::WHITE) > 4.5) }
    }
    assert_eq!(names.iter().map(|name| Drawing::new(&TitleRef::new("movie", "", name)).tones()[0].hex()).collect::<HashSet<_>>().len(), names.len());
    // The same at every launch.
    assert_eq!(Drawing::new(&TitleRef::new("movie", "", "A")).hue(), ((2_166_136_261u32 ^ 97).wrapping_mul(16_777_619) % 360) as f64 / 360.0);
    // An episode's number takes the place of the name.
    assert!(!Drawing::new(&TitleRef::new("series", "tt1", "A")).with(true, Some("4".into())).writes_name);
}
