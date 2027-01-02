//! What the lists call a track.

use pplay_base::dates::locale_name;
use pplay_base::tr;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::player::tracks::Spoken;
use crate::player::{PlayerTrack, SubtitleKind};

pub struct TrackName;

impl TrackName {
    pub fn text(title: &str, language: &str, codec: &str, number: i64) -> String {
        // "en-GB" says more than the language.
        let region = if language.contains('-') { locale_name(language) } else { None };
        let code = Spoken::code(language);
        let plain = Spoken::name_of(&code, Spoken::variant(&code, language));
        let known = region.or_else(|| plain.clone()).or_else(|| if ["", "und"].contains(&language) { None } else { Some(language.to_owned()) });
        // "English (SDH)" doesn't need it twice.
        let small = title.to_lowercase();
        if [&known, &plain].into_iter().flatten().any(|name| small.starts_with(&name.to_lowercase())) { return title.to_owned() }
        match (known, title.is_empty()) {
            (Some(known), true) => known,
            (Some(known), false) => format!("{known}, {title}"),
            (None, false) => title.to_owned(),
            (None, true) if codec.is_empty() => tr!("Track %@", number),
            (None, true) => tr!("Track %@ (%@)", number, codec.to_uppercase()),
        }
    }

    /// Those with the same name get a number behind it.
    pub fn numbered(names: &[String]) -> Vec<String> { TrackName::numbered_by(names, names) }

    /// - `keys`: what else tells some of them apart, so that those stay as they are.
    pub fn numbered_by(names: &[String], keys: &[String]) -> Vec<String> {
        let mut counts: FxHashMap<&str, (usize, usize)> = FxHashMap::default();
        for key in keys { counts.entry(key).or_default().0 += 1 }
        names.iter().zip(keys).map(|(name, key)| {
            let Some((_, seen)) = counts.get_mut(key.as_str()).filter(|(count, _)| *count > 1) else { return name.clone() };
            *seen += 1;
            if name.contains(", ") { format!("{name} {seen}") } else { format!("{name}, {seen}") }
        }).collect()
    }
}

/// A track as its lists show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToldTrack {
    pub name: String,
    /// Below the name, and mostly empty.
    pub note: String,
}

impl ToldTrack {
    /// In one sentence, for someone who doesn't see the list.
    pub fn words(&self) -> String { if self.note.is_empty() { self.name.clone() } else { format!("{}, {}", self.name, self.note) } }

    /// Many files say nothing but the language, so that three of them have the same name. By their numbers.
    pub fn all(tracks: &[PlayerTrack]) -> FxHashMap<i64, ToldTrack> {
        let mut told: Vec<ToldTrack> = tracks.iter().map(|track| ToldTrack { name: track.name.clone(), note: track.label.note() }).collect();
        // What they are made of stands beside those of the sound.
        let sounds: Vec<String> = tracks.iter().map(|track| if track.sound.badge().is_none() { String::new() } else { track.sound.words() }).collect();
        let keys = |told: &[ToldTrack]| -> Vec<String> {
            told.iter().zip(&sounds).map(|(one, sound)| format!("{}\n{}\n{sound}", one.name, one.note)).collect()
        };
        let first = keys(&told);
        let of = |are_drawn: bool| -> FxHashSet<&String> {
            first.iter().zip(tracks).filter(|(_, track)| (track.kind == SubtitleKind::Pictures) == are_drawn).map(|(key, _)| key).collect()
        };
        let (drawn, written) = (of(true), of(false));
        for (place, track) in tracks.iter().enumerate() {
            if track.kind != SubtitleKind::Pictures || !drawn.contains(&first[place]) || !written.contains(&first[place]) { continue }
            let note = &mut told[place].note;
            *note = if note.is_empty() { tr!("As pictures") } else { format!("{note} · {}", tr!("As pictures")) };
        }
        let names: Vec<String> = told.iter().map(|one| one.name.clone()).collect();
        let names = TrackName::numbered_by(&names, &keys(&told));
        let mut all = FxHashMap::default();
        for ((track, mut one), name) in tracks.iter().zip(told).zip(names) {
            one.name = name;
            all.entry(track.id).or_insert(one);
        }
        all
    }
}
