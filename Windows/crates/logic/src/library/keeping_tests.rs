//! The note about what was just done with a title.

use super::{KeptNote, What};
use crate::core::{CoreCommand, Listed, PosterShape, listed};
use crate::shell::TitleRef;
use pplay_base::AppLanguage;
use rustc_hash::FxHashSet;

fn film() -> Listed { listed(&TitleRef::new("movie", "tt1", "One"), PosterShape::default()) }
fn other() -> Listed { listed(&TitleRef::new("series", "tt2", "Two"), PosterShape::default()) }

#[test]
fn undo_does_the_opposite_once() {
    let mut note = KeptNote::default();
    note.say(vec![film()], What::Kept, true);
    assert!(matches!(note.undo(), Some(CoreCommand::RemoveManyFromLibrary { ids }) if ids == ["tt1"]));
    assert!(note.now().is_none() && note.undo().is_none());
    note.say(vec![film(), other()], What::Removed, true);
    assert!(matches!(note.undo(), Some(CoreCommand::KeepTitles { titles }) if titles == [film(), other()]));
    // Nothing was forgotten yet, so there is nothing to send.
    for what in [What::Forgotten, What::Unlisted] {
        note.say(vec![film()], what, true);
        assert!(note.now().unwrap().can_undo);
        assert!(note.undo().is_none() && note.now().is_none());
    }
}

/// What isn't about the library is taken back by whoever did it.
#[test]
fn only_the_library_is_the_cores() {
    for what in What::ALL.into_iter().filter(|what| ![What::Kept, What::Removed].contains(what)) {
        let mut note = KeptNote::default();
        note.say(vec![film()], what, what != What::Watched);
        assert_eq!(note.now().unwrap().can_undo, what != What::Watched);
        assert!(note.undo().is_none() && note.now().is_none());
    }
}

#[test]
fn each_says_something_of_its_own() {
    AppLanguage::set("en");
    let words: FxHashSet<String> = What::ALL.into_iter().map(|what| what.words(1)).collect();
    assert!(words.len() == What::ALL.len() && !words.contains(""));
    assert_eq!(What::Removed.words(12), "Removed 12 titles");
    assert_eq!(What::Watched.words(3), "Marked 3 films as watched");
}

#[test]
fn only_the_last_one_counts() {
    let mut note = KeptNote::default();
    let (first, second) = (note.say(vec![film()], What::Kept, true), note.say(vec![other()], What::Removed, true));
    // The time of the first one is over while the second is there.
    note.end(first);
    assert!(note.now().is_some_and(|now| *now.titles == [other()] && now.what == What::Removed));
    note.end(second);
    assert!(note.now().is_none());
}
