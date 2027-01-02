use super::*;
use crate::anime::Fetch;
use crate::core::Url;
use crate::home::{HomeIdea, Order};
use crate::letterboxd::SeenTitles;
use crate::taste::TasteTable;
use crate::title::{AlikeLibrary, PopularLists};
use pplay_base::exec::run_until;
use pplay_base::{AppLanguage, Date};
use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock};

fn wish(text: &str) -> Option<Wished> { Wished::read(text, 2026, &[]) }
fn idea(text: &str, id: &str) -> Option<HomeIdea> { wish(text)?.ideas.into_iter().find(|idea| idea.id == id) }
fn film(text: &str) -> Option<HomeIdea> { idea(text, "described/movie") }
fn series(text: &str) -> Option<HomeIdea> { idea(text, "described/series") }

#[test]
fn understands_what_people_write() {
    let korean = series("Funny Korean series from the 90's").unwrap();
    assert!(korean.genres == ["Comedy"] && korean.countries == ["South Korea"] && korean.years == Some(1990..=1999));
    assert!(film("Funny Korean series from the 90's").is_none());
    let short = film("sci-fi movies under 2 hours").unwrap();
    assert!(short.genres == ["Sci-Fi"] && short.longest == Some(120));
    let old = film("best westerns before 1970").unwrap();
    assert!(old.genres == ["Western"] && old.years == Some(1900..=1969) && old.rating == Some(7.5) && old.order == Order::Rating);
    assert_eq!(film("show me something scary").unwrap().genres, ["Horror"]);
    assert!(film("films about time travel").unwrap().words.contains(&"time loop"));
    assert_eq!(film("zombie movies with a heist").unwrap().also_words.len(), 1);
    assert_eq!(series("anime").unwrap().countries, ["Japan"]);
    assert!(film("hidden gems").unwrap().is_hidden);
    assert!(film("Oscar-winning dramas").unwrap().prize == Some("Oscar") && series("award winning series").unwrap().prize == Some("Emmy"));
    assert_eq!(film("new horror films").unwrap().years, Some(2025..=2026));
    assert!(film("reality tv").is_none() && series("reality tv").unwrap().genres == ["Reality-TV"]);
    assert!(film("films from new zealand").is_none());
}

/// What people write about more than genres, with a letter that is wrong, or with a word that says nothing here.
#[test]
fn understands_topics() {
    let topics = |text: &str| wish(text).map(|wish| wish.topics.iter().map(|topic| topic.id).collect::<Vec<_>>()).unwrap_or_default();
    for (text, topic) in [("christmas movies", "christmas"), ("xmas", "christmas"), ("True crime documentaries", "truecrime"), ("movies based on a true story", "truestory"),
                          ("world war 2 films", "ww2"), ("musicals", "musicals"), ("sad movies", "sad"), ("mini series", "miniseries")] { assert_eq!(topics(text), [topic], "{text}") }
    assert!(series("k-dramas").is_some() && film("k-dramas").is_none());
    assert_eq!(film("dark comedies").unwrap().genres, ["Comedy", "Crime"]);
    assert!(film("movies under 2h").unwrap().longest == Some(120) && film("best films of all time").unwrap().rating == Some(7.5));
    assert!(film("imdb top 250").unwrap().order == Order::Rating && film("top 10 movies").unwrap().order == Order::Rating);
    assert!(film("thriler movies").unwrap().genres == ["Thriller"] && film("horor films").unwrap().genres == ["Horror"]);
    assert_eq!(wish("zombie films").unwrap().only, Some("zombie"));
}

#[test]
fn leaves_one_word_out() {
    let netflix = wish("Netflix horror movies").unwrap();
    assert!(netflix.left_out.as_deref() == Some("netflix") && netflix.is_sure && netflix.ideas[0].genres == ["Horror"]);
    assert!(wish("Netflix movies").is_none() && wish("Netflix horror").is_none());
    assert!(wish("superhero movies not marvel").is_none());
    assert!(!wish("Ted: The Animated Series").is_some_and(|wish| wish.is_sure));
}

/// On a device with another calendar the year can be 8.
#[test]
fn any_year_is_safe() {
    let japanese = [WishWords::japanese()];
    assert!(Wished::read("2012", 8, &japanese).is_none());
    assert!(Wished::read("films since 2010", 8, &[]).is_none());
    assert!(Wished::read("2010年以降の映画", 8, &japanese).is_none());
}

#[test]
fn leaves_names_alone() {
    for text in ["Fargo", "Tom Hanks", "1917", "2012", "The Best", "Series", "movies", "Good Night", "The Lego Movie", "Under 90", "Before Sunrise", "Like", "", "Show"] {
        assert!(wish(text).is_none(), "{text}");
    }
}

#[test]
fn knows_what_could_be_a_name() {
    for (text, is_sure) in [("Scary Movie", false), ("The Good Doctor", false), ("scary movies", true), ("80s horror", true)] {
        assert_eq!(wish(text).unwrap().is_sure, is_sure, "{text}");
    }
}

#[test]
fn understands_likeness() {
    let (one, other) = (wish("films like The Long Tide").unwrap(), wish("something similar to Heat").unwrap());
    assert!(one.like.as_deref() == Some("the long tide") && one.like_type == Some("movie"));
    assert!(other.like.as_deref() == Some("heat") && other.like_type.is_none());
    assert!(wish("Some Like It Hot").is_none() && wish("Like Water for Chocolate").is_none());
}

// What fits

pub(super) fn folder(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!("pplay-search-{name}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
}

/// The lists say this, or nothing.
fn heard(answer: Option<&'static str>) -> Fetch { Rc::new(move |_: Url| Box::pin(std::future::ready(answer.map(|answer| (200, answer.as_bytes().to_vec()))))) }

/// Without anything that PPlay ships with.
pub(super) fn finder(answer: Option<&'static str>) -> DescribedFinder {
    let lists = PopularLists::with(folder("lists"), heard(answer), Rc::new(Date::now));
    DescribedFinder {
        alike: AlikeLibrary::new(folder("alike"), lists.clone(), None, heard(None), Rc::new(Date::now)),
        lists,
        table: TasteTable::none,
        shelf: || Arc::new(Shelf::new(TasteTable::none(), Cow::Owned(SearchNames::default()))),
    }
}

pub(super) const COMEDIES: &str = r#"{"metas":[
    {"id":"tt1","type":"movie","name":"One","poster":"https://p.example/1.jpg","releaseInfo":"1994","genres":["Comedy"],"popularities":{"trakt":9}},
    {"id":"tt2","type":"movie","name":"Two","poster":"https://p.example/2.jpg","releaseInfo":"1998","genres":["Comedy"],"popularities":{"trakt":5}},
    {"id":"tt3","type":"movie","name":"Three","poster":"https://p.example/3.jpg","releaseInfo":"2004","genres":["Comedy"]}]}"#;

fn seen(ids: &[&str]) -> SeenTitles { SeenTitles::new(ids.iter().map(|id| (*id).to_owned()), Default::default()) }

fn rows(finder: &DescribedFinder, text: &str, ids: &[&str]) -> Option<Vec<DescribedRow>> {
    let (finder, wish, seen) = (finder.clone(), wish(text).unwrap(), seen(ids));
    run_until(async move { finder.rows(&wish, seen, "2026-06-01").await })
}

#[test]
fn finds_collections_without_the_lists() {
    static TABLE: LazyLock<TasteTable> =
        LazyLock::new(|| TasteTable::new(Cow::default(), b"m\t1\tSnow\t1994\te\nm\t2\tSand\t1994\te\nm\t3\tIce\t2004\th\n", br#"{"christmas":[1,3]}"#, &[]));
    let finder = DescribedFinder { table: || &TABLE, ..finder(None) };
    let names = |text: &str| rows(&finder, text, &[]).unwrap()[0].items.iter().map(|poster| poster.name.clone()).collect::<Vec<_>>();
    assert_eq!(names("christmas movies"), ["Snow", "Ice"]);
    assert_eq!(names("christmas movies from the 90s"), ["Snow"]);
}

#[test]
fn finds_them_in_the_lists_with_what_was_seen_last() {
    AppLanguage::set("en");
    let heard = finder(Some(COMEDIES));
    let films = rows(&heard, "90s comedies", &["tt1"]).unwrap();
    assert_eq!(films[0].items.iter().map(|poster| poster.id.as_str()).collect::<Vec<_>>(), ["tt2", "tt1"]);
    assert_eq!(run_until(async move { heard.title("two").await }).unwrap().id, "tt2");
    assert!(rows(&finder(None), "90s comedies", &[]).is_none());
}

/// Films like one that nobody knows can't be found, and those that were seen stay away.
#[test]
fn finds_what_is_like_a_title() {
    AppLanguage::set("en");
    let finder = finder(Some(COMEDIES));
    let found = rows(&finder, "films like two", &["tt3"]).unwrap();
    assert!(found[0].id == "described/like/tt2" && found[0].name == "Like Two");
    assert_eq!(found[0].items.iter().map(|poster| poster.id.as_str()).collect::<Vec<_>>(), ["tt1"]);
    assert_eq!(rows(&finder, "films like two", &["tt1", "tt3"]), Some(Vec::new()));
    assert!(rows(&finder, "films like cold", &[]).is_none());
}
