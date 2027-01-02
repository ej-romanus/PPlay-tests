//! One source in the list: what it is, and where it comes from and plays.

use super::{Quality, SourceChoice};
use crate::core::{SourceKind, Words};
use pplay_base::tr;

/// The words of one source in the list.
pub struct SourceRow;

impl SourceRow {
    pub fn is_playable(choice: &SourceChoice) -> bool { choice.source.kind != SourceKind::Unsupported }

    /// "4K", and what the screen reader says instead where nobody knows.
    pub fn quality(choice: &SourceChoice) -> (String, Option<String>) {
        if choice.facts.quality != Quality::Unknown { (choice.facts.quality_name.to_owned(), None) }
            else { ("–".to_owned(), Some(tr!("Size of the picture not known"))) }
    }

    /// Why it isn't what one would take.
    /// - `did_not_open`: it was tried just now and never showed a picture.
    pub fn faults(choice: &SourceChoice, did_not_open: bool) -> Vec<String> {
        let (facts, mut faults) = (&choice.facts, vec![]);
        if did_not_open { faults.push(tr!("Didn’t open")) }
        if facts.is_not_ready { faults.push(tr!("Not ready to play yet")) }
        if choice.is_stray { faults.push(choice.stray_year.map_or_else(|| tr!("From another series"), |year| tr!("Another film, from %@", year))) }
        if facts.is_no_film && !facts.is_image { faults.push(tr!("Not a video")) }
        if facts.is_half { faults.push(tr!("Only a part of the film")) }
        faults
    }

    /// "14.2 GB from Home Cloud", or from "Home Cloud and 2 others" that have the same file.
    pub fn origin(choice: &SourceChoice) -> String {
        let names: Vec<&str> = choice.addons().into_iter().filter(|name| !name.is_empty()).collect();
        let from = match names.len() {
            0 => None,
            1 | 2 => Some(Words::list(&names)),
            many => Some(tr!("%@ and %lld others", names[0], count = many as i64 - 1)),
        };
        match (choice.size_name(), from) {
            (Some(size), Some(from)) => tr!("%@ from %@", size, from),
            (Some(size), None) => size,
            (None, Some(from)) => tr!("From %@", from),
            (None, None) => tr!("Size not known"),
        }
    }

    pub fn shared(choice: &SourceChoice) -> Option<String> {
        let people = choice.facts.seeders.filter(|_| choice.facts.is_torrent)?;
        Some(if people == 0 { tr!("Nobody shares it now") } else { tr!("%lld people share it", count = people) })
    }

    /// Only what is out of the ordinary. Nearly all of them play in Apple's player.
    pub fn place(choice: &SourceChoice) -> Vec<String> {
        match choice.source.kind {
            SourceKind::Page => vec![tr!("Opens in the browser")],
            SourceKind::Unsupported => vec![tr!("PPlay can’t play this kind")],
            SourceKind::Link | SourceKind::Torrent => [
                (!choice.facts.uses_apple_player).then(|| tr!("Plays in mpv")), choice.facts.is_heavy.then(|| tr!("uses more battery")),
            ].into_iter().flatten().collect(),
        }
    }

    pub fn sentence(words: &str) -> String {
        let mut letters = words.chars();
        letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
    }
}
