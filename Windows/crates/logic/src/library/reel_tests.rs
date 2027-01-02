//! What "Pick for me" picks, and what runs past.

use super::Reel;
use crate::core::KeptTitle;
use crate::home::Dice;
use crate::look::Measures;
use pplay_draw::{Insets, size};
use rustc_hash::FxHashSet;

fn title(id: usize) -> KeptTitle {
    KeptTitle { id: id.to_string(), r#type: "movie".into(), name: format!("Film {id}"), begun: Some(false), ..KeptTitle::default() }
}
fn set<'a>(ids: &[&'a str]) -> FxHashSet<&'a str> { ids.iter().copied().collect() }
fn ids<'a>(titles: &[&'a KeptTitle]) -> Vec<&'a str> { titles.iter().map(|title| title.id.as_str()).collect() }

#[test]
fn picks_only_what_is_not_begun_and_never_the_same_twice() {
    let mut dice = Dice::new("a");
    let reel = Reel::new(&[title(1), KeptTitle { watched: true, ..title(2) }, title(3), KeptTitle { begun: Some(true), ..title(4) }]);
    assert_eq!(ids(&reel.titles.iter().collect::<Vec<_>>()), ["1", "3"]);
    let mut last: Option<String> = None;
    for _ in 0..30 {
        let next = reel.winner(last.as_deref(), &mut dice).unwrap().id.clone();
        assert!(next != "2" && Some(&next) != last.as_ref());
        last = Some(next);
    }
    // The only one there is comes again.
    assert_eq!(Reel::new(&[title(1)]).winner(Some("1"), &mut dice).unwrap().id, "1");
    assert!(Reel::new(&[]).winner(None, &mut dice).is_none());
}

#[test]
fn stops_on_the_winner() {
    let mut dice = Dice::new("b");
    let titles: Vec<KeptTitle> = (1..=20).map(title).collect();
    let column = Reel::column(&titles[4], &titles.iter().collect::<Vec<_>>(), &set(&["1", "2", "3"]), None, &mut dice);
    let ids = ids(&column);
    assert!(ids.len() == Reel::LENGTH && ids[Reel::place(ids.len())] == "5");
    assert_eq!(ids.iter().filter(|id| **id == "5").count(), 1);
    // What has no picture never goes past.
    assert_eq!(set(&ids), set(&["1", "2", "3", "5"]));
    // Those whose pictures are there stand where it is slow.
    assert_eq!(set(&[ids[0], ids[2], ids[3]]), set(&["1", "2", "3"]));
}

#[test]
fn a_small_library_comes_round_again() {
    let mut dice = Dice::new("c");
    let titles = [title(1), title(2), title(3)];
    let titles: Vec<&KeptTitle> = titles.iter().collect();
    let column = ids(&Reel::column(titles[0], &titles, &set(&["2", "3"]), None, &mut dice));
    assert!(column.len() == Reel::LENGTH && column.windows(2).all(|two| two[0] != two[1]));
    // Hardly any pictures, no run.
    for ready in [&[][..], &["2"]] {
        let alone = ids(&Reel::column(titles[0], &titles, &set(ready), None, &mut dice));
        assert!(alone == ["1"] && Reel::place(alone.len()) == 0);
    }
}

#[test]
fn the_next_run_begins_with_the_one_in_the_window() {
    let mut dice = Dice::new("d");
    let titles = [title(1), title(2), title(3)];
    let titles: Vec<&KeptTitle> = titles.iter().collect();
    for _ in 0..10 {
        let column = ids(&Reel::column(titles[0], &titles, &set(&["1", "2", "3"]), Some(titles[2]), &mut dice));
        assert!(column.last() == Some(&"3") && column[Reel::place(column.len())] == "1");
        assert!(column.windows(2).all(|two| two[0] != two[1]));
    }
}

#[test]
fn asks_for_those_first_that_are_there() {
    let reel = Reel::new(&(1..=30).map(title).collect::<Vec<_>>());
    let few = ids(&reel.candidates(&reel.titles[4], |title| ["7", "9"].contains(&title.id.as_str()), &mut Dice::new("e")));
    assert!(few.len() == Reel::LENGTH && few[0] == "5" && set(&few[1..3]) == set(&["7", "9"]));
    assert!((Reel::end(14, 390.0), Reel::start(14, 390.0), Reel::end(1, 390.0)) == (-400.0, -5200.0, 0.0));
    assert_eq!(Reel::poster(&Measures::new(size(1210.0, 834.0), Insets::default())), size(260.0, 390.0));
}
