use super::*;
use crate::core::address;
use crate::home::Dice;
use crate::letterboxd::{FilmName, SeenTitles};
use crate::taste::{TasteOrder, TasteTable};
use crate::title::AlikeTitle;
use rustc_hash::FxHashSet;

fn fit(name: &str, typed: &str) -> Option<NameFit> { SearchName::new(name).fit(&SearchName::new(typed)) }

#[test]
fn a_name_fits_however_it_is_typed() {
    use NameFit::*;
    for (name, typed, expected) in [
        ("The Office", "office", Some(Whole)),
        ("Office", "the office", Some(Whole)),
        ("WALL·E", "walle", Some(Whole)),
        ("Amélie", "amelie", Some(Whole)),
        ("The King’s Speech", "kings speech", Some(Whole)),
        ("Spider-Man: No Way Home", "spiderman", Some(Beginning)),
        ("Spider-Man: No Way Home", "no way home spiderman", Some(Words)),
        ("Mad Max: Fury Road", "fury", Some(Words)),
        ("Mad Max: Fury Road", "road max", Some(Words)),
        ("Mad Max: Fury Road", "axe", None),
        ("Mad Max", "", None),
        ("The", "the", Some(Whole)),
        ("千と千尋の神隠し", "千と", Some(Beginning)),
        ("千と千尋の神隠し", "神隠し", Some(Words)),
        ("The Lord of the Rings: The Two Towers", "lotr", Some(Words)),
        ("The Lord of the Rings", "lord rings", Some(Words)),
    ] {
        assert_eq!(fit(name, typed), expected, "{name}, {typed}");
    }
}

#[test]
fn and_and_numbers_are_the_same_in_any_way() {
    use NameFit::*;
    for (name, typed) in [
        ("Law & Order", "law and order"),
        ("Fast and Furious", "fast & furious"),
        ("Rick and Morty", "rick morty"),
        ("Rocky IV", "rocky 4"),
        ("Rocky IV", "rocky four"),
        ("Twelve Monkeys", "12 monkeys"),
        ("Wonder Woman 1984", "wonder woman 1984"),
    ] {
        assert_eq!(fit(name, typed), Some(Whole), "{name}, {typed}");
    }
    assert!(fit("Dune: Part Two", "dune 2") == Some(Words) && fit("Dune 2000", "dune 2") == Some(Words), "it may be on its way to that");
    let score = |name: &str| SearchName::new(name).matching(&SearchName::new("dune 2"), false).unwrap().score;
    assert!(score("Dune: Part Two") > score("Dune 2000"));
    assert!(fit("Rocky", "rocky 4").is_none() && fit("Rocky II", "rocky 4").is_none());
}

#[test]
fn finds_the_name_that_was_meant() {
    for (typed, name, meant) in [
        ("incepton", "Inception", "Inception"),
        ("Intersteler", "Interstellar", "Interstellar"),
        ("long low tdie", "The Long Low Tide", "Long Low Tide"),
        ("ameile", "Amélie", "Amélie"),
        ("собачье сирдце", "Собачье сердце", "Собачье сердце"),
    ] {
        let found = SearchName::new(name).matching(&SearchName::new(typed), true);
        assert!(found.is_some_and(|found| found.fit.is_none()), "{typed}");
        assert_eq!(SearchName::corrected_by(typed, name), meant);
    }
    for name in ["Inception", "The Long Low Tide", "Interstellar", "Heat", "Amélie"] {
        assert!(SearchName::new(name).matching(&SearchName::new("Tom Hanks"), true).is_none(), "{name}");
    }
}

#[test]
fn a_slip_is_one_step() {
    let steps = |one: &str, other: &str| Spelling::distance(&one.chars().collect::<Vec<_>>(), &other.chars().collect::<Vec<_>>(), 2);
    assert_eq!(steps("heat", "heat"), Some(0));
    assert_eq!(steps("incepton", "inception"), Some(1));
    assert_eq!(steps("tdie", "tide"), Some(1), "two that changed places");
    assert_eq!(steps("heat", "tide"), None);
}

#[test]
fn names_are_compared_loosely() {
    assert_eq!(FilmName::plain("WALL·E"), FilmName::plain("Wall-E"));
    assert_eq!(FilmName::plain("Amélie"), "amelie");
    assert_eq!(FilmName::plain("Fire & Ice"), FilmName::plain("Fire and Ice"));
    assert_ne!(FilmName::plain("千と千尋の神隠し"), FilmName::plain("もののけ姫"));
    assert_eq!(FilmName::plain("…"), "…");
}

#[test]
fn picks_good_ones_that_werent_seen() {
    let (day, mut dice) = ("2026-06-01", Dice::new("a"));
    let titles: Vec<AlikeTitle> = (0..20).map(|number| AlikeTitle {
        id: number.to_string(), r#type: "movie".into(), name: number.to_string(), poster: address("https://p.example/1.jpg"), release: Some("2010".into()),
        rating: Some(if number < 10 { 6.0 } else { 8.0 }), ..AlikeTitle::default()
    }).collect();
    let (taste, seen) = (TasteOrder::of_nobody(TasteTable::none()), SeenTitles::new(["10".to_owned()], Default::default()));
    let picked: Vec<i64> = (0..40).filter_map(|_| Surprise::pick(&titles, &taste, &seen, day, &mut dice)?.id.parse().ok()).collect();
    assert!(picked.len() == 40 && picked.iter().all(|number| *number > 10) && picked.iter().collect::<FxHashSet<_>>().len() > 4);
    assert!(Surprise::pick(&titles[..0], &taste, &seen, day, &mut dice).is_none());
}
