//! Finds the sources that are an episode of another series, or another film with the same name.

use super::SourceText;
use crate::anime::{ending_of, lines_of};
use crate::core::{Source, SourceKind, Sources};
use crate::languages::folded;
use crate::player::skips::VideoNumber;
use crate::shell::TitleRef;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeSet;

/// What a source should be: which film, or which episode of which series.
#[derive(Clone, Debug, PartialEq)]
pub struct WantedFile {
    pub name: String,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    /// When the film came out. Another film can have the same name.
    pub year: Option<i64>,
    pub is_film: bool,
}

impl WantedFile {
    pub fn new(name: &str, season: Option<i64>, episode: Option<i64>, year: Option<i64>) -> WantedFile {
        WantedFile { name: name.to_owned(), season, episode, year, is_film: episode.is_none() }
    }

    /// - `release`: as its catalogue says it, "2021" or "2019-2023".
    pub fn of(title: &TitleRef, video: Option<&str>, release: Option<&str>) -> WantedFile {
        if let Some(VideoNumber { season, episode: Some(episode), .. }) =
            VideoNumber::of(title, video) { return WantedFile::new(&title.name, season, Some(episode), None) }
        // Other catalogs mostly write them alike: "tvdb:264450:2:1", and "kitsu:7442:5" without a season.
        let parts: Vec<&str> = video.filter(|_| title.is_series()).map(|video| video.split(':').filter(|part| !part.is_empty()).collect()).unwrap_or_default();
        let from_end = |place: usize, least: usize| if parts.len() > least { parts[parts.len() - place].parse().ok() } else { None };
        let mut file = WantedFile::new(&title.name, from_end(2, 3), from_end(1, 2), None);
        file.is_film = file.is_film && title.r#type == "movie";
        if file.is_film { file.year = release.and_then(|release| release.get(..4).unwrap_or(release).parse().ok()) }
        file
    }
}

type Ids = FxHashSet<String>;
type Words = BTreeSet<String>;

/// Finds the sources that are an episode of another series, or another film with the same name.
///
/// One torrent can hold every series with a similar name, such as all five of Terrace House. Add-ons go by the number of the
/// episode, so for each episode they send a file from every one of those. Only the names of the files tell them apart.
/// Series have many names, in other languages too, so a name alone proves nothing: a file is only a stray beside another one that fits better.
pub struct StrayFiles;

impl StrayFiles {
    /// The ids of the strays. What fits best is never one of them.
    pub fn ids(sources: &Sources, film: &WantedFile) -> Ids {
        let wanted: Words = words(&film.name).into_iter().collect();
        if wanted.is_empty() { return Ids::default() }
        if film.episode.is_none() { return other_films(sources, &wanted, film) }
        let files: Vec<File> = sources.groups.iter()
            .flat_map(|group| group.items.iter().filter(|source| plays(source)).filter_map(|source| File::new(source, &group.id, &wanted, film))).collect();
        let mut beside: FxHashMap<&str, Vec<&File>> = FxHashMap::default();
        for file in &files { beside.entry(&file.origin).or_default().push(file) }
        let (mut strays, mut others) = (FxHashSet::<&str>::default(), FxHashSet::<&Words>::default());
        for beside in beside.values().filter(|beside| beside.len() > 1) {
            let Some(best) = beside.iter().map(|file| file.distance).min() else { continue };
            for file in beside.iter().filter(|file| best < file.distance) {
                strays.insert(file.id);
                if best.0 == 0 && file.missing > 0 { others.insert(&file.words); }
            }
        }
        // The same series can be there from elsewhere too.
        let is_there = files.iter().any(|file| file.missing == 0 && !file.has_other_number && !strays.contains(file.id));
        for file in &files {
            if file.missing > 0 && (others.contains(&file.words) || is_there && file.has_other_episode) || is_there
                && file.is_earlier { strays.insert(file.id); }
        }
        strays.into_iter().map(str::to_owned).collect()
    }

    /// When the film came out that this is a copy of, as far as its name says.
    pub fn year(source: &Source, film: &WantedFile) -> Option<i64> {
        if film.is_film { FilmFile::new(source, &words(&film.name).into_iter().collect()).map(|file| file.year) } else { None }
    }

    /// The source to stay with. The core goes by the torrent alone, so for the next episode it can come up with a stray.
    pub fn kept<'a>(last: Option<&'a str>, sources: &'a Sources, strays: &Ids, film: Option<&WantedFile>) -> Option<&'a str> {
        let last = last?;
        let Some(film) = film.filter(|_| strays.contains(last)) else { return Some(last) };
        let wanted: Words = words(&film.name).into_iter().collect();
        for group in &sources.groups {
            let origin = |source| File::new(source, &group.id, &wanted, film).map(|file| file.origin);
            let Some(stray) = group.items.iter().find(|source| source.id == last).and_then(origin) else { continue };
            return group.items.iter().find(|source| !strays.contains(&source.id) && origin(source).as_ref() == Some(&stray)).map(|source| source.id.as_str());
        }
        None
    }
}

fn plays(source: &Source) -> bool { source.kind == SourceKind::Link || source.kind == SourceKind::Torrent }

/// Add-ons that search by name send every "Dune" there is. A file is only taken for another film beside one that fits.
fn other_films(sources: &Sources, wanted: &Words, film: &WantedFile) -> Ids {
    let Some(year) = film.year.filter(|_| film.is_film) else { return Ids::default() };
    let part = part(&words(&film.name)).unwrap_or(1);
    let (mut strays, mut has_right) = (Ids::default(), false);
    for source in sources.groups.iter().flat_map(|group| &group.items).filter(|source| plays(source)) {
        let Some(file) = FilmFile::new(source, wanted) else { continue };
        // Festivals show a film a year before others do. What is called "Part One" by some is only "Dune" to others.
        if (file.year - year).abs() <= 1 && file.part.is_none_or(|found| found == part) { has_right = true } else { strays.insert(source.id.clone()); }
    }
    if has_right { strays } else { Ids::default() }
}

/// 2 for "Part Two", "Vol. 2" and "Chapter II".
fn part(words: &[String]) -> Option<i64> {
    words.windows(2).filter(|pair| ["part", "vol", "volume", "chapter"].contains(&pair[0].as_str()))
        .find_map(|pair| pair[1].parse().ok().or(match pair[1].as_str() {
        "one" | "i" => Some(1),
        "two" | "ii" => Some(2),
        "three" | "iii" => Some(3),
        "four" | "iv" => Some(4),
        "five" | "v" => Some(5),
        "six" | "vi" => Some(6),
        _ => None,
    }))
}

const HEIGHTS: [&str; 8] = ["480p", "576p", "720p", "1080p", "1080i", "1440p", "2160p", "4320p"];

/// A file that says which film it is.
struct FilmFile { year: i64, part: Option<i64> }

impl FilmFile {
    /// `None` where it isn't certain: without a year, with those of a whole collection, and for a name in another language.
    fn new(source: &Source, wanted: &Words) -> Option<FilmFile> {
        let name = source.file.as_deref().or_else(|| source.description.as_deref().and_then(FilmFile::file_name))?;
        let mut title = words(super::first_letters(name, 300));
        if let Some(end) = title.iter().position(|word| HEIGHTS.contains(&word.as_str())) { title.truncate(end) }
        let mut years = title.iter().filter(|word| is_year(word) && !wanted.contains(*word));
        let found = years.next()?;
        if years.any(|other| other != found) { return None }
        let before = &title[..title.iter().rposition(|word| word == found)?];
        if !before.iter().any(|word| wanted.contains(word)) { return None }
        Some(FilmFile { year: found.parse().ok()?, part: part(before) })
    }

    /// The first line, if that is a file's name and not a sentence.
    fn file_name(description: &str) -> Option<&str> {
        let line = lines_of(description).next()?;
        let is_name = !line.contains(' ') && line.bytes().filter(|byte| *byte == b'.').count() > 2;
        (is_name || SourceText::ENDINGS.contains(&ending_of(line).to_lowercase().as_str())).then_some(line)
    }
}

/// A source whose file says which episode of what it is.
struct File<'a> {
    id: &'a str,
    /// Files of one origin were named by the same people.
    origin: String,
    /// Of the series' name.
    words: Words,
    /// So many words of the name that is wanted aren't in it.
    missing: usize,
    has_other_number: bool,
    /// In the season that is wanted.
    has_other_episode: bool,
    /// From the first season, and too low a number to be counted from the first episode on.
    is_earlier: bool,
    /// How far it is from what is wanted, compared from left to right.
    distance: (usize, bool, usize),
}

impl<'a> File<'a> {
    /// `None` for a file that doesn't say it, and for a name that has nothing of the one that is wanted: it can be the same in another language.
    fn new(source: &'a Source, addon: &str, wanted: &Words, film: &WantedFile) -> Option<File<'a>> {
        let read = [&source.file, &source.description, &source.name].into_iter().flatten()
            .flat_map(|text| lines_of(super::first_letters(text, 1000)).take(3)).find_map(NumberedName::new)?;
        let first = read.series.first()?;
        let missing = wanted.iter().filter(|word| !read.series.contains(word)).count();
        if missing >= wanted.len() { return None }
        // Links don't always say which torrent they are from. Names made alike tell it too.
        let origin = if source.hashes.is_empty() { format!("{addon}\n{first}\n{}", read.rest) } else { source.hashes.join(" ") };
        let words: Words = read.series.into_iter().filter(|word| !is_year(word)).collect();
        let (is_season, is_episode) = (film.season.is_none_or(|season| read.season == season),
                                       film.episode.is_none_or(|episode| (read.episodes.0..=read.episodes.1).contains(&episode)));
        // Without a season, episodes are often counted from the first one on.
        let has_other_number = film.season.is_some() && !(is_season && is_episode);
        let more = words.iter().filter(|word| !wanted.contains(*word)).count();
        Some(File {
            id: &source.id, origin, words, missing, has_other_number, has_other_episode: film.season.is_some() && is_season && !is_episode,
            is_earlier: film.season.unwrap_or(0) > 1 && read.season == 1 && read.episodes.1 <= film.episode.unwrap_or(0),
                distance: (missing, has_other_number, more),
        })
    }
}

/// Without what is written in one name and left out in the next.
fn words(text: &str) -> Vec<String> {
    let text = folded(text);
    // Marks that make another letter of a Japanese one belong to it.
    let belongs = |letter: char| letter.is_alphanumeric() || matches!(letter, '\u{3099}' | '\u{309A}');
    let is_left_out = |letter: char| matches!(letter, '\'' | '’' | '`');
    text.split(|letter: char| !belongs(letter) && !is_left_out(letter))
        .map(|word| if word.contains(is_left_out) { word.replace(is_left_out, "") } else { word.to_owned() })
        .filter(|word| !word.is_empty() && !["x", "and", "the"].contains(&word.as_str())).collect()
}

fn is_year(word: &str) -> bool { word.len() == 4 && word.parse().is_ok_and(|year: i64| (1900..=2099).contains(&year)) }

/// "Terrace House - Aloha State - S01E02.mkv", read as a series, a season and its episodes.
struct NumberedName {
    series: Vec<String>,
    season: i64,
    /// The first and the last one.
    episodes: (i64, i64),
    /// What comes after the number.
    rest: String,
}

impl NumberedName {
    fn new(line: &str) -> Option<NumberedName> {
        // Folders come before it.
        let name = line.rsplit('/').find(|part| !part.is_empty()).unwrap_or(line);
        let bytes = name.as_bytes();
        let (start, end, season, episode, last) = (0..bytes.len()).find_map(|at| {
            if at > 0 && bytes[at - 1].is_ascii_alphanumeric() { return None }
            let (end, season, episode, last) = number_at(bytes, at)?;
            Some((at, end, season, episode, last))
        })?;
        // "[Group] Name (Dual Audio)"
        let series = words(&without_asides(&name[..start]));
        Some(NumberedName { series, season, episodes: (episode, episode.max(last.unwrap_or(episode))), rest: name[end..].to_lowercase() })
    }
}

/// "S01E02", "S01E02-E03", "s01 e02" and "1x02", with a whole word's end behind them. Where it ends, the season, the episode, and the last one.
fn number_at(text: &[u8], start: usize) -> Option<(usize, i64, i64, Option<i64>)> {
    let digits = |from: usize, most: usize| {
        let count = text[from.min(text.len())..].iter().take(most).take_while(|byte| byte.is_ascii_digit()).count();
        (count, text[from.min(text.len())..][..count].iter().fold(0_i64, |number, digit| number * 10 + i64::from(digit - b'0')))
    };
    let is = |at: usize, letter: u8| text.get(at).is_some_and(|byte| byte.to_ascii_lowercase() == letter);
    // "v2" can follow, and nothing else that belongs to a word.
    let is_end = |at: usize| !text.get(at).is_some_and(u8::is_ascii_alphanumeric);
    let end = |at: usize| if is(at, b'v') && text.get(at + 1).is_some_and(u8::is_ascii_digit) && is_end(at + 2) { Some(at + 2) }
        else { is_end(at).then_some(at) };
    let after_e = |at: usize| {
        let at = at + usize::from(text.get(at).is_some_and(|byte| b" ._-".contains(byte)));
        if !is(at, b'e') { return None }
        let (count, number) = digits(at + 1, 4);
        (count > 0).then_some((at + 1 + count, number))
    };
    if is(start, b's') {
        let (count, season) = digits(start + 1, 4);
        if count == 0 { return None }
        let (at, episode) = after_e(start + 1 + count)?;
        if let Some((more, last)) = after_e(at) && let Some(end) = end(more) { return Some((end, season, episode, Some(last))) }
        return Some((end(at)?, season, episode, None));
    }
    let (count, season) = digits(start, 2);
    if count == 0 || !is(start + count, b'x') { return None }
    let (found, episode) = digits(start + count + 1, 3);
    if found < 2 { return None }
    Some((end(start + count + 1 + found)?, season, episode, None))
}

/// Without what stands in brackets.
fn without_asides(text: &str) -> String {
    let (mut kept, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(start) = rest.find(['[', '(']) {
        let close = if rest.as_bytes()[start] == b'[' { ']' } else { ')' };
        kept.push_str(&rest[..start]);
        kept.push(' ');
        match rest[start..].find(close) {
            Some(length) => rest = &rest[start + length + 1..],
            None => rest = &rest[start + 1..],
        }
    }
    kept + rest
}
