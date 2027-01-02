//! Copies of anime that SeaDex lists, and how the sources stand there.

use crate::core::Source;
use crate::title::first_letters;
use pplay_base::tr;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ReleaseFile {
    pub name: String,
    pub size: i64,
}

/// A copy of an anime that SeaDex lists. People there compare every copy there is, and name the best.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimeRelease {
    /// The season or film on AniList.
    pub entry: i64,
    /// Who made it.
    pub group: String,
    /// The others are good too, and mostly smaller.
    pub is_best: bool,
    /// `None` for one that isn't shared in public.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    pub files: Vec<ReleaseFile>,
}

const FILMS: [&str; 6] = ["mkv", "mp4", "m4v", "avi", "ts", "m2ts"];

impl AnimeRelease {
    /// `None` when it isn't an answer from SeaDex.
    pub fn read(answer: &[u8]) -> Option<Vec<AnimeRelease>> {
        let json: Value = serde_json::from_slice(answer).ok()?;
        let items = json.as_object()?.get("items")?.as_array()?;
        let mut all = vec![];
        for item in items {
            let (Some(entry), Some(found)) = (item["alID"].as_i64(), item["expand"]["trs"].as_array()) else { continue };
            all.extend(found.iter().filter(|one| one.is_object()).filter_map(|one| AnimeRelease::of(one, entry)));
        }
        Some(all)
    }

    fn of(one: &Value, entry: i64) -> Option<AnimeRelease> {
        let list = |key: &str| one[key].as_array().map_or(&[][..], Vec::as_slice);
        // Something is wrong with it, as they found out later.
        if list("tags").iter().any(|tag| tag.as_str().is_some_and(|tag| tag.to_lowercase() == "broken")) { return None }
        let files = list("files").iter().filter_map(|file| {
            let path = file["name"].as_str()?;
            let name = path.rsplit('/').next().unwrap_or(path);
            FILMS.contains(&ending_of(name).to_lowercase().as_str()).then(|| ReleaseFile { name: name.to_owned(), size: file["length"].as_i64().unwrap_or(0) })
        }).collect();
        let hash = one["infoHash"].as_str().map(str::to_lowercase).filter(|hash| hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
        Some(AnimeRelease { entry, group: one["releaseGroup"].as_str().unwrap_or("").to_owned(), is_best: one["isBest"].as_bool().unwrap_or(false), hash,
            files })
    }
}

/// What stands behind the last point of a file's name. Empty where there is none, or nothing before it.
pub(crate) fn ending_of(name: &str) -> &str {
    let name = name.trim_end_matches('/');
    let name = name.rsplit_once('/').map_or(name, |(_, name)| name);
    name.rsplit_once('.').filter(|(start, _)| !start.is_empty()).map_or("", |(_, ending)| ending)
}

/// How a source stands there. Less is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank { Best, Good }

impl Rank {
    /// For the list of sources.
    pub fn name(self) -> String { if self == Rank::Best { tr!("Best on SeaDex") } else { tr!("Listed on SeaDex") } }
}

/// Copies by one group that look the same from the outside.
struct Make { group: String, lines: Option<i64>, origin: Option<MadeFrom>, rank: Rank }

#[derive(Clone, Copy, PartialEq, Eq)]
enum MadeFrom { Disc, Web }

struct Advice {
    hashes: FxHashMap<String, Rank>,
    names: FxHashMap<String, Rank>,
    sizes: FxHashMap<i64, Rank>,
    makes: Vec<Make>,
    /// What the files are called, for add-ons that shorten their names.
    calls_by_hash: FxHashMap<String, String>,
    calls_by_size: FxHashMap<i64, String>,
}

/// What SeaDex says about one film or episode, ready to compare many sources with. Any thread can have it.
#[derive(Clone)]
pub struct ReleaseAdvice(Arc<Advice>);

impl PartialEq for ReleaseAdvice { fn eq(&self, other: &ReleaseAdvice) -> bool { Arc::ptr_eq(&self.0, &other.0) } }

impl std::fmt::Debug for ReleaseAdvice {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result { write!(to, "ReleaseAdvice({})", self.0.names.len()) } }

fn keep<Key: std::hash::Hash + Eq>(all: &mut FxHashMap<Key, Rank>, key: Key, rank: Rank) { all.entry(key).and_modify(|old| *old = rank.min(*old))
    .or_insert(rank); }

impl ReleaseAdvice {
    /// - `near`: the seasons or films that the video can be from. A group that made the best copy of one season needn't
    ///   have made the best of the next, so only these count when there is no more to go on than the group's name.
    pub fn new(releases: &[AnimeRelease], near: &FxHashSet<i64>) -> Option<ReleaseAdvice> {
        if releases.is_empty() { return None }
        let (mut hashes, mut names, mut sizes, mut makes) = (FxHashMap::default(), FxHashMap::default(), FxHashMap::default(), vec![]);
        let (mut calls_by_hash, mut calls_by_size) = (FxHashMap::default(), FxHashMap::default());
        for release in releases {
            let rank = if release.is_best { Rank::Best } else { Rank::Good };
            if let Some(hash) = &release.hash {
                if let Some(first) = release.files.first() { calls_by_hash.insert(hash.clone(), first.name.clone()); }
                keep(&mut hashes, hash.clone(), rank);
            }
            for file in &release.files {
                let name = plain(&file.name);
                if name.chars().count() >= 12 { keep(&mut names, name, rank) }
                if file.size > 50 << 20 {
                    calls_by_size.insert(file.size, file.name.clone());
                    keep(&mut sizes, file.size, rank);
                }
            }
            if near.contains(&release.entry) && release.group.chars().count() > 1 {
                let name = release.files.first().map_or(String::new(), |first| first.name.to_lowercase());
                makes.push(Make { group: release.group.to_lowercase(), lines: lines(&name), origin: made_from(&name), rank });
            }
        }
        makes.sort_by_key(|make| make.rank);
        Some(ReleaseAdvice(Arc::new(Advice { hashes, names, sizes, makes, calls_by_hash, calls_by_size })))
    }

    /// The name of the same file on SeaDex, or of another one of its release. `None` unless its hash or its size is there.
    pub fn name_of(&self, source: &Source) -> Option<&str> {
        source.size.and_then(|size| self.0.calls_by_size.get(&size)).or_else(|| source.hashes.iter().find_map(|hash| self.0.calls_by_hash.get(hash)))
            .map(String::as_str)
    }

    /// `None` for a source that SeaDex doesn't list.
    pub fn rank_of(&self, source: &Source) -> Option<Rank> {
        let advice = &*self.0;
        if let Some(known) = source.hashes.iter().filter_map(|hash| advice.hashes.get(hash)).min() { return Some(*known) }
        if let Some(known) = source.size.and_then(|size| advice.sizes.get(&size)) { return Some(*known) }
        let texts: Vec<&str> = [&source.file, &source.description, &source.name].into_iter().flatten()
            .flat_map(|text| lines_of(first_letters(text, 2000))).collect();
        if let Some(known) = texts.iter().find_map(|text| advice.names.get(&plain(text))) { return Some(*known) }
        if advice.makes.is_empty() { return None }
        texts.iter().find_map(|text| {
            let text = text.to_lowercase();
            let (lines, origin) = (lines(&text), made_from(&text));
            advice.makes.iter().find(|make| ReleaseAdvice::is_by(&make.group, &text) && agree(make.lines, lines) && agree(make.origin, origin))
                .map(|make| make.rank)
        })
    }

    /// Groups sign as "[Group] Title - 01" or as "Title.S01E01-Group". Both in small letters.
    pub fn is_by(group: &str, text: &str) -> bool {
        let mut sign = None;
        for (at, _) in text.match_indices(group) {
            let (before, after) = (text[..at].chars().next_back(), text[at + group.len()..].chars().next());
            if matches!((before, after), (Some('['), Some(']')) | (Some('('), Some(')'))) { return true }
            if before == Some('-') { sign = Some(after) }
        }
        sign.is_some_and(|after| after.is_none_or(|after| !after.is_alphanumeric()))
    }
}

/// The lines of a text that hold something.
pub(crate) fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|letter: char| matches!(letter, '\n' | '\r' | '\u{B}' | '\u{C}' | '\u{85}' | '\u{2028}' | '\u{2029}')).filter(|line| !line.is_empty())
}

// Reading names

/// The words and numbers of a file's name, without its ending. Add-ons put icons before it, and dots for spaces.
fn plain(name: &str) -> String {
    let name = name.to_lowercase();
    let ending = ending_of(&name);
    let name = if FILMS.contains(&ending) { &name[..name.len() - ending.len() - 1] } else { &name };
    let mut words = String::with_capacity(name.len());
    for word in name.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty()) {
        if !words.is_empty() { words.push(' ') }
        words.push_str(word);
    }
    words
}

/// Nothing speaks against it.
fn agree<One: PartialEq>(a: Option<One>, b: Option<One>) -> bool { a.is_none() || b.is_none() || a == b }

/// Of a name in small letters.
fn lines(name: &str) -> Option<i64> {
    [("2160", 2160), ("1080", 1080), ("720", 720), ("576", 576), ("480", 480)].into_iter()
        .find(|(digits, _)| name.match_indices(digits).any(|(at, _)| name[..at].ends_with('x') || name[at + digits.len()..].starts_with(['p', 'i'])))
        .map(|(_, lines)| lines)
}

/// Of a name in small letters.
fn made_from(name: &str) -> Option<MadeFrom> {
    let mut is_web = false;
    for word in name.split(|letter: char| !letter.is_alphanumeric()) {
        if ["bd", "bluray", "blu", "bdrip", "bdremux", "remux", "dvd", "dvdrip"].contains(&word) { return Some(MadeFrom::Disc) }
        is_web |= ["web", "webrip", "webdl", "cr", "amzn", "nf", "dsnp"].contains(&word);
    }
    is_web.then_some(MadeFrom::Web)
}
