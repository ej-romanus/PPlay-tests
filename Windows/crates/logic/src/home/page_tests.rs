//! What Home's page decides.

use super::*;
use crate::core::Poster;
use crate::look::Measures;
use pplay_base::Settings;
use pplay_draw::{Insets, rect, size};
use std::sync::Arc;
use std::time::Duration;

// The large cards on Home that a finger turns to.

#[test]
fn stays_at_the_ends() {
    let mut turn = HomeTurn::new(["1", "2"], None);
    assert!(turn.place() == 0 && turn.next(1) == "1" && turn.next(-1) == HomeTurn::FIRST);
    turn.current = Some("2".into());
    assert!(turn.place() == 2 && turn.next(1) == "2" && turn.next(-1) == "1");
    // One that went.
    turn.names.pop();
    assert_eq!(turn.place(), 0);
    assert_eq!(HomeTurn::default().next(1), HomeTurn::FIRST);
    assert!(HomeTurn::goes_ahead(500.0, 1000.0) == 12.0 && HomeTurn::goes_ahead(-5000.0, 1000.0) == -24.0);
}

// The rows

#[test]
fn made_rows_come_between_the_add_ons() {
    let rows: Vec<Row> = ["a", "b", "c", "d"].map(|id| Row { id: id.into(), items: Arc::new(vec![Poster::default()]), ..Row::default() }).into();
    let made: Vec<MadeRow> = ["picks", "x", "y"]
        .map(|id| MadeRow { id: id.into(), items: Arc::new(vec![Poster::default(); 2]), is_wide: id == "x", ..MadeRow::default() }).into();
    let slots = Slot::all(&rows, &made, true, true);
    let ids: Vec<String> = slots.iter().map(Slot::id).collect();
    assert_eq!(ids, ["a", "b", "coming", "library", "made/picks", "c", "made/x", "d", "made/y"]);
    assert_eq!(slots.iter().map(|slot| slot.posters(&["a"], &[]).len()).collect::<Vec<_>>(), [0, 1, 0, 0, 2, 1, 0, 1, 2]);
    assert_eq!(Slot::in_order(&slots, &["made/x".into(), "gone".into(), "a".into()]), [Slot::Made(&made[1]), Slot::Addon(&rows[0])]);
    assert_eq!(Slot::all(&rows[..1], &[], false, false).len(), 1);
}

#[test]
fn large_words_and_the_first_day_change_the_picture() {
    let measures = Measures::new(size(1210.0, 834.0), Insets::default());
    let usual = measures.home_hero();
    assert_eq!(HomePage::hero(&measures, false, 100.0, None), usual);
    assert_eq!(HomePage::hero(&measures, false, usual + 50.0, None), usual + 50.0);
    assert_eq!(HomePage::hero(&measures, false, 100.0, Some(300.0)), 300.0);
    // The card stands above the picture then.
    assert_eq!(HomePage::hero(&measures, false, 350.0, Some(300.0)), usual);
    assert_eq!(HomePage::start_room(0.0, 0.0, &measures), f64::INFINITY);
}

#[test]
fn nobody_sees_two_reasons_for_an_empty_home() {
    let empty = |can_play| HomeLack::of(ShelfState::Empty, can_play, None, None);
    assert!(empty(true) == Some(HomeLack::Empty) && empty(false).is_none());
    assert_eq!(HomeLack::of(ShelfState::Showing, true, Some(HomeKind::Films), None), Some(HomeLack::Missing(HomeKind::Films)));
    // It will have rows of its own in a moment.
    let endless = EndlessRows::new(None, |_, _| unreachable!());
    assert!(HomeLack::of(ShelfState::Empty, true, None, Some(&endless)).is_none());
}

#[test]
fn the_tips_are_due_once_after_the_first_film() {
    Settings::alone();
    GesturesCard::watched(Duration::from_secs(500));
    assert_eq!(GesturesCard::turn(), GesturesTurn::Done);
    GesturesCard::begin(false);
    GesturesCard::watched(Duration::from_secs(119));
    assert_eq!(GesturesCard::turn(), GesturesTurn::Waiting);
    GesturesCard::watched(Duration::from_secs(120));
    assert_eq!(GesturesCard::turn(), GesturesTurn::Due);
    GesturesCard::end();
    GesturesCard::begin(false);
    GesturesCard::watched(Duration::from_secs(500));
    assert_eq!(GesturesCard::turn(), GesturesTurn::Done);
}

#[test]
fn keeps_the_last_forty_scores() {
    let mut scores = HeroScores::default();
    for id in 0..41 { assert!(scores.keep("80", &id.to_string())) }
    assert!(scores.of("0").is_none() && scores.of("40") == Some("80"));
    assert!(!scores.keep("80", "40") && scores.keep("81", "40") && scores.of("40") == Some("81"));
}

#[test]
fn two_buttons_share_the_width() {
    assert_eq!(HomeHero::main_first(308.0, 100.0, 100.0), Some(150.0));
    assert_eq!(HomeHero::main_first(308.0, 180.0, 100.0), Some(180.0));
    assert_eq!(HomeHero::main_first(308.0, 100.0, 180.0), Some(120.0));
    assert_eq!(HomeHero::main_first(308.0, 200.0, 180.0), None);
}

#[test]
fn both_digits_of_ten_fit() {
    assert!(RankedPoster::width(3, size(100.0, 150.0)) == 164.0 && RankedPoster::width(10, size(100.0, 150.0)) == 195.0);
    assert_eq!(Numeral::scale(rect(0.0, 0.0, 100.0, 100.0), size(200.0, 100.0)), Some((0.84, 1.0)));
    assert_eq!(Numeral::scale(rect(0.0, 0.0, 400.0, 100.0), size(202.0, 100.0)), Some((0.5, 1.0)));
    assert_eq!(Numeral::scale(rect(0.0, 0.0, 0.0, 100.0), size(200.0, 100.0)), None);
}
