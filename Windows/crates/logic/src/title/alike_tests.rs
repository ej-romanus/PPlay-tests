//! What is like a title.

use super::{AlikeLibrary, AlikeOrder, AlikeTitle, PopularLists};
use crate::anime::Fetch;
use crate::core::{Poster, Url};
use crate::taste::{TasteOrder, TasteTable};
use pplay_base::Date;
use pplay_base::exec::run_until;
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn film(id: &str, genres: &[&str]) -> AlikeTitle {
    AlikeTitle {
        id: id.into(), r#type: "movie".into(), name: id.into(), release: Some("2015".into()), genres: genres.iter().map(|one| (*one).into()).collect(),
        rating: Some(7.0),
        ..AlikeTitle::default()
    }
}

fn order<'a>(others: &'a [AlikeTitle], like: &AlikeTitle) -> Vec<&'a str> {
    AlikeOrder::sorted(others, like, "2026-12-26", TasteTable::shared()).into_iter().map(|title| title.id.as_str()).collect()
}

fn known(id: &str) -> &'static AlikeTitle { TasteTable::shared().titles.iter().find(|title| title.id == id).unwrap() }

fn like(id: &str, count: usize) -> Vec<&'static AlikeTitle> {
    let table = TasteTable::shared();
    AlikeOrder::sorted(&table.titles, known(id), "2026-12-26", table).into_iter().take(count).collect()
}

#[test]
fn a_new_film_is_placed_by_its_genres() {
    let others = [film("weepie", &["Drama", "Romance"]), film("space", &["Action", "Adventure", "Sci-Fi"]), film("mob", &["Crime", "Drama"]),
                  film("chase", &["Drama", "Crime", "Action"]), film("farce", &["Comedy", "Family"])];
    let found = order(&others, &film("heist", &["Action", "Crime", "Drama"]));
    assert!(found[..2] == ["chase", "mob"] && !found.contains(&"farce"), "{found:?}");
    assert_eq!(order(&[film("dance", &["Romance", "Drama"]), film("plain", &["Drama", "Western"])], &film("ranch", &["Western", "Drama"]))[0], "plain");
}

#[test]
fn drawn_films_stay_among_themselves() {
    let others = [film("jungle", &["Adventure", "Comedy"]), film("cars", &["Adventure", "Animation", "Family"])];
    assert_eq!(order(&others, &film("toys", &["Animation", "Adventure", "Comedy", "Family"]))[0], "cars");
}

#[test]
fn knows_what_the_same_people_love() {
    // Interstellar, among titles that share a genre or a year with it at most.
    let found: Vec<&str> = like("tt0816692", 12).into_iter().map(|title| title.name.as_str()).collect();
    assert!(["Arrival", "Inception", "The Martian", "Gravity", "Ex Machina"].iter().filter(|name| found.contains(name)).count() >= 3, "{found:?}");
    let mobsters = like("tt0141842", 15); // The Sopranos
    let names: Vec<&str> = mobsters.iter().map(|title| title.name.as_str()).collect();
    assert!(mobsters.iter().all(|title| title.r#type == "series") && ["The Wire", "Boardwalk Empire", "The Penguin", "Gomorrah"].iter()
        .any(|name| names.contains(name)), "{names:?}");
}

/// By its number at IMDb, what has to be among the first so many.
#[test]
fn likeness_counts_more_than_fame() {
    for (id, name, first) in [("tt8946378", "Glass Onion", 3), ("tt2911666", "John Wick: Chapter 4", 5), ("tt4468740", "Paddington", 3),
                              ("tt15239678", "Dune", 5),
                              ("tt0108778", "How I Met Your Mother", 8)] {
        let found: Vec<&str> = like(id, first).into_iter().map(|title| title.name.as_str()).collect();
        assert!(found.contains(&name), "{}: {found:?}", known(id).name);
    }
}

#[test]
fn parts_of_a_story_belong_together() {
    let saga = TasteOrder::saga;
    assert!(saga("John Wick: Chapter 4") == saga("John Wick") && saga("Paddington 2") == saga("Paddington"));
    assert!(saga("The Godfather Part II") == saga("The Godfather") && saga("Kill Bill: Vol. 2") == saga("Kill Bill: Vol. 1"));
    assert!(saga("Love Is Blind") != saga("Love Is in the Air") && saga("1917") == "1917");
    assert_ne!(saga("How to Train Your Dragon"), saga("How to Lose a Guy in 10 Days"));
}

#[test]
fn leaves_out_itself_other_types_and_what_isnt_out_yet() {
    let (title, of) = (film("a", &["Horror"]), |id: &str, year: &str, day: Option<&str>| AlikeTitle {
        release: Some(year.into()), day: day.map(str::to_owned), ..film(id, &["Horror"])
    });
    let others = [title.clone(), AlikeTitle { r#type: "series".into(), ..film("series", &["Horror"]) }, of("next year", "2027", None),
                  of("next week", "2026", Some("2027-01-02")),
                  of("today", "2026", Some("2026-12-26")), of("old", "2014", None)];
    let mut found = order(&others, &title);
    found.sort_unstable();
    assert_eq!(found, ["old", "today"]);
    assert!(order(&others, &film("b", &[])).is_empty());
}

#[test]
fn those_that_are_even_stay_in_their_order() {
    let others: Vec<AlikeTitle> = (0..30).map(|place| film(&place.to_string(), &["War"])).collect();
    assert_eq!(order(&others, &film("a", &["War"])), others.iter().map(|title| title.id.as_str()).collect::<Vec<_>>());
    assert!(order(&[AlikeTitle { rating: Some(4.0), ..film("bad", &["War"]) }], &film("a", &["War"])).is_empty());
}

/// Stands in for the add-on with the lists.
#[derive(Default)]
struct Site { addresses: RefCell<Vec<String>>, is_down: Cell<bool> }

fn item(id: &str, name: &str, genres: &[&str]) -> String {
    serde_json::json!({
        "id": id, "type": "movie", "name": name, "poster": format!("https://pictures.example/{id}.jpg"), "releaseInfo": "1995",
        "released": "1995-12-15T00:00:00.000Z",
        "genres": genres, "director": ["M. Mann"], "writer": ["M. Mann", "B. Lee"], "cast": ["A. P."], "country": "France, United States", "imdbRating": "8.3",
        "description": "A film.",
    }).to_string()
}

impl Site {
    fn answer(&self, address: &str) -> Option<(u16, Vec<u8>)> {
        let path = address.replace("https://v3-cinemeta.strem.io/", "");
        self.addresses.borrow_mut().push(path.clone());
        if self.is_down.get() { return None }
        let heat = item("tt1", "Heat", &["Crime"]);
        let text = match path.as_str() {
            "meta/movie/tt1.json" => format!(r#"{{"meta": {heat}}}"#),
            "catalog/movie/top/genre=Crime.json" => format!(r#"{{"metas": [{heat}, {}, {}, 7, {{"id": "x"}}]}}"#,
                item("tt2", "Mob", &["Crime"]), item("tt3", "Cop", &["Drama"])),
            "catalog/movie/top/genre=Crime&skip=50.json" => format!(r#"{{"metas": [{}, {}]}}"#, item("tt2", "Mob", &["Crime"]), item("tt4", "Law", &["Crime"])),
            "catalog/movie/top/genre=Drama.json" => format!(r#"{{"metas": [{heat}, {}]}}"#, item("tt5", "Tears", &["Drama", "Romance"])),
            _ => r#"{"metas": []}"#.into(),
        };
        Some((200, text.into_bytes()))
    }

    fn asked(&self) -> Vec<String> { self.addresses.borrow().clone() }
    /// A new one on the same folder, as after another launch.
    fn library(self: &Rc<Self>, folder: &Path) -> AlikeLibrary {
        let site = self.clone();
        let fetch: Fetch = Rc::new(move |address| { let answer = site.answer(address.as_str()); Box::pin(async { answer }) });
        AlikeLibrary::new(folder.into(), PopularLists::with(folder.into(), fetch.clone(), Rc::new(Date::now)), None, fetch, Rc::new(Date::now))
    }

    fn find(self: &Rc<Self>, folder: &Path, like: AlikeTitle, known: Vec<Poster>) -> Vec<Poster> {
        let library = self.library(folder);
        run_until(async move {
            let found = library.titles(&like, &known).await;
            // What it keeps is written in a moment.
            pplay_base::exec::millis(300).await;
            found
        })
    }
}

fn folder(name: &str) -> PathBuf { std::env::temp_dir().join(format!("pplay-alike-{name}-{}-{}", std::process::id(), Date::now().since_1970())) }
fn set(all: &[&str]) -> FxHashSet<String> { all.iter().map(|one| (*one).to_owned()).collect() }

#[test]
fn finds_titles_in_the_lists_of_its_genres() {
    let (site, folder) = (Rc::new(Site::default()), folder("lists"));
    // The add-on that described it writes genres in another language.
    let found = site.find(&folder, film("tt1", &["Krimi"]), Vec::new());
    assert_eq!(found.iter().map(|title| title.id.as_str()).collect::<Vec<_>>(), ["tt2", "tt4", "tt3"]);
    assert_eq!(found[0].poster, Url::parse("https://pictures.example/tt2.jpg").ok());
    assert_eq!(site.asked().into_iter().collect::<FxHashSet<_>>(), set(&[
        "meta/movie/tt1.json", "catalog/movie/top/genre=Crime.json", "catalog/movie/top/genre=Crime&skip=50.json",
        "catalog/movie/top/genre=Crime&skip=100.json",
    ]));
    // From the device.
    site.is_down.set(true);
    assert_eq!(site.find(&folder, film("tt1", &["Krimi"]), Vec::new()), found);
}

#[test]
fn series_have_lists_of_their_own() {
    let (site, folder) = (Rc::new(Site::default()), folder("series"));
    site.find(&folder, AlikeTitle { r#type: "series".into(), ..film("tt7", &["Reality-TV", "Comedy"]) }, Vec::new());
    assert_eq!(site.asked().into_iter().filter(|path| !path.contains("skip")).collect::<FxHashSet<_>>(),
               set(&["meta/series/tt7.json", "catalog/series/top/genre=Reality-TV.json", "catalog/series/top/genre=Comedy.json"]));
    site.find(&folder, film("home:quiz", &["Game-Show"]), Vec::new());
    assert!(!site.asked().iter().any(|path| path.starts_with("catalog/movie")));
}

#[test]
fn only_imdbs_numbers_are_sent() {
    let site = Rc::new(Site::default());
    site.find(&folder("numbers"), film("home:secret", &["Crime"]), Vec::new());
    assert!(site.asked().iter().all(|path| path.starts_with("catalog/movie/top/genre=Crime")));
}

#[test]
fn falls_back_to_what_home_has() {
    let site = Rc::new(Site::default());
    site.is_down.set(true);
    let known = [("a", &["Drama"][..]), ("b", &["Crime", "Drama"]), ("a", &["Drama"]), ("c", &["Crime"])].map(|(id, genres)| Poster {
        id: id.into(), r#type: "movie".into(), name: id.into(), genres: genres.iter().map(|one| (*one).into()).collect(), ..Poster::default()
    });
    assert_eq!(site.find(&folder("home"), film("tt9", &["Crime"]), known.into()).first().map(|title| title.id.as_str()), Some("c"));
}
