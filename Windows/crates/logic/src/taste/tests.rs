use super::*;
use crate::title::AlikeTitle;
use pplay_base::Date;
use rustc_hash::FxHashSet;
use std::borrow::Cow;

fn table() -> &'static TasteTable { TasteTable::shared() }

// The table

#[test]
fn has_all_that_it_was_made_with() {
    let table = table();
    let ids: FxHashSet<&str> = table.titles.iter().map(|title| title.id.as_str()).collect();
    assert!(table.titles.len() > 5000 && ids.len() == table.titles.len());
    assert!(table.titles.iter().all(|title| !title.name.is_empty() && title.poster.is_some() && table.known(&title.id).is_some()));
    let film = table.titles.iter().find(|title| title.id == "tt0117951").unwrap();
    assert!(film.name == "Trainspotting" && film.r#type == "movie" && film.release.as_deref() == Some("1996") && film.genres.iter()
        .any(|genre| genre == "Drama"));
    let entry = table.known("tt0117951").unwrap();
    assert!(entry.quality > 75.0 && (entry.place.likeness(&entry.place) - 1.0).abs() < 0.05);
    for odd in ["", "tt", "tt1", "tt99999999999999", "kitsu:12", "tt00x"] { assert!(table.known(odd).is_none(), "{odd}") }
}

#[test]
fn every_mood_has_titles_and_a_name_of_its_own() {
    let moods = Mood::all();
    assert_eq!(moods.iter().map(|mood| mood.key).collect::<FxHashSet<_>>().len(), moods.len());
    assert_eq!(moods.iter().map(|mood| mood.name).collect::<FxHashSet<_>>().len(), moods.len());
    for mood in moods.into_iter().chain([Mood::christmas()]) {
        let ids = &table().collections[mood.key];
        assert!(table().titles.iter().filter(|title| ids.contains(&title.id)).count() >= 12, "{}", mood.key);
    }
}

#[test]
fn a_title_that_is_newer_than_the_table_is_worth_what_its_rating_says() {
    let film = |rating: Option<f64>, genre: &str, r#type: &str| {
        table().entry(&AlikeTitle {
            id: "tt99999999".into(), r#type: r#type.into(), name: "New".into(), release: Some("2027".into()), genres: vec![genre.into()], rating,
            ..AlikeTitle::default()
        }).quality
    };
    let drama = |rating| film(Some(rating), "Drama", "movie");
    assert!(drama(8.0) > drama(7.0) && drama(7.0) > TasteTable::WORTH_IT && drama(6.0) < TasteTable::WORTH_IT);
    assert!(film(Some(7.0), "Drama", "series") < drama(7.0) && film(Some(6.4), "Horror", "movie") > drama(6.4));
    // A few fans can give anything a 10.
    assert_eq!(drama(10.0), 70.0);
    assert!((TasteTable::WORTH_IT..60.0).contains(&film(None, "Drama", "movie")));
}

#[test]
fn broken_files_know_nothing() {
    let odd = [&b"TST1"[..], &[53, 0, 0, 0, 0, 0, 0x80, 0x3f, 0xff, 0xff, 0xff, 0x7f]].concat();
    for data in [Vec::new(), b"TST1".to_vec(), vec![0xff; 400], odd] {
        let table = TasteTable::new(Cow::Owned(data.clone()), &data, &data, &data);
        assert!(table.known("tt0117951").is_none() && table.titles.is_empty());
        assert!(table.entry(&AlikeTitle { id: "tt0117951".into(), r#type: "movie".into(), ..AlikeTitle::default() }).place == TastePlace::default());
    }
}

// The taste

fn title(id: &str) -> AlikeTitle {
    table().titles.iter().find(|title| title.id == id).cloned().unwrap_or_else(|| AlikeTitle {
        id: id.into(), r#type: "movie".into(), name: id.into(), ..AlikeTitle::default()
    })
}

fn sign(id: &str, weight: f64) -> Sign { Sign { title: title(id), weight } }
fn signs(ids: &[&str]) -> Vec<Sign> { ids.iter().map(|id| sign(id, 1.0)).collect() }
fn taste(ids: &[&str], not: &[&str]) -> TasteOrder { TasteOrder::new(&Taste::new(signs(ids), signs(not)), table()) }

const SCARES: [&str; 5] = ["tt7784604", "tt1457767", "tt0081505", "tt0070047", "tt5052448"]; // Hereditary, The Conjuring, The Shining, The Exorcist, Get Out
const LAUGHS: [&str; 5] = ["tt0829482", "tt1119646", "tt0357413", "tt0838283", "tt1478338"]; // Superbad, The Hangover, Anchorman, Step Brothers, Bridesmaids

fn first(order: &TasteOrder, count: usize) -> Vec<&'static AlikeTitle> {
    TasteOrder::varied(&order.sorted(&table().titles), count, true).into_iter().map(|one| one.title).collect()
}

fn count(titles: &[&AlikeTitle], genre: &str) -> usize { titles.iter().filter(|title| title.genres.iter().any(|one| one == genre)).count() }

#[test]
fn brings_what_goes_with_what_they_like() {
    let share = |order: &TasteOrder, genre: &str| count(&first(order, 30), genre) as f64 / 30.0;
    let (scared, amused) = (taste(&SCARES, &[]), taste(&LAUGHS, &[]));
    assert!(share(&scared, "Horror") >= 0.35 && share(&amused, "Horror") < 0.1);
    assert!(share(&amused, "Comedy") > 0.7 && share(&scared, "Comedy") < 0.3);
}

#[test]
fn whoever_likes_two_things_gets_both() {
    let first = first(&taste(&[SCARES, LAUGHS].concat(), &[]), 40);
    assert!(count(&first, "Horror") >= 5 && count(&first, "Comedy") >= 5);
}

#[test]
fn not_for_me_keeps_similar_ones_away() {
    let both = [LAUGHS, SCARES].concat();
    let (with, without) = (taste(&both, &[]), taste(&both, &["tt0387564", "tt0432348", "tt1591095"])); // Saw, Saw II, Insidious
    let ghosts = table().known("tt1179904").or(table().known("tt5052448")).unwrap().place; // Paranormal Activity
    assert!(without.fit(&ghosts) < with.fit(&ghosts));
}

#[test]
fn a_few_signs_are_no_taste() {
    // A film that they watched to its end, and one that they love.
    assert!(!Taste::new(vec![sign("a", 0.6)], Vec::new()).is_known());
    assert!(Taste::new(vec![sign("a", 1.0)], Vec::new()).is_known());
    // The strongest sign counts once, and nothing that they don't want counts.
    let taste = Taste::new([("a", 0.3), ("a", 1.0), ("b", 1.0), ("c", 0.0)].map(|(id, weight)| sign(id, weight)).into(), signs(&["b"]));
    assert!(taste.liked.len() == 1 && taste.liked[0].title.id == "a" && taste.liked[0].weight == 1.0);
    assert_eq!(TasteOrder::of_nobody(table()).fit(&table().known("tt5052448").unwrap().place), 0.0);
}

#[test]
fn watching_says_less_than_loving_and_less_after_years() {
    const YEAR: f64 = 365.0 * 24.0 * 3600.0;
    let now = Date::from_1970(1_800_000_000.0);
    let weight = |hours: f64, r#type: &str, is_done: bool, ago: f64| Taste::weight(hours * 3600.0, 0, r#type, is_done, Some(now - ago), now);
    assert!(weight(0.3, "movie", false, 0.0).is_none() && weight(0.5, "series", false, 0.0).is_none());
    let (film, old) = (weight(2.0, "movie", true, 0.0).unwrap(), weight(2.0, "movie", true, 5.0 * YEAR).unwrap());
    assert!(film < 1.0 && old < film && old > film * 0.55);
    assert!(weight(40.0, "series", false, 0.0).unwrap() > weight(2.0, "series", false, 0.0).unwrap());
    // Left in the middle, lately and long ago.
    assert!(weight(0.4, "movie", false, 0.0) == Some(0.2) && weight(1.0, "movie", false, 90.0 * 24.0 * 3600.0).is_none());
}

#[test]
fn what_is_only_marked_says_something_too() {
    let (now, old) = (Date::from_1970(1_800_000_000.0), Date::from_1970(1_000_000_000.0));
    let weight = |episodes: i64, seconds: f64, is_whole: bool| Taste::weight(seconds, episodes, "series", is_whole, Some(old), now);
    let marked = |episodes: i64| weight(episodes, 0.0, false);
    assert_eq!([marked(0), marked(1), marked(10), marked(80), weight(0, 0.0, true)], [None, Some(0.32), Some(0.5), Some(0.6), Some(0.5)]);
    // The first episode, and then never again.
    assert!(weight(1, 1800.0, false).is_none());
}

#[test]
fn a_row_is_not_five_times_the_same() {
    let film = |id: String, name: String, genre: &str, rating: f64| AlikeTitle {
        id, r#type: "movie".into(), name, genres: vec![genre.into()], rating: Some(rating), ..AlikeTitle::default()
    };
    let parts = (0..6).map(|place| film(place.to_string(), format!("Fast Cars: Part {place}"), "Action", 8.0));
    let others = (0..6).map(|place| film(format!("o{place}"), format!("Film number{place}"), "Drama", 7.6));
    let all: Vec<AlikeTitle> = parts.chain(others).collect();
    let first = TasteOrder::varied(&TasteOrder::of_nobody(TasteTable::none()).sorted(&all), 6, true);
    assert!(first.iter().filter(|one| !one.title.id.starts_with('o')).count() <= 3);
    assert!(TasteOrder::story("The Dark Knight Rises") == TasteOrder::story("The Dark Knight") && TasteOrder::story("Dune: Part Two") == "Dune");
    assert_ne!(TasteOrder::story("The Lord of the Rings: The Two Towers"), TasteOrder::story("The Matrix"));
}

#[test]
fn picks_that_nobody_opens_rest() {
    let mut rest = PicksRest::default();
    for day in ["2026-06-01", "2026-06-02", "2026-06-02", "2026-06-03"] { rest.note(&["a"], day) }
    assert!(!rest.is_resting("a", "2026-06-04"));
    rest.note(&["a", "b"], "2026-06-04");
    // Not in the middle of the day.
    assert!(!rest.is_resting("a", "2026-06-04") && rest.is_resting("a", "2026-06-05") && !rest.is_resting("b", "2026-06-05"));
    assert!(rest.is_resting("a", "2026-06-25") && !rest.is_resting("a", "2026-06-27"));
    rest.note(&["a"], "2026-06-27");
    assert!(!rest.is_resting("a", "2026-06-28"));
}

