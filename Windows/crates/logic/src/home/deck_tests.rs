//! The stack of titles of "What shall I watch?".

use super::{Deck, DeckEnd, DeckGone, DeckPlace, DeckSide, DeckSwipe, Dice};
use crate::core::{Poster, PosterShape, Url};
use crate::look::Measures;
use pplay_draw::{Insets, Size, size};
use rustc_hash::FxHashSet;

fn poster(id: &str) -> Poster {
    Poster {
        id: id.into(), r#type: "movie".into(), name: format!("Film {id}"), poster: Url::parse(&format!("https://films.example/{id}.jpg")).ok(),
        ..Poster::default()
    }
}

fn list(name: &str, count: usize) -> Vec<Poster> { (0..count).map(|place| poster(&format!("{name}{place}"))).collect() }
fn ids<'a>(titles: impl IntoIterator<Item = &'a Poster>) -> Vec<&'a str> { titles.into_iter().map(|title| title.id.as_str()).collect() }

#[test]
fn the_last_one_comes_back() {
    let mut deck = Deck::new(list("a", 5));
    assert_eq!(ids(deck.table()), ["a0", "a1", "a2"]);
    deck.take(DeckSide::Left, false);
    deck.take(DeckSide::Right, true);
    assert_eq!(deck.front().unwrap().id, "a2");
    assert_eq!(deck.gone().iter().map(|gone| gone.side).collect::<Vec<_>>(), [DeckSide::Left, DeckSide::Right]);
    assert_eq!(deck.undo(), Some(DeckGone { title: poster("a1"), side: DeckSide::Right, is_new: true }));
    assert_eq!(deck.front().unwrap().id, "a1");
    assert_eq!(deck.undo().unwrap().title.id, "a0");
    assert_eq!(deck.undo(), None);
    assert_eq!(ids(deck.left()), ["a0", "a1", "a2", "a3", "a4"]);
}

#[test]
fn an_empty_one_gives_nothing() {
    let mut deck = Deck::default();
    assert!(deck.front().is_none() && deck.take(DeckSide::Left, false).is_none() && deck.gone().is_empty());
}

#[test]
fn mixes_one_of_each_list_in_turn() {
    let mut dice = Dice::new("a");
    let (a, b, c) = (list("a", 30), list("b", 30), list("c", 2));
    let mixed = Deck::mixed(&[&a, &b, &c], |_| false, &mut dice);
    assert!(mixed.len() == Deck::SIZE && ids(&mixed).into_iter().collect::<FxHashSet<_>>().len() == Deck::SIZE);
    assert_eq!(mixed.iter().take(6).map(|title| &title.id[..1]).collect::<Vec<_>>(), ["a", "b", "c", "a", "b", "c"]);
    assert_eq!(mixed.iter().filter(|title| title.id.starts_with('a')).count(), 9);
    assert_ne!(Deck::mixed(&[&a], |_| false, &mut Dice::new("b")), Deck::mixed(&[&a], |_| false, &mut dice));
}

#[test]
fn leaves_out_what_has_no_poster_or_was_seen() {
    let mut dice = Dice::new("a");
    let titles = [poster("1"), Poster { poster: None, ..poster("2") }, Poster { shape: PosterShape::Landscape, ..poster("3") }, poster("4"), poster("1")];
    let mixed = Deck::mixed(&[&titles, &[poster("1"), poster("5")]], |title| title.id == "4", &mut dice);
    let mut found = ids(&mixed);
    found.sort_unstable();
    assert_eq!(found, ["1", "5"]);
    assert!(Deck::mixed(&[], |_| false, &mut dice).is_empty());
}

// What a finger does to the card in front.

#[test]
fn turns_a_bit_and_no_further() {
    assert!(DeckSwipe::turn(100.0) == 5.0 && DeckSwipe::turn(-1000.0) == -10.0);
    assert!(DeckSwipe::word(30.0) == 0.0 && DeckSwipe::word(-70.0) == 0.5 && DeckSwipe::word(300.0) == 1.0);
}

#[test]
fn a_flick_counts_as_much_as_a_long_way() {
    let end = |x: f64, y: f64, speed: f64| DeckSwipe::end(size(x, y), size(speed, 0.0), 340.0);
    assert!(end(100.0, 0.0, 0.0) == DeckEnd::Back && end(150.0, 10.0, 0.0) == DeckEnd::Away(DeckSide::Right)
        && end(-150.0, 10.0, 0.0) == DeckEnd::Away(DeckSide::Left));
    assert_eq!(end(40.0, 0.0, 800.0), DeckEnd::Away(DeckSide::Right));
    // Thrown back at the last moment.
    assert_eq!(end(150.0, 0.0, -500.0), DeckEnd::Back);
    assert!(end(10.0, -140.0, 0.0) == DeckEnd::Open && end(10.0, 200.0, 0.0) == DeckEnd::Back);
}

#[test]
fn flies_out_of_any_window() {
    for (card, window) in [(342.0, 390.0), (420.0, 1376.0), (149.0, 844.0)] {
        let exit = |side| DeckSwipe::exit(side, card, window, Size::default(), Size::default()).w;
        assert!(exit(DeckSide::Right) - card / 2.0 >= window / 2.0);
        assert!(exit(DeckSide::Left) < 0.0);
    }
}

/// The card and its buttons have room in every window.
#[test]
fn fits() {
    for (width, height, top, bottom) in [
        (320.0, 568.0, 20.0, 0.0), (390.0, 844.0, 47.0, 34.0), (440.0, 956.0, 62.0, 34.0), (844.0, 390.0, 0.0, 21.0), (1210.0, 834.0, 24.0, 20.0),
        (834.0, 1210.0, 24.0, 20.0),
        (1376.0, 1032.0, 24.0, 20.0),
    ] {
        let mut measures = Measures::default();
        (measures.window, measures.safe) = (size(width, height), Insets { top, bottom, ..Insets::default() });
        let place = DeckPlace::new(&measures);
        let buttons = if place.is_low { 0.0 } else { DeckPlace::BUTTONS };
        assert!(place.card.w <= 420.0 && place.card.w <= width - 40.0 && place.card.h >= 200.0, "{width} {place:?}");
        let bar = if measures.has_top_bar() { 0.0 } else { Measures::BAR };
        assert!(measures.top() + DeckPlace::HEAD + place.card.h + DeckPlace::BEHIND + buttons <= measures.page_height() - bar, "{width} {place:?}");
        assert_eq!(place.is_low, width == 844.0);
    }
}
