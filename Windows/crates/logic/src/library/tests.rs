use super::*;
use crate::core::KeptTitle;
use crate::look::{Measures, PosterSize};
use pplay_base::AppLanguage;
use pplay_base::exec::run_until;
use pplay_draw::size;
use std::sync::Arc;

fn title(name: &str) -> KeptTitle { KeptTitle { id: name.into(), r#type: "movie".into(), name: name.into(), ..KeptTitle::default() } }
fn watched(name: &str) -> KeptTitle { KeptTitle { watched: true, ..title(name) } }
fn names(titles: &[KeptTitle]) -> Vec<&str> { titles.iter().map(|title| title.name.as_str()).collect() }

#[test]
fn finds_names_by_their_words() {
    let all = [title("Amélie"), watched("The Lord of the Rings: The Two Towers"), title("Lords of Dogtown")];
    let found = |text: &str, seen: Option<Seen>| -> Vec<String> {
        LibraryFilter { text: text.into(), seen }.of(&all, &SearchNames::default()).into_iter().map(|title| title.name).collect()
    };
    assert_eq!(found("", None), names(&all));
    assert_eq!(found("  ", None), names(&all));
    assert_eq!(found("amelie", None), ["Amélie"]);
    assert_eq!(found("towers lord ", None), [all[1].name.as_str()]);
    assert_eq!(found("lord", None), [all[1].name.as_str(), &all[2].name]);
    assert_eq!(found("lord", Some(Seen::NotStarted)), [all[2].name.as_str()]);
    assert_eq!(found("", Some(Seen::Watched)), [all[1].name.as_str()]);
    assert!(found("matrix", None).is_empty());
    assert!(!LibraryFilter { text: " ".into(), seen: None }.is_on() && LibraryFilter { text: String::new(), seen: Some(Seen::Watched) }.is_on());
}

#[test]
fn finds_them_like_the_search_page() {
    let all = ["Titanic", "Spider-Man", "WALL·E", "Fast & Furious", "Ocean’s Eleven", "Amélie", "The Regent Glass", "It", "Mad Max", "It Follows"].map(title);
    let known = run_until(LibraryFilter::names(all.iter().map(|title| title.name.clone()).collect(), Arc::default()));
    let found = |text: &str| -> Vec<String> { LibraryFilter { text: text.into(), seen: None }.of(&all, &known).into_iter().map(|title| title.name).collect() };
    assert_eq!(found("spiderman"), ["Spider-Man"]);
    assert_eq!(found("walle"), ["WALL·E"]);
    assert_eq!(found("fast and furious"), ["Fast & Furious"]);
    assert_eq!(found("oceans"), ["Ocean’s Eleven"]);
    assert_eq!(found("amelie"), ["Amélie"]);
    assert_eq!(found("regent glass"), ["The Regent Glass"]);
    assert_eq!(found("it"), ["It", "It Follows"], "and not Titanic");
    assert_eq!(found("tanic"), ["Titanic"]);
    assert!(found("axe").is_empty());
    assert_eq!(found(""), names(&all));
}

#[test]
fn every_title_is_in_one_group() {
    let film = |progress: f64, watched: bool, begun: bool| KeptTitle { progress, watched, begun: Some(begun), ..title("Heat") };
    assert_eq!(film(0.0, false, false).seen(), Seen::NotStarted);
    assert_eq!(film(0.4, false, true).seen(), Seen::Started);
    assert_eq!(film(0.4, true, true).seen(), Seen::Started, "for the second time");
    assert_eq!(film(0.95, true, true).seen(), Seen::Watched, "only the credits are left");
    assert_eq!(film(0.0, true, false).seen(), Seen::Watched);
    // The core doesn't know the length of the next episode yet, or only that some were marked.
    let mut series = KeptTitle { r#type: "series".into(), ..film(0.0, true, true) };
    assert_eq!(series.seen(), Seen::Started);
    series.watched = false;
    assert_eq!(series.seen(), Seen::Started);
    (series.watched, series.begun) = (true, Some(false));
    assert_eq!(series.seen(), Seen::Watched, "nothing is left");
    series.new_episodes = 1;
    assert_eq!(series.seen(), Seen::Started);
    // What was saved before the core said it.
    assert_eq!(title("Heat").seen(), Seen::NotStarted);
    assert_eq!(watched("Heat").seen(), Seen::Watched);
}

#[test]
fn an_order_is_always_the_same() {
    let kept = |name: &str, added: Option<f64>, times: i64| KeptTitle { watched: times > 0, times: Some(times), added, ..title(name) };
    let all = vec![
        kept("Dark", Some(30.0), 0),
        kept("The Glass Regent", Some(10.0), 2),
        kept("Amélie", None, 0),
        kept("Heat", Some(30.0), 5),
        kept("a hard day", Some(20.0), 0),
    ];
    let ordered = |order: LibraryOrder, titles: &[KeptTitle]| -> Vec<String> { order.sorted(titles).into_iter().map(|title| title.name).collect() };
    for titles in [all.clone(), all.iter().rev().cloned().collect(), [2, 4, 0, 3, 1].map(|at: usize| all[at].clone()).to_vec()] {
        assert_eq!(ordered(LibraryOrder::Added, &titles), ["Dark", "Heat", "a hard day", "The Glass Regent", "Amélie"]);
        let by_name = ordered(LibraryOrder::Name, &titles);
        assert_eq!(by_name, ["Amélie", "Dark", "The Glass Regent", "a hard day", "Heat"]);
        assert_eq!(ordered(LibraryOrder::NameReversed, &titles), by_name.into_iter().rev().collect::<Vec<_>>());
        assert_eq!(ordered(LibraryOrder::TimesWatched, &titles)[..2], ["Heat", "The Glass Regent"]);
        assert_eq!(ordered(LibraryOrder::LastWatched, &titles), names(&titles));
    }
    // Those that were watched as often stay as the core has them, the last watched first.
    assert_eq!(ordered(LibraryOrder::TimesWatched, &all)[2..], ["Dark", "Amélie", "a hard day"]);
}

#[test]
fn only_a_few_titles_move() {
    let all: Vec<String> = (0..40).map(|number| number.to_string()).collect();
    let other: Vec<String> = all.iter().map(|id| format!("{id}x")).collect();
    let (ids, other): (Vec<&str>, Vec<&str>) = (all.iter().map(String::as_str).collect(), other.iter().map(String::as_str).collect());
    assert!(LibraryPicking::is_small(&ids, &ids[1..]) && LibraryPicking::is_small(&ids[..28], &ids));
    assert!(!LibraryPicking::is_small(&ids, &ids) && !LibraryPicking::is_small(&ids[..27], &ids));
    assert!(!LibraryPicking::is_small(&ids, &other));
}

#[test]
fn a_poster_says_how_far_the_viewer_is() {
    AppLanguage::set("en");
    let mut film = watched("Heat");
    assert!(film.is_seen() && !film.is_begun() && film.news().is_none());
    film.progress = 0.4; // for the second time
    assert!(!film.is_seen() && film.is_begun());
    film.progress = 0.95; // the credits
    assert!(film.is_seen() && !film.is_begun());
    let mut series = KeptTitle { r#type: "series".into(), ..watched("Dark") };
    assert!(!series.is_seen(), "it counts as watched from its first episode on");
    series.new_episodes = 1;
    assert_eq!(series.news().as_deref(), Some("New episode"));
    series.new_episodes = 3;
    assert_eq!(series.news().as_deref(), Some("3 new"));
}

#[test]
fn several_are_picked_at_once() {
    let mut picking = LibraryPicking::default();
    let all = [title("Heat"), watched("Amélie"), KeptTitle { r#type: "series".into(), ..title("Dark") }];
    assert!(!picking.has_all(&all) && !picking.has_all(&[]));
    picking.tap(&all[0].id);
    picking.tap(&all[2].id);
    assert_eq!(names(&picking.picked(&all)), ["Heat", "Dark"]);
    assert_eq!(names(&LibraryPicking::films(&picking.picked(&all))), ["Heat"], "a series is marked on its page");
    picking.tap(&all[0].id);
    assert_eq!(names(&picking.picked(&all)), ["Dark"]);
    picking.tap_all(&all);
    assert!(picking.has_all(&all));
    // Another list, or one that was removed on another device.
    picking.keep_only(&all[..2]);
    assert!(picking.ids().len() == 2 && picking.has_all(&all[..2]));
    picking.tap_all(&all[..2]);
    assert!(picking.ids().is_empty());
}

/// The design's own two, and the narrowest phone.
#[test]
fn a_grid_fits() {
    for (width, gap, is_phone, columns, side) in [(350.0, 10.0, true, 3, 110.0), (892.0, 10.0, false, 5, 170.0), (280.0, 12.0, true, 3, 85.0)] {
        let grid = PosterGrid::new(width, gap, is_phone, 1.0);
        assert_eq!((grid.columns, grid.poster.w), (columns, side));
        assert!(grid.gap >= gap && (side * columns as f64 + grid.gap * (columns - 1) as f64 - width).abs() < 0.001);
    }
}

#[test]
fn larger_posters_are_fewer() {
    let counts: Vec<usize> = PosterSize::ALL.iter().map(|size| PosterGrid::new(1126.0, 8.0, false, size.scale()).columns).collect();
    assert!(counts.len() == 3 && counts.is_sorted_by(|one, next| one > next), "{counts:?}");
    assert_eq!(PosterGrid::new(350.0, 8.0, true, PosterSize::Larger.scale()).columns, 2);
    let measures = Measures::default();
    assert_eq!(measures.with(PosterSize::Usual), measures);
    assert_eq!(measures.poster(), size(116.0, 174.0));
    assert!(measures.with(PosterSize::Larger).poster().w > 116.0 && measures.with(PosterSize::Smaller).poster().w < 116.0);
}

#[test]
fn never_is_nothing() { assert_eq!(PosterGrid::new(-20.0, 10.0, true, 1.0).poster.w, 1.0) }
