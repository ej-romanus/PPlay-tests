//! One of a source's texts, read by whole words.

use super::source_facts::{Edition, Making, Picture, Quality};
use crate::player::{Codec, FilmCodec};
use crate::player::tracks::Origin;
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field { File, Name, Description }

/// How large the picture is, and what that is called. SD has more than one name, such as "576p".
pub(crate) type Size = (Quality, &'static str);

/// One of a source's texts, read once from start to end, by whole words only.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SourceText {
    /// Written as a number of lines, such as "2160p" or "3840x1600".
    pub size: Option<Size>,
    /// Written as "4K" or "FHD". "4K" is also said of a 1080p copy of a restored film, so a number wins from it.
    pub loose_size: Option<Size>,
    /// Little to go on, such as "HD", or "4K" in what could be the film's title.
    pub guessed_size: Option<Size>,
    /// Written as "8K", and not of what it was made from.
    says_8k: bool,
    pub is_upscaled: bool,
    pub picture: Picture,
    pub is_hlg: bool,
    pub has_hdr: bool,
    pub has_hdr10: bool,
    pub is_flat: bool,
    pub has_atmos: bool,
    pub has_dtsx: bool,
    pub making: Option<Making>,
    /// The best one it names.
    pub sound: Option<Codec>,
    pub video: Option<(FilmCodec, &'static str)>,
    pub bits: Option<i64>,
    /// 2, 6 or 8. 0 when it isn't said.
    pub speakers: i64,
    pub bytes: Option<i64>,
    pub seeders: Option<i64>,
    /// Filmed in a cinema, a copy for reviewers, or one that got out before the film did.
    pub is_recording: bool,
    /// The first of these.
    pub is_filmed: bool,
    pub is_3d: bool,
    pub has_burned_in_subtitles: bool,
    pub edition: Option<Edition>,
    /// "CD1": the rest of the film is in another file.
    pub is_half: bool,
    /// "sample" or "trailer", where it can't be the film's title.
    pub extra_word: Option<&'static str>,
    /// What its name says is heard in it, as short codes.
    pub languages: BTreeSet<&'static str>,
    /// Languages it speaks of without saying that they are heard, and those of its flags.
    pub mentioned: BTreeSet<&'static str>,
    /// More than one language is heard, so the film's own is most likely among them.
    pub has_several: bool,
    /// "VOSTFR": the film's own sound, with subtitles in one language.
    pub has_original: bool,
    pub is_not_ready: bool,
}

/// Where words that are also ordinary ones begin to count, and where its episode and its year stand.
#[derive(Clone, Copy)]
struct TitleEnd { end: usize, episode: Option<usize>, year: Option<usize> }

impl SourceText {
    /// "8K 2160p" is a 4K copy of an 8K restoration, but "2160p 8K upscale" is what it says.
    pub fn is_8k(&self) -> bool { self.size.is_some_and(|size| size.0 == Quality::P8K) || self.says_8k && (self.size.is_none() || self.is_upscaled) }

    pub const ENDINGS: [&'static str; 13] = ["mkv", "mp4", "m4v", "mov", "avi", "wmv", "flv", "webm", "mpg", "mpeg", "ts", "m2ts", "m3u8"];

    pub fn new(text: Option<&str>, field: Field) -> SourceText {
        let mut read = SourceText::default();
        let Some(text) = text else { return read };
        // Some add-ons send a whole page. What matters comes first.
        let text = first_letters(text, 3000).to_ascii_lowercase();
        SourceLine::each(&text, |line| read.read(line, field));
        // "1080p upscaled to 4K".
        if let (true, Some(loose), Some(size)) = (read.is_upscaled, read.loose_size, read.size) && size.0 < loose.0 { read.size = Some(loose) }
        read
    }

    fn read(&mut self, line: &SourceLine, field: Field) {
        let words = &line.words[..];
        let is_file = field == Field::File || line.looks_like_a_file();
        let title = title_of(line, is_file);
        if field == Field::Name && line.has_waiting_icon { self.is_not_ready = true }
        self.read_languages(line, title, is_file);
        for at in 0..words.len() { self.read_word(words, at, title, is_file, field) }

        let has = |some: &[&str]| words.iter().any(|word| some.contains(&word.text));
        let ending = words.last();
        // What a disc's own file is called, and not a copy that was made from it.
        if is_file && self.making == Some(Making::Encode) && ending.is_some_and(|last| last.text == "m2ts") && !has(&["x264", "x265"])
            && (self.video.is_some_and(|video| video.1 == "VC-1") || has(&["avc", "hevc"])) { self.making = Some(Making::Disc) }
        if is_file && title.episode.is_none() && let Some(last) = ending {
            let is_ending = last.gap == Gap::Dot && SourceText::ENDINGS.contains(&last.text);
            let word = if is_ending { words[..words.len() - 1].last() } else { Some(last) };
            if words.len() > 2 && word.is_some_and(|word| HALVES.contains(&word.text)) { self.is_half = true }
        }
        // These are never larger, unless they say so.
        if has(&["xvid", "divx"]) || is_file && ending.is_some_and(|last| last.text == "avi") || title.episode.is_some() && has(&["hdtv", "pdtv", "dvdscr"]) {
            self.guessed_size.get_or_insert(SD);
        }
    }

    fn read_word(&mut self, words: &[Word], at: usize, title: TitleEnd, is_file: bool, field: Field) {
        let word = &words[at];
        let next = words.get(at + 1).map(|next| next.text);
        let last = (at > 0).then(|| words[at - 1].text);
        let is_past_title = at >= title.end;
        if word.has_digits {
            if self.size.is_none() && (is_past_title || word.text.ends_with('p')) { self.size = lines(word.text, last) }
            if self.bytes.is_none() { self.bytes = bytes(words, at) }
            self.speakers = self.speakers.max(speakers(words, at, is_past_title));
        } else if self.bytes.is_none() && unit(word.text).is_some() { self.bytes = bytes(words, at) }
        if self.seeders.is_none() && !is_file { self.seeders = seeders(words, at) }
        if let Some(found) = making(words, at, is_past_title)
            && self.making.is_none_or(|making| found.is_untouched() && !making.is_untouched()) { self.making = Some(found) }
        if let Some(found) = sound(words, at, is_past_title) && self.sound.is_none_or(|sound| found < sound) { self.sound = Some(found) }
        // "DTS-X" and "DTS:X", but "DTS x 265" has another x.
        if word.text == "dtsx" || is_dtsx(words, at) { self.has_dtsx = true }
        if self.edition.is_none() && title.episode.is_none() && let Some(year) = title.year && at > year { self.edition = edition(words, at, year) }
        if field == Field::File && self.extra_word.is_none()
            && (is_past_title || at == 0) { self.extra_word = EXTRAS.into_iter().find(|extra| *extra == word.text) }

        match meaning_of(word.text) {
            Some(Meaning::Hdr) => {
                let after = text_at(words, at + 2);
                let is_ten = next == Some("10") && !["bit", "bits"].contains(&after);
                let is_plus = next == Some("10+") || is_ten && after == "plus";
                self.add(if is_plus { Picture::Hdr10Plus } else if is_ten { Picture::Hdr10 } else { Picture::Hdr });
            }
            Some(Meaning::Hdr10) => self.add(if next == Some("plus") { Picture::Hdr10Plus } else { Picture::Hdr10 }),
            Some(Meaning::Picture(found)) => {
                match word.text {
                    "hlg" => self.is_hlg = true,
                    "dvhdr" => self.has_hdr = true,
                    "dvhdr10" => self.has_hdr10 = true,
                    _ => {}
                }
                self.add(found);
            }
            // "S02E08.DV.2160p" has it before the first word that ends an episode's title.
            Some(Meaning::Dv) => if is_past_title || title.episode.is_some_and(|episode| at > episode) { self.add(Picture::DolbyVision) },
            Some(Meaning::Dolby) => if next == Some("vision") { self.add(Picture::DolbyVision) },
            Some(Meaning::Flat) => self.is_flat = true,
            Some(Meaning::Atmos) => self.has_atmos = true,
            Some(Meaning::Video(codec, name, depth)) => {
                self.video.get_or_insert((codec, name));
                self.bits = self.bits.or(depth);
            }
            Some(Meaning::LetterBeforeCodec) => {
                match next {
                    Some("264") => { self.video.get_or_insert((FilmCodec::H264, "H.264")); }
                    Some("265") => { self.video.get_or_insert((FilmCodec::Hevc, "HEVC")); }
                    Some("266") => { self.video.get_or_insert((FilmCodec::Other, "VVC")); }
                    _ => {}
                }
                if next == Some("sbs") || is_past_title && next == Some("ou") { self.is_3d = true }
            }
            Some(Meaning::Vc) => if next == Some("1") { self.video.get_or_insert((FilmCodec::Other, "VC-1")); },
            Some(Meaning::Bits(depth)) => { self.bits.get_or_insert(depth); }
            Some(Meaning::Bit) => self.bits = self.bits.or_else(|| last.filter(|last| ["8", "10", "12"].contains(last)).and_then(|last| last.parse().ok())),
            Some(Meaning::Stereo) => if is_past_title { self.speakers = self.speakers.max(2) },
            Some(Meaning::Surround(count)) => self.speakers = self.speakers.max(count),
            Some(Meaning::Recording { is_filmed }) => (self.is_recording, self.is_filmed) = (true, self.is_filmed || is_filmed),
            Some(Meaning::RecordingAfterTitle { is_filmed }) => {
                let is_ending = word.text == "ts" && next.is_none() && word.gap == Gap::Dot;
                if is_past_title && !is_ending { (self.is_recording, self.is_filmed) = (true, self.is_filmed || is_filmed) }
            }
            Some(Meaning::Print) => if is_past_title && last == Some("s") { self.is_recording = true },
            // "Auro-3D" is sound.
            Some(Meaning::ThreeD) => if is_past_title && !matches!(last, Some("auro" | "auro3d" | "auromax")) { self.is_3d = true },
            // Two channels, in Korea and in Australia, have the same name.
            Some(Meaning::SideBySide) => {
                let is_broadcast = title.episode.is_some() || matches!(next, Some("web" | "webdl" | "webrip" | "hdtv"));
                if is_past_title && !is_broadcast && words.iter().any(|word| DISCS.contains(&word.text)) { self.is_3d = true }
            }
            Some(Meaning::BurnedIn) => if is_past_title && at > 0 { self.has_burned_in_subtitles = true },
            Some(Meaning::Loose(quality)) => {
                // "8K scan" and "upscaled from 4K" tell of what it was made from.
                let is_origin = last == Some("from") || quality == Quality::P8K && next.is_some_and(|next| ORIGINS.contains(&next));
                if is_origin {
                } else if quality == Quality::P8K { self.says_8k |= is_past_title }
                else if is_past_title { self.loose_size.get_or_insert((quality, quality.name())); }
                else { self.guessed_size.get_or_insert((quality, quality.name())); }
            }
            Some(Meaning::Upscaled) => if !matches!(last, Some("not" | "no" | "non" | "without")) { self.is_upscaled = true },
            // "2024.2160p.AI.HEVC", but not a film with such a title.
            Some(Meaning::UpscaledAfterTitle) =>
                if is_past_title && words[..at].iter().any(|word| word.is_year() || COPY_WORDS.contains(&word.text) || lines(word.text, None).is_some()) {
                    self.is_upscaled = true;
                },
            Some(Meaning::Enhanced) => if last == Some("ai") { self.is_upscaled = true },
            Some(Meaning::Up) => if matches!(next, Some("scaled" | "scale" | "scaling")) { self.is_upscaled = true },
            Some(Meaning::Hd) => match last {
                Some("ultra") => { self.loose_size.get_or_insert((Quality::P4K, "4K")); }
                Some("full") => { self.loose_size.get_or_insert((Quality::P1080, "1080p")); }
                _ => if field == Field::Name && is_past_title && last != Some("dts") && !matches!(next, Some("rip" | "ts" | "tc" | "cam")) {
                    self.guessed_size.get_or_insert((Quality::P720, "720p"));
                },
            },
            Some(Meaning::Sd) => if is_past_title { self.guessed_size.get_or_insert(SD); },
            Some(Meaning::Not) => if !is_file && matches!(next, Some("cached" | "ready")) { self.is_not_ready = true },
            Some(Meaning::NotCached) => if !is_file { self.is_not_ready = true },
            // "[RD download]" is how the best-known add-on says that a service doesn't have the film yet.
            Some(Meaning::Download) => if field == Field::Name && last.is_some_and(|last| SERVICES.contains(&last)) { self.is_not_ready = true },
            None => {}
        }
    }

    fn add(&mut self, found: Picture) {
        if found == Picture::Hdr { self.has_hdr = true }
        if found == Picture::Hdr10 || found == Picture::Hdr10Plus { self.has_hdr10 = true }
        self.picture = self.picture.max(found);
    }

    // What is heard in it

    /// A film is only taken for a dub when that is certain, so what could be about subtitles or be part of a title says nothing here.
    fn read_languages(&mut self, line: &SourceLine, title: TitleEnd, is_file: bool) {
        let words = &line.words[..];
        for flag in &line.flags { if let Ok(letters) = std::str::from_utf8(flag)
            && FLAGS.contains(&letters) { self.mentioned.extend(Origin::of_flag(letters)) } }
        let Some(start) = languages_start(line, title, is_file) else {
            self.mentioned.extend(words.iter().filter_map(|word| language(word.text)));
            return;
        };
        let word = |place: usize| text_at(words, place);
        let mut is_about_subtitles = false;
        for at in start..words.len() {
            let (text, is_before_subtitles) = (word(at), SUBTITLES.contains(&word(at + 1)));
            let before = word(at.wrapping_sub(1));
            if SUBTITLES.contains(&text) {
                is_about_subtitles = true;
            } else if ORIGINALS.contains(&text) {
                self.has_original = true;
            } else if text.strip_prefix("multi").is_some_and(are_digits) || SEVERAL.contains(&text) || ["dl", "ml"].contains(&text) && before != "web" {
                if !is_before_subtitles && !is_about_subtitles { self.has_several = true }
            } else if let Some(found) = language(text) {
                if is_about_subtitles { continue }
                // "iTA.ENG.SUB.iTA" has two languages and subtitles in one. In "iTA.ENG.SUBS" nobody can say what the second one is.
                if is_before_subtitles && language(word(at + 2)).is_none() {
                    if language(before).is_some() && at > start { self.mentioned.insert(found); }
                    continue;
                }
                // The names of anime mostly say it of the subtitles.
                if line.starts_in_bracket && found == "en" && !["dub", "dubbed", "audio"].contains(&word(at + 1)) && !["dub", "dubbed"].contains(&before) {
                    self.mentioned.insert(found);
                    continue;
                }
                self.languages.insert(found);
            } else {
                is_about_subtitles = false;
            }
        }
    }

    /// Wide films have fewer lines than their name says, so the width counts too.
    pub fn frame(width: i64, height: i64) -> Option<Size> {
        if !(240..=8192).contains(&width) || !(130..=4400).contains(&height) { return None }
        let quality = if width >= 7000 || height >= 4000 { Quality::P8K } else if width >= 3000 || height >= 2000 { Quality::P4K }
            else if width >= 2300 || height >= 1300 { Quality::P1440 }
            else if width >= 1700 || height >= 1000 { Quality::P1080 } else if width >= 1100 || height >= 700 { Quality::P720 } else { Quality::Sd };
        Some((quality, if quality == Quality::Sd { small(height).unwrap_or(quality.name()) } else { quality.name() }))
    }
}

const SD: Size = (Quality::Sd, Quality::Sd.name());

/// The first so many letters of a text.
pub(crate) fn first_letters(text: &str, most: usize) -> &str {
    // Every letter is one byte at least, so most texts need no counting.
    if text.len() <= most { return text }
    text.char_indices().nth(most).map_or(text, |(end, _)| &text[..end])
}

/// Also true of nothing at all.
pub(crate) fn are_digits(text: &str) -> bool { text.bytes().all(|byte| byte.is_ascii_digit()) }

/// Empty where there is none. Before the first one is beyond the last one too, so a place may wrap around.
fn text_at<'a>(words: &[Word<'a>], place: usize) -> &'a str { words.get(place).map_or("", |word| word.text) }

/// What the word means by itself. "HDCAMv2" and "TSv3" are later copies of the same.
fn meaning_of(word: &str) -> Option<Meaning> {
    if let Some(known) = MEANINGS.get(word) { return Some(*known) }
    if let Some(start) = word.strip_suffix('+') { return MEANINGS.get(start).copied() }
    let first = word.strip_suffix(|last: char| last.is_ascii_digit())?.strip_suffix('v')?;
    if ["cam", "hdcam", "hqcam", "ts", "hdts", "tc", "hdtc"].contains(&first) { MEANINGS.get(first).copied() } else { None }
}

/// "DTS-X", "DTS:X" and "DTS.X7.1", but "DTS x 265" and "DTS.x264" have another x.
fn is_dtsx(words: &[Word], at: usize) -> bool {
    if text_at(words, at.wrapping_sub(1)) != "dts" { return false }
    let next = text_at(words, at + 1);
    match words[at].text {
        "x" => !["264", "265", "266"].contains(&next),
        "x5" | "x7" => next == "1",
        _ => false,
    }
}

const DISCS: [&str; 5] = ["3d", "bluray", "blu", "bdrip", "bd"];
const EXTRAS: [&str; 4] = ["sample", "trailer", "teaser", "featurette"];
const HALVES: [&str; 4] = ["cd1", "cd2", "disc1", "disc2"];

/// Which cut of the film it is.
fn edition(words: &[Word], at: usize, year: usize) -> Option<Edition> {
    let next = text_at(words, at + 1);
    match text_at(words, at) {
        "extended" => Some(Edition::Extended),
        "directors" if next == "cut" => Some(Edition::Directors),
        "director" if next == "s" && text_at(words, at + 2) == "cut" => Some(Edition::Directors),
        "dc" if at - 1 == year => Some(Edition::Directors),
        "final" if next == "cut" => Some(Edition::Final),
        "theatrical" => Some(Edition::Theatrical),
        "unrated" | "uncut" => Some(Edition::Uncut),
        "special" if next == "edition" => Some(Edition::Special),
        // "IMAX Enhanced" is a kind of HDR and sound.
        "imax" if next != "enhanced" => Some(Edition::Imax),
        "open" if next == "matte" => Some(Edition::OpenMatte),
        _ => None,
    }
}

// Where the film's own title ends

/// A title ends at its year or episode. After an episode comes its own title, so there they count from the first word about the copy.
fn title_of(line: &SourceLine, is_file: bool) -> TitleEnd {
    let words = &line.words[..];
    let resolution = words.iter().position(|word| word.has_digits && word.text.ends_with('p') && lines(word.text, None).is_some()).unwrap_or(words.len());
    let year = words[..resolution].iter().rposition(Word::is_year);
    let Some(episode) = words[..resolution].iter().position(Word::is_episode) else {
        return TitleEnd { end: year.map_or(usize::from(is_file), |year| year + 1), episode: None, year };
    };
    let end = episode.max(year.unwrap_or(0)) + 1;
    TitleEnd { end: if is_file { first_about_the_copy(words, end).unwrap_or(words.len()) } else { end }, episode: Some(episode), year }
}

fn first_about_the_copy(words: &[Word], start: usize) -> Option<usize> {
    (start..words.len()).find(|at| COPY_WORDS.contains(&words[*at].text) || lines(words[*at].text, None).is_some())
}

const COPY_WORDS: [&str; 37] = ["8k", "4k", "uhd", "web", "webdl", "webrip", "webcap", "hdtv", "hdtvrip", "bluray", "blu", "bd", "bdrip", "bdremux", "brrip",
                                "uhdremux", "dvdrip", "dvd", "remux", "amzn", "nf", "dsnp", "atvp", "hmax", "hulu", "proper", "repack",
                                "av1", "hevc", "avc", "x264", "x265", "h264", "h265", "hdr", "hdr10", "dovi"];

/// `None` where a title can't be told from what comes after it.
fn languages_start(line: &SourceLine, title: TitleEnd, is_file: bool) -> Option<usize> {
    let words = &line.words[..];
    if title.episode.is_none() && let Some(year) = title.year { return Some(year + 1) }
    if title.episode.is_none() && !is_file || words.is_empty() { return None }
    let first = title.episode.map_or(1, |episode| episode.max(title.year.unwrap_or(0)) + 1);
    let copy = first_about_the_copy(words, first)?;
    if title.episode.is_none() && !line.starts_in_bracket { return Some(copy) }
    // "S02E01.iTA.ENG.1080p": the languages stand between the episode's title and the rest.
    let mut start = copy;
    while start > first && is_about_languages(words[start - 1].text) { start -= 1 }
    // "[Group] Name - 05 [English Dub] [CR WEB-DL 1080p]"
    if line.starts_in_bracket
        && let Some(dub) = (first..start).find(|at| language(words[*at].text).is_some() && ["dub", "dubbed"].contains(&words[at + 1].text)) { return Some(dub) }
    // "S01E03.The.German.1080p"
    Some(if start > first && ["the", "a", "an", "of", "in", "to", "and", "my"].contains(&words[start - 1].text) { copy } else { start })
}

fn is_about_languages(word: &str) -> bool {
    language(word).is_some() || SEVERAL.contains(&word) || SUBTITLES.contains(&word) || ["dl", "ml", "dub", "dubbed", "audio"].contains(&word)
}

fn language(word: &str) -> Option<&'static str> { LANGUAGES.get(word).copied() }

/// Those with only two letters are ordinary words too often.
static LANGUAGES: LazyLock<FxHashMap<&str, &str>> = LazyLock::new(|| {
    let all = [("it", "ita italian"), ("en", "eng english"), ("de", "ger german deutsch"), ("fr", "french truefrench vff vfq vfi vf2"),
        ("es", "spa spanish castellano latino"),
               ("pt", "portuguese dublado"), ("hi", "hin hindi"), ("ta", "tam tamil"), ("te", "tel telugu"), ("ml", "malayalam"), ("kn", "kannada"),
                   ("ru", "rus russian дубляж"),
               ("uk", "ukr"), ("pl", "polish pldub"), ("tr", "turkish dublaj"), ("ko", "kor korean"), ("ja", "jpn japanese"),
                   ("zh", "chinese mandarin cantonese")];
    all.into_iter().flat_map(|(language, words)| words.split(' ').map(move |word| (word, language))).collect()
});

const SEVERAL: [&str; 4] = ["multi", "dual", "dualaudio", "multiaudio"];
const ORIGINALS: [&str; 4] = ["vostfr", "subfrench", "korsub", "korsubs"];
const SUBTITLES: [&str; 5] = ["sub", "subs", "subbed", "subtitle", "subtitles"];

/// By a country's two letters.
const FLAGS: [&str; 45] = ["ae", "ar", "at", "au", "be", "br", "ca", "ch", "cl", "cn", "co", "cz", "de", "dk", "es", "fi", "fr", "gb", "gr", "hk", "hu", "id",
    "ie", "il", "in",
                           "ir", "is", "it", "jp", "kr", "mx", "nl", "no", "nz", "pl", "pt", "ro", "ru", "se", "th", "tr", "tw", "ua", "us", "vn"];

// Numbers

fn lines(text: &str, last: Option<&str>) -> Option<Size> {
    // Most words are neither, and this is asked of every one.
    if !text.bytes().any(|byte| byte.is_ascii_digit()) { return None }
    if let Some((width, height)) = text.split_once('x') {
        let width = ["bd", "dvd", "web"].iter().find_map(|start| width.strip_prefix(start)).unwrap_or(width);
        return SourceText::frame(width.parse().ok()?, height.parse().ok()?);
    }
    if let Ok(height) = text.parse::<i64>() {
        let width = last?.parse::<i64>().ok()?;
        return if [8192, 7680, 4096, 3840, 2560, 1920, 1280].contains(&width) { SourceText::frame(width, height) } else { None };
    }
    let rest = ["uhd", "fhd", "bd", "hd", "web", "m"].iter().find_map(|start| text.strip_prefix(start)).unwrap_or(text);
    let (digits, after) = digits_first(rest);
    // "1080p", "1080i" and "1080p60".
    if !are_digits(after.strip_prefix(['p', 'i'])?) { return None }
    match digits.parse().ok()? {
        4320 => Some((Quality::P8K, "8K")),
        2160 => Some((Quality::P4K, "4K")),
        1440 => Some((Quality::P1440, "1440p")),
        1080 => Some((Quality::P1080, "1080p")),
        720 | 800 => Some((Quality::P720, "720p")),
        height => small(height).map(|name| (Quality::Sd, name)),
    }
}

/// The digits it begins with, and the rest.
fn digits_first(text: &str) -> (&str, &str) { text.split_at(text.bytes().take_while(u8::is_ascii_digit).count()) }

fn small(height: i64) -> Option<&'static str> {
    match height {
        576 => Some("576p"),
        540 => Some("540p"),
        480 => Some("480p"),
        360 => Some("360p"),
        240 => Some("240p"),
        144 => Some("144p"),
        _ => None,
    }
}

fn unit(text: &str) -> Option<f64> {
    match text {
        "mb" | "mib" => Some(f64::from(1 << 20)),
        "gb" | "gib" => Some(f64::from(1 << 30)),
        "tb" | "tib" => Some((1_i64 << 40) as f64),
        _ => None,
    }
}

/// "2.4 GB" and "2.4GB". `at` is the word with the unit.
fn bytes(words: &[Word], at: usize) -> Option<i64> {
    let (digits, rest) = digits_first(words[at].text);
    let unit = unit(rest)?;
    let (number, place) = if digits.is_empty() {
        if at == 0 { return None }
        words[at - 1].text.parse::<i64>().ok()?;
        (words[at - 1].text, at - 1)
    } else { (digits, at) };
    // A speed, not a size.
    if words.get(at + 1).is_some_and(|next| next.text == "s" && next.gap == Gap::Slash) { return None }
    let before = text_at(words, place.wrapping_sub(1));
    let value: f64 = match words[place].gap {
        Gap::Comma if number.len() == 3 && !before.is_empty() && are_digits(before) => format!("{before}{number}").parse().ok()?,
        Gap::Dot | Gap::Comma if !before.is_empty() && are_digits(before) => format!("{before}.{number}").parse().ok()?,
        _ => number.parse().ok()?,
    };
    (value > 0.0 && value * unit < 1e15).then_some((value * unit) as i64)
}

/// "5.1", "DDP5.1", "DD+ 5 1" and "6ch". A size or a rating can look the same.
fn speakers(words: &[Word], at: usize, is_past_title: bool) -> i64 {
    let word = words[at].text;
    let (count, second) = match word.as_bytes().last() {
        Some(b'7') => (8, ["1", "1ch"]),
        Some(b'5') => (6, ["1", "1ch"]),
        Some(b'2') => (2, ["0", "0ch"]),
        _ => return 0,
    };
    let Some(next) = words.get(at + 1).filter(|next| second.contains(&next.text)) else { return 0 };
    let codec = &word[..word.len() - 1];
    if !codec.is_empty() { return if SOUNDS.contains(&codec) { count } else { 0 } }
    let last = text_at(words, at.wrapping_sub(1));
    if SOUNDS.contains(&last) { return count }
    let is_something_else = words.get(at + 2).is_some_and(|after| unit(after.text).is_some() || after.text == "10" && after.gap == Gap::Slash);
    let is_sound = is_past_title && next.gap == Gap::Dot && !is_something_else && !["imdb", "rating"].contains(&last) && words[at].icon != Some(Icon::Star);
    if is_sound { count } else { 0 }
}

const SOUNDS: [&str; 18] = ["dd", "dd+", "ddp", "ddpa", "ac3", "eac3", "aac", "dts", "truehd", "flac", "opus", "pcm", "lpcm", "ma",
                            "hdma", "atmos", "x", "hd"];

/// The word without the speakers that are often stuck to it.
fn codec_at<'a>(words: &[Word<'a>], place: usize) -> &'a str {
    let mut text = text_at(words, place);
    // "FLACx2" and "2flac" are two tracks.
    if text.chars().count() > 4 && text != "dtsx"
        && let Some(single) = text.strip_suffix(['2', '3', '4']).and_then(|text| text.strip_suffix('x')) { text = single }
    if let Some(single) = text.strip_prefix(['2', '3', '4']) && codec(single).is_some() { text = single }
    if !text.ends_with(|last: char| last.is_ascii_digit()) || codec(text).is_some() { return text }
    text.trim_end_matches(|last: char| last.is_ascii_digit())
}

/// "TrueHD", "DTS-HD MA", "DD+5.1", "E-AC-3" and "Dolby Digital Plus".
fn sound(words: &[Word], at: usize, is_past_title: bool) -> Option<Codec> {
    let (next, last) = (text_at(words, at + 1), text_at(words, at.wrapping_sub(1)));
    match codec_at(words, at) {
        "ac3" if last == "e" => Some(Codec::DolbyDigitalPlus),
        "eac" if next == "3" => Some(Codec::DolbyDigitalPlus),
        "ac" if next == "3" => Some(if last == "e" { Codec::DolbyDigitalPlus } else { Codec::DolbyDigital }),
        "dolby" if next == "digital" => Some(if text_at(words, at + 2) == "plus" { Codec::DolbyDigitalPlus } else { Codec::DolbyDigital }),
        "dolby" if next == "digital+" => Some(Codec::DolbyDigitalPlus),
        "ma" if ["hd", "dts"].contains(&last) => Some(Codec::DtsHDMA),
        codec @ ("dts" | "dtshd") => {
            let is_followed = codec_at(words, at + 1) == "hd";
            let next = if is_followed { text_at(words, at + 2) } else { next };
            if ["hra", "hr", "hi", "high"].contains(&next) { return Some(Codec::DtsHDHRA) }
            // Hardly any disc has another kind of DTS-HD.
            Some(if codec == "dtshd" || is_followed || next == "ma" { Codec::DtsHDMA } else { Codec::Dts })
        }
        "dtsx" => Some(Codec::DtsHDMA),
        "x" if is_dtsx(words, at) => Some(Codec::DtsHDMA),
        // Words that a title can hold too.
        "opus" | "dd" if !is_past_title => None,
        text => codec(text),
    }
}

fn codec(text: &str) -> Option<Codec> {
    match text {
        "truehd" => Some(Codec::TrueHD),
        "hdma" | "dtshdma" | "dtsma" => Some(Codec::DtsHDMA),
        "flac" => Some(Codec::Flac),
        "alac" => Some(Codec::Alac),
        "pcm" | "lpcm" => Some(Codec::Pcm),
        "ddp" | "dd+" | "ddpa" | "eac3" => Some(Codec::DolbyDigitalPlus),
        "ac4" => Some(Codec::DolbyAC4),
        "dd" | "ac3" => Some(Codec::DolbyDigital),
        "aac" | "heaac" => Some(Codec::Aac),
        "opus" => Some(Codec::Opus),
        "vorbis" => Some(Codec::Vorbis),
        "mp3" => Some(Codec::Mp3),
        "mp2" => Some(Codec::Mp2),
        _ => None,
    }
}

/// "BluRay", "BD-Remux", "COMPLETE.UHD.BLURAY" and "WEB-DL".
fn making(words: &[Word], at: usize, is_past_title: bool) -> Option<Making> {
    let next = text_at(words, at + 1);
    match words[at].text {
        "complete" => {
            let next = if next == "uhd" { text_at(words, at + 2) } else { next };
            (next == "bluray" || next == "blu").then_some(Making::Disc)
        }
        "blu" => (next == "ray").then_some(Making::Encode),
        "bd" => is_past_title.then_some(Making::Encode),
        "dvd" => is_past_title.then_some(Making::Dvd),
        "hd" | "br" if is_past_title && next == "rip" => Some(Making::CopyOfCopy),
        "tv" if is_past_title && next == "rip" => Some(Making::Tv),
        "web" => {
            if !is_past_title || text_at(words, at.wrapping_sub(1)) == "the" { return None }
            Some(if ["rip", "cap"].contains(&next) { Making::WebRip } else if next == "dlrip" { Making::CopyOfCopy } else { Making::Web })
        }
        text if text.starts_with("bd") && lines(text, None).is_some() => Some(Making::Encode),
        "bdmv" | "bdiso" | "bd25" | "bd50" | "bd66" | "bd100" | "dvd5" | "dvd9" => Some(Making::Disc),
        "remux" | "bdremux" | "uhdremux" | "dvdremux" => Some(Making::Remux),
        "bluray" | "bdrip" | "bdmux" | "uhdrip" | "hddvd" | "hddvdrip" => Some(Making::Encode),
        "dvdrip" | "dvdmux" => Some(Making::Dvd),
        "webdl" | "webmux" | "dlmux" | "webdlmux" => Some(Making::Web),
        "webrip" | "webcap" | "vodrip" => Some(Making::WebRip),
        "hdtv" | "hdtvrip" | "pdtv" | "dtvrip" | "tvrip" | "satrip" | "dvbrip" | "dsr" | "vhsrip" | "ldrip" => Some(Making::Tv),
        "brrip" | "hdrip" | "webdlrip" => Some(Making::CopyOfCopy),
        _ => None,
    }
}

/// "👤 89", "Seeders: 89" and "89 seeders".
fn seeders(words: &[Word], at: usize) -> Option<i64> {
    let (word, next) = (&words[at], words.get(at + 1));
    if word.icon == Some(Icon::People) && let Ok(count) = word.text.parse::<i64>() && count < 10_000_000 {
        let rest = next.filter(|next| next.gap == Gap::Comma && next.text.len() == 3).and_then(|next| next.text.parse::<i64>().ok());
        return Some(rest.map_or(count, |rest| count * 1000 + rest));
    }
    if word.text != "seeders" && word.text != "seeds" { return None }
    if let Some(next) = next.filter(|next| next.gap == Gap::Colon) { return next.text.parse().ok() }
    text_at(words, at.wrapping_sub(1)).parse().ok()
}

// Words

#[derive(Clone, Copy)]
enum Meaning {
    Hdr, Hdr10, Picture(Picture), Dv, Dolby, Flat, Atmos,
    Video(FilmCodec, &'static str, Option<i64>), LetterBeforeCodec, Vc, Bits(i64), Bit,
    Stereo, Surround(i64),
    Recording { is_filmed: bool }, RecordingAfterTitle { is_filmed: bool }, Print, ThreeD, SideBySide, BurnedIn,
    Loose(Quality), Hd, Sd, Upscaled, UpscaledAfterTitle, Enhanced, Up,
    Not, NotCached, Download,
}

static MEANINGS: LazyLock<FxHashMap<&str, Meaning>> = LazyLock::new(|| {
    use Meaning::*;
    let all: &[(&[&str], Meaning)] = &[
        (&["hdr"], Hdr), (&["hdr10"], Hdr10), (&["hdr10+", "hdr10plus", "hdr10p"], Picture(self::Picture::Hdr10Plus)), (&["hlg"], Picture(self::Picture::Hdr)),
        (&["dovi", "dolbyvision", "dvhdr", "dvhdr10", "dvhe", "dvh1"], Picture(self::Picture::DolbyVision)),
        (&["dv"], Dv), (&["dolby"], Dolby), (&["sdr"], Flat), (&["atmos", "ddpa", "ddpa5", "ddpa7"], Atmos),
        (&["hi10p", "hi10"], Video(FilmCodec::H264, "H.264", Some(10))), (&["hevc10", "ma10p", "main10"], Video(FilmCodec::Hevc, "HEVC", Some(10))),
        (&["av1", "av01"], Video(FilmCodec::Av1, "AV1", None)), (&["vp9", "vp09"], Video(FilmCodec::Other, "VP9", None)),
        (&["xvid"], Video(FilmCodec::Other, "XviD", None)), (&["divx"], Video(FilmCodec::Other, "DivX", None)),
            (&["mpeg2"], Video(FilmCodec::Other, "MPEG-2", None)),
        (&["vc1"], Video(FilmCodec::Other, "VC-1", None)), (&["h", "x", "half", "full"], LetterBeforeCodec), (&["vc"], Vc),
        (&["8bit"], Bits(8)), (&["10bit", "10bits", "yuv420p10"], Bits(10)), (&["12bit"], Bits(12)), (&["bit", "bits"], Bit),
        (&["stereo", "2ch"], Stereo), (&["6ch"], Surround(6)), (&["8ch"], Surround(8)),
        (&["3d", "bd3d", "hsbs", "fsbs", "halfsbs", "fullsbs", "hou", "halfou", "htab", "mvc"], ThreeD), (&["sbs"], SideBySide),
        (&["hc", "hardsub", "hardsubs", "hardsubbed", "hardcoded", "korsub", "korsubs"], BurnedIn),
        (&["8k"], Loose(Quality::P8K)), (&["4k", "uhd"], Loose(Quality::P4K)), (&["2k", "qhd"], Loose(Quality::P1440)), (&["fhd"], Loose(Quality::P1080)),
        (&["hd"], Hd), (&["sd", "dvd", "dvdrip"], Sd), (&["enhanced", "remaster", "remastered"], Enhanced), (&["up"], Up), (&["ai", "ups"], UpscaledAfterTitle),
        (&["not"], Not), (&["uncached"], NotCached), (&["download"], Download),
        (&["upscale", "upscaled", "upscaling", "upscaler", "upscales", "upres", "uprez", "topaz", "upsuhd", "upscaleduhd",
           "theupscaler", "aienhanced", "aiupscale", "aiupscaled", "aius", "aiup", "aiups", "esrgan", "realesrgan", "waifu2x", "guyzo"], Upscaled),
        (&["vvc", "x266", "h266"], Video(FilmCodec::Other, "VVC", None)),
        (&["hevc", "x265", "h265"], Video(FilmCodec::Hevc, "HEVC", None)),
        (&["avc", "x264", "h264"], Video(FilmCodec::H264, "H.264", None)),
        (&["hdcam", "hqcam", "qcam", "camrip", "hdcamrip", "hqcamrip", "telesync", "hdts", "tsrip", "hdtsrip", "predvd", "predvdrip", "pdvd",
           "pdvdrip"], Recording { is_filmed: true }),
        (&["telecine", "hdtc", "tcrip", "hdtcrip", "dvdscr", "bdscr", "webscr", "webscreener"], Recording { is_filmed: false }),
        (&["cam", "ts"], RecordingAfterTitle { is_filmed: true }),
        (&["tc", "scr", "screener", "r5", "workprint"], RecordingAfterTitle { is_filmed: false }),
        (&["print"], Print),
    ];
    all.iter().flat_map(|(words, meaning)| words.iter().map(move |word| (*word, *meaning))).collect()
});

const ORIGINS: [&str; 13] = ["to", "scan", "scanned", "master", "mastered", "remaster", "remastered", "restored", "restoration", "source",
                             "downscale", "downscaled", "downsampled"];

const SERVICES: [&str; 13] = ["rd", "pm", "ad", "dl", "en", "tb", "oc", "ed", "pp", "pk", "putio", "dr", "st"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Gap { Dot, Comma, Colon, Slash, #[default] Other }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Icon { People, Star }

/// A piece of the text itself, which is in small letters already.
#[derive(Clone, Copy, Default)]
struct Word<'a> {
    text: &'a str,
    /// What stands between it and the word before.
    gap: Gap,
    /// The last picture before it.
    icon: Option<Icon>,
    has_digits: bool,
}

impl Word<'_> {
    fn is_year(&self) -> bool { self.text.len() == 4 && are_digits(self.text) && (self.text.starts_with("19") || self.text.starts_with("20")) }

    /// "s01e02", "s01" and "1x02".
    fn is_episode(&self) -> bool {
        if !self.has_digits { return false }
        if let Some(after) = self.text.strip_prefix('s') {
            let (season, rest) = digits_first(after);
            return (1..=4).contains(&season.len())
                && (rest.is_empty() || rest.strip_prefix('e').is_some_and(|rest| rest.starts_with(|first: char| first.is_ascii_digit())));
        }
        self.text.split_once('x').is_some_and(|(season, episode)| {
            (1..=2).contains(&season.len()) && (2..=3).contains(&episode.len()) && are_digits(season) && are_digits(episode)
        })
    }
}

/// One line of a source's text, cut into small-letter words.
#[derive(Default)]
struct SourceLine<'a> {
    words: Vec<Word<'a>>,
    has_waiting_icon: bool,
    /// "[Group] Name", as the names of anime are.
    starts_in_bracket: bool,
    /// The countries of the flags in it, in two small letters.
    flags: Vec<[u8; 2]>,
    dots: usize,
    spaces: usize,
}

/// The word that is being read, and what came before it.
#[derive(Default)]
struct Reading {
    /// Where it began.
    start: Option<usize>,
    word_gap: Gap,
    has_digits: bool,
    icon: Option<Icon>,
    gap: Option<Gap>,
    gap_length: usize,
}

impl<'a> SourceLine<'a> {
    fn looks_like_a_file(&self) -> bool {
        let Some(last) = self.words.last().filter(|_| self.words.len() > 1) else { return false };
        last.gap == Gap::Dot && SourceText::ENDINGS.contains(&last.text) || self.spaces == 0 && self.dots > 2
    }

    fn end_word(&mut self, text: &'a str, reading: &mut Reading, end: usize) {
        let Some(start) = reading.start else { return };
        self.words.push(Word { text: &text[start..end], gap: reading.word_gap, icon: reading.icon, has_digits: reading.has_digits });
        *reading = Reading::default();
    }

    /// Gives every line that holds something. They share the room that their words take.
    fn each(text: &'a str, mut read: impl FnMut(&SourceLine)) {
        let (mut line, mut now, mut flag) = (SourceLine::default(), Reading::default(), None::<u8>);
        let mut end_line = |line: &mut SourceLine<'a>| {
            if !line.words.is_empty() || line.has_waiting_icon || !line.flags.is_empty() { read(line) }
            line.words.clear();
            line.flags.clear();
            (line.has_waiting_icon, line.starts_in_bracket, line.dots, line.spaces) = (false, false, 0, 0);
        };
        for (at, letter) in text.char_indices() {
            let is_digit = letter.is_ascii_digit();
            let is_letter = letter.is_ascii_lowercase() || matches!(letter, '\u{C0}'..'\u{2000}' | '\u{2E80}'..'\u{1F000}') && letter.is_alphabetic();
            if is_digit || is_letter {
                if now.start.is_none() {
                    now.start = Some(at);
                    now.word_gap = if now.gap_length == 1 || now.gap == Some(Gap::Colon) { now.gap.unwrap_or_default() } else { Gap::Other };
                }
                now.has_digits |= is_digit;
                continue;
            }
            // "HDR10+" and "DD+5.1".
            if letter == '+' && now.start.is_some() {
                line.end_word(text, &mut now, at + 1);
                continue;
            }
            line.end_word(text, &mut now, at);
            now.gap_length += 1;
            match letter {
                '\n' | '\r' | '\u{2028}' => {
                    end_line(&mut line);
                    (now, flag) = (Reading::default(), None);
                }
                '.' => {
                    line.dots += 1;
                    now.gap = Some(Gap::Dot);
                }
                ',' => now.gap = Some(Gap::Comma),
                ':' => now.gap = Some(Gap::Colon),
                '/' => now.gap = Some(Gap::Slash),
                ' ' | '\t' | '\u{A0}' => {
                    line.spaces += 1;
                    now.gap.get_or_insert_default();
                }
                '\u{1F464}' | '\u{1F465}' | '\u{1F331}' | '\u{21C4}' => now.icon = Some(Icon::People),
                '\u{2B50}' | '\u{2605}' => now.icon = Some(Icon::Star),
                '\u{23F3}' | '\u{2B07}' => line.has_waiting_icon = true,
                // A flag is made of two letters of its own.
                '\u{1F1E6}'..='\u{1F1FF}' => {
                    let letter = b'a' + (letter as u32 - 0x1F1E6) as u8;
                    if let Some(first) = flag.take() { line.flags.push([first, letter]) } else { flag = Some(letter) }
                }
                // What makes a picture coloured, or joins two.
                '\u{FE0F}' | '\u{200D}' => {}
                _ => {
                    if letter == '[' && line.words.is_empty() { line.starts_in_bracket = true }
                    now.icon = None;
                    now.gap.get_or_insert_default();
                }
            }
        }
        line.end_word(text, &mut now, text.len());
        end_line(&mut line);
    }
}
