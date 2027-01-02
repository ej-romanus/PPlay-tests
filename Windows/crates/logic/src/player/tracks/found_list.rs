//! What the internet and the add-ons have, to choose from.

use pplay_base::tr;
use rustc_hash::{FxHashMap, FxHashSet};

use super::subtitle_search::FoundSubtitle;
use super::{OnlineSubtitle, Spoken, SubtitleMatch, TrackName};
use crate::core::Url;
use crate::languages::standard_compare;
use crate::player::{LinkParser, PlayerTrack};

/// What the internet and the add-ons have, to choose from: by language, and below that by where it is from.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundList {
    lines: Vec<FoundLine>,
    /// The viewer's own first, then by name.
    pub languages: Vec<FoundLanguage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundLanguage {
    /// As in `Spoken`. Empty for those that nobody can place.
    pub id: String,
    pub name: String,
    pub count: usize,
}

/// The player has it already, or still has to get it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FoundID { Track(i64), Online(Url) }

#[derive(Clone, Debug, PartialEq)]
pub struct FoundLine {
    pub id: FoundID,
    pub language: String,
    /// What its file is called, or else only its language.
    pub name: String,
    pub has_file_name: bool,
    pub is_for_deaf: bool,
    pub fits: SubtitleMatch,
    pub is_on: bool,
    pub is_loading: bool,
    addon: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FoundGroup { pub addon: String, pub lines: Vec<FoundLine> }

impl FoundList {
    /// - `all`: the player's tracks. Of these only what add-ons found counts.
    /// - `online`: what OpenSubtitles has. An add-on often has the same files, but doesn't tell what they are called.
    /// - `place`: where a track is from.
    /// - `is_other`: `online` is of another title than what plays, so the player's tracks only count where they are from there.
    /// - `mine`: the language that subtitles are wanted in.
    pub fn new(all: &[PlayerTrack], online: &[FoundSubtitle], place: impl Fn(&PlayerTrack) -> Option<Url>, is_other: bool, mine: &str) -> FoundList {
        let wanted: FxHashSet<&Url> = online.iter().map(FoundSubtitle::id).collect();
        let (mut tracks, mut rest): (FxHashMap<Url, &PlayerTrack>, Vec<&PlayerTrack>) = Default::default();
        for track in all.iter().filter(|track| track.label.addon.is_some()) {
            match place(track).filter(|url| wanted.contains(url) && !tracks.contains_key(url)) {
                Some(url) => { tracks.insert(url, track); }
                None => if !is_other { rest.push(track) },
            }
        }
        let mut lines: Vec<FoundLine> = Vec::with_capacity(online.len() + rest.len());
        lines.extend(online.iter().map(|found| {
            let (track, one) = (tracks.get(found.id()), &found.subtitle);
            let language = track.map_or_else(|| Spoken::code(&one.language), |track| track.label.language.clone());
            let name = if one.name.is_empty() {
                track.map(|track| track.name.clone()).or_else(|| Spoken::name(&language)).unwrap_or_else(|| tr!("Other"))
            } else {
                LinkParser::tidy(&one.name)
            };
            FoundLine {
                id: track.map_or_else(|| FoundID::Online(one.url.clone()), |track| FoundID::Track(track.id)), language, name,
                has_file_name: !one.name.is_empty(), is_for_deaf: one.is_for_deaf(), fits: found.fits,
                is_on: track.is_some_and(|track| track.selected), is_loading: track.is_some_and(|track| track.is_loading),
                addon: track.and_then(|track| track.label.addon.clone()).unwrap_or_else(|| OnlineSubtitle::SITE.to_owned()),
            }
        }));
        lines.extend(rest.into_iter().map(|track| FoundLine {
            id: FoundID::Track(track.id), language: track.label.language.clone(), name: track.name.clone(), has_file_name: false, is_for_deaf: false,
            fits: SubtitleMatch::Unknown, is_on: track.selected, is_loading: track.is_loading, addon: track.label.addon.clone().unwrap_or_default(),
        }));
        let mut counts: FxHashMap<&str, usize> = FxHashMap::default();
        for line in &lines { *counts.entry(&line.language).or_default() += 1 }
        let mut languages: Vec<FoundLanguage> =
            counts.into_iter().map(|(id, count)| FoundLanguage { id: id.to_owned(), name: Spoken::name(id).unwrap_or_else(|| tr!("Other")), count }).collect();
        languages.sort_by(|one, other| {
            (other.id == mine).cmp(&(one.id == mine)).then(one.id.is_empty().cmp(&other.id.is_empty())).then_with(|| standard_compare(&one.name, &other.name))
        });
        FoundList { lines, languages }
    }

    pub fn count(&self) -> usize { self.lines.len() }

    /// - `language`: `None` for every language.
    pub fn groups(&self, language: Option<&str>) -> Vec<FoundGroup> {
        let mut groups: Vec<FoundGroup> = Vec::new();
        for line in self.lines.iter().filter(|line| language.is_none_or(|language| line.language == language)) {
            match groups.iter_mut().find(|group| group.addon == line.addon) {
                Some(group) => group.lines.push(line.clone()),
                None => groups.push(FoundGroup { addon: line.addon.clone(), lines: vec![line.clone()] }),
            }
        }
        // Those of most add-ons only have a language.
        for group in &mut groups {
            let names: Vec<String> = group.lines.iter().map(|line| line.name.clone()).collect();
            for (line, name) in group.lines.iter_mut().zip(TrackName::numbered(&names)) { line.name = name }
        }
        groups
    }
}
