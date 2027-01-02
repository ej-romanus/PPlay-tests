//! Sentences for the viewer in their language, from `App/Languages/Localizable.xcstrings`. What isn't there yet stays in English.
//!
//! ```ignore
//! tr!("Try again")
//! tr!("Because you watched %@", title)
//! tr!("%lld seasons", count = seasons)      // also gives "1 season", and the other forms that some languages have
//! tr!("%@ left"; "side", number)            // tells apart what only English says with the same words
//! ```
//!
//! The keys are those of the list. The compiler looks each of them up, so a sentence that isn't in the list, or that gets too few values, doesn't
//! build, and the app only has to read at a place that it knows. `build.rs` makes one table for each language, and only that of the
//! viewer's is ever touched. What only PPlay for Windows says is in `data/windows.json`.

use std::cell::Cell;
use std::fmt::{Display, Write};
use std::sync::atomic::{AtomicU32, Ordering::*};
use std::sync::{Mutex, OnceLock};

use crate::dates::Formats;
use crate::settings::{Settings, Value};

include!(concat!(env!("OUT_DIR"), "/words.rs"));

const BEGIN: u64 = 0xcbf2_9ce4_8422_2325;

const fn hash(mut hash: u64, text: &[u8]) -> u64 {
    let mut at = 0;
    while at < text.len() { hash = (hash ^ text[at] as u64).wrapping_mul(0x0000_0100_0000_01b3); at += 1 }
    hash
}

const fn place(hash: u64) -> Option<u16> {
    let (mut from, mut to) = (0, HASHES.len());
    while from < to {
        let middle = (from + to) / 2;
        if HASHES[middle] == hash { return Some(middle as u16) }
        if HASHES[middle] < hash { from = middle + 1 } else { to = middle }
    }
    None
}

/// Where a sentence is in the tables, with its other forms.
#[derive(Clone, Copy)]
pub struct Sentence { usual: u16, one: u16, few: u16 }

/// For `tr!`, while the app is compiled.
#[doc(hidden)]
pub const fn sentence(key: &str, sense: Option<&str>, values: usize, has_count: bool) -> Sentence {
    let (mut at, mut places, mut numbers, bytes) = (0, 0, 0, key.as_bytes());
    while at + 1 < bytes.len() {
        if bytes[at] == b'%' {
            if bytes[at + 1] == b'@' { places += 1 }
            if bytes[at + 1] == b'l' && at + 3 < bytes.len() && bytes[at + 2] == b'l' && bytes[at + 3] == b'd' { numbers += 1 }
            at += 1;
        }
        at += 1;
    }
    // Without values nothing is put in, and a percent sign is only that.
    if values > 0 || places + numbers > 0 {
        assert!(places + numbers == values, "this sentence takes another number of values");
        assert!(numbers == has_count as usize, "what goes where %lld is has to be written as count = …, and nothing else");
    }
    let begun = hash(BEGIN, bytes);
    let whole = match sense { Some(sense) => hash(hash(begun, b"#"), sense.as_bytes()), None => begun };
    let Some(usual) = place(whole) else { panic!("this sentence is not in App/Languages/Localizable.xcstrings, nor in crates/base/data/windows.json") };
    let one = if has_count { place(hash(begun, b"#one")) } else { None };
    let few = if has_count { place(hash(begun, b"#few")) } else { None };
    Sentence { usual, one: match one { Some(one) => one, None => usual }, few: match few { Some(few) => few, None => usual } }
}

/// What is put into a sentence.
#[doc(hidden)]
pub enum Put<'a> { Text(&'a dyn Display), Count(i64) }

/// A sentence in the viewer's language. See the top of `words.rs`.
/// ```
/// assert_eq!(pplay_base::tr!("%@ left"; "side", 20).is_empty(), false);
/// ```
/// One that isn't in the list doesn't build, nor does one with a value too few:
/// ```compile_fail
/// pplay_base::tr!("Nobody has translated this");
/// ```
/// ```compile_fail
/// pplay_base::tr!("%@ and %lld others", "Dune");
/// ```
#[macro_export]
macro_rules! tr {
    ($key:literal $(,)?) => { ::std::string::String::from($crate::tr_str!($key)) };
    ($key:literal ; $sense:literal $(,)?) => { ::std::string::String::from($crate::tr_str!($key; $sense)) };
    ($key:literal ; $sense:literal, $($values:tt)+) => { $crate::__tr!(($key, Some($sense)) [] [] $($values)+) };
    ($key:literal , $($values:tt)+) => { $crate::__tr!(($key, None) [] [] $($values)+) };
}

/// The same for a sentence that nothing is put into, as it lies in the table: nothing is copied.
#[macro_export]
macro_rules! tr_str {
    ($key:literal $(,)?) => {{
        const SENTENCE: $crate::words::Sentence = $crate::words::sentence($key, None, 0, false);
        $crate::words::plain(SENTENCE)
    }};
    ($key:literal ; $sense:literal $(,)?) => {{
        const SENTENCE: $crate::words::Sentence = $crate::words::sentence($key, Some($sense), 0, false);
        $crate::words::plain(SENTENCE)
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __tr {
    ($key:tt [$($put:tt)*] [$($count:tt)*] count = $value:expr, $($rest:tt)+) => {
        $crate::__tr!($key [$($put)* (Count(($value) as i64))] [$($count)* 1] $($rest)+)
    };
    ($key:tt [$($put:tt)*] [$($count:tt)*] count = $value:expr $(,)?) => { $crate::__tr!(@done $key [$($put)* (Count(($value) as i64))] [$($count)* 1]) };
    ($key:tt [$($put:tt)*] [$($count:tt)*] $value:expr, $($rest:tt)+) => { $crate::__tr!($key [$($put)* (Text(&$value))] [$($count)*] $($rest)+) };
    ($key:tt [$($put:tt)*] [$($count:tt)*] $value:expr $(,)?) => { $crate::__tr!(@done $key [$($put)* (Text(&$value))] [$($count)*]) };
    (@count) => { false };
    (@count 1) => { true };
    (@done ($key:expr, $sense:expr) [$(($($put:tt)+))+] [$($count:tt)*]) => {{
        const SENTENCE: $crate::words::Sentence = $crate::words::sentence($key, $sense, [$(stringify!($($put)+)),+].len(), $crate::__tr!(@count $($count)*));
        $crate::words::said(SENTENCE, &[$($crate::words::Put::$($put)+),+])
    }};
}

#[doc(hidden)]
pub fn plain(sentence: Sentence) -> &'static str { at(Viewer::current().language, sentence.usual) }

#[doc(hidden)]
pub fn said(sentence: Sentence, values: &[Put]) -> String {
    let language = Viewer::current().language;
    let count = values.iter().find_map(|value| match value { Put::Count(number) => Some(*number), _ => None });
    let place = match count.and_then(|count| language.form(count)) { Some("one") => sentence.one, Some(_) => sentence.few, None => sentence.usual };
    fill(at(language, place), values)
}

fn at(language: Language, place: u16) -> &'static str {
    let table = TABLES[language as usize];
    let at = place as usize * 4;
    let place = u32::from_le_bytes(table[at..at + 4].try_into().unwrap());
    let from = HASHES.len() * 4 + (place >> 12) as usize;
    // build.rs wrote whole letters. A place that weren't one would be a fault there, and never the viewer's.
    std::str::from_utf8(&table[from..from + (place & 0xfff) as usize]).unwrap_or_default()
}

/// Puts the values where "%@" and "%lld" are, or "%2$@" for the second one. "%%" is a percent sign.
#[doc(hidden)]
pub fn fill(pattern: &str, values: &[Put]) -> String {
    let (mut text, mut next, mut rest) = (String::with_capacity(pattern.len() + 16 * values.len()), 0, pattern);
    while let Some(mark) = rest.find('%') {
        text.push_str(&rest[..mark]);
        rest = &rest[mark + 1..];
        if let Some(after) = rest.strip_prefix('%') { text.push('%'); rest = after; continue }
        let mut place = next;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if let Ok(number) = rest[..digits].parse::<usize>() && rest[digits..].starts_with('$') {
            place = number.wrapping_sub(1);
            rest = &rest[digits + 1..];
        }
        let Some(after) = rest.strip_prefix('@').or_else(|| rest.strip_prefix("lld")) else { text.push('%'); continue };
        rest = after;
        // Writing into a text can't fail, and a value that says it did is left as far as it came.
        match values.get(place) {
            Some(Put::Text(value)) => { let _ = write!(text, "{value}"); }
            Some(Put::Count(number)) => { let _ = write!(text, "{number}"); }
            None => {}
        }
        next = place.wrapping_add(1);
    }
    text.push_str(rest);
    text
}

/// A text that isn't known before the app runs, such as a genre from an add-on or an error of the engine. Those that `scripts/words.py` lists
/// under `KNOWN` are translated, and all others stay as they are.
pub fn tr_known(text: &str) -> String {
    if text.is_empty() { return String::new() }
    // The list has better words for a few errors of the engine, and an add-on's genres stay as it wrote them.
    if let Some(found) = AppLanguage::find(text) { return found.to_owned() }
    if AppLanguage::is_english() { return text.to_owned() }
    // Some write "Science fiction", others "Science Fiction".
    AppLanguage::find(&capitalized(text)).unwrap_or(text).to_owned()
}

/// Every word with a large letter at its beginning and small ones behind it.
pub fn capitalized(text: &str) -> String {
    let (mut result, mut is_inside) = (String::with_capacity(text.len()), false);
    for letter in text.chars() {
        if !letter.is_alphabetic() { is_inside = is_inside && matches!(letter, '\'' | '’'); result.push(letter); continue }
        if is_inside { result.extend(letter.to_lowercase()) } else { result.extend(letter.to_uppercase()) }
        is_inside = true;
    }
    result
}

/// The languages that PPlay has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Language { English, Spanish, Portuguese, French, German, Italian, Russian, Turkish, Japanese, Korean, Chinese }

impl Language {
    pub const ALL: [Language; 11] = [Language::English, Language::Spanish, Language::Portuguese, Language::French, Language::German, Language::Italian,
                                     Language::Russian, Language::Turkish, Language::Japanese, Language::Korean, Language::Chinese];

    pub const fn code(self) -> &'static str { ["en", "es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"][self as usize] }

    /// The one that fits what a system or a viewer calls it, such as "de-AT" or "zh-Hans-SG".
    pub fn from_code(code: &str) -> Option<Language> {
        let mut parts = code.split(['-', '_']);
        let first = parts.next()?.to_ascii_lowercase();
        // Who reads the traditional letters is better off with their next language.
        if first == "zh"
            && !code.to_ascii_lowercase().contains("hans")
            && parts.any(|part| ["hant", "tw", "hk", "mo"].contains(&part.to_ascii_lowercase().as_str()))
        {
            return None;
        }
        Language::ALL.into_iter().find(|language| language.code().split('-').next() == Some(&first))
    }

    /// The form that a language has for a number, by the names that Unicode gives them. `None` is the usual one, "2 seasons".
    pub fn form(self, number: i64) -> Option<&'static str> {
        let number = number.unsigned_abs();
        match self {
            Language::Japanese | Language::Korean | Language::Chinese => None,
            Language::French | Language::Portuguese => (number < 2).then_some("one"),
            Language::Russian => match (number % 100, number % 10) {
                (11..=14, _) => None,
                (_, 1) => Some("one"),
                (_, 2..=4) => Some("few"),
                _ => None,
            },
            _ => (number == 1).then_some("one"),
        }
    }
}

/// Who sits in front of PPlay, as far as the system says: what they read, and how things are written where they are.
pub(crate) struct Viewer {
    pub language: Language,
    /// Two letters, such as "GB".
    pub region: String,
    /// `None` is as people there do it.
    pub uses_24_hours: Option<bool>,
    /// In the order the viewer likes them, such as "de-DE".
    pub languages: Vec<String>,
    pub formats: OnceLock<Formats>,
}

static VIEWER: Mutex<Option<&'static Viewer>> = Mutex::new(None);
/// Counts up when there is another viewer.
static ROUND: AtomicU32 = AtomicU32::new(1);
/// Nobody else may say who it is on this thread.
const ONLY_HERE: u32 = 0;
// Each thread remembers who it is, so a sentence takes no lock.
thread_local! { static KNOWN: Cell<Option<(u32, &'static Viewer)>> = const { Cell::new(None) }; }

impl Viewer {
    pub fn current() -> &'static Viewer {
        let round = ROUND.load(Acquire);
        if let Some((known, viewer)) = KNOWN.get() && (known == round || known == ONLY_HERE) { return viewer }
        let mut place = VIEWER.lock().unwrap();
        let viewer = *place.get_or_insert_with(|| {
            let languages = spoken_here();
            let region = languages.first().cloned().unwrap_or_default();
            Viewer::make(languages, &region, None)
        });
        KNOWN.set(Some((ROUND.load(Acquire), viewer)));
        viewer
    }

    fn make(languages: Vec<String>, region: &str, uses_24_hours: Option<bool>) -> &'static Viewer {
        let languages = chosen().unwrap_or(languages);
        let language = languages.iter().find_map(|code| Language::from_code(code)).unwrap_or(Language::English);
        // The viewer's own place for a language that is theirs, and for English, because that is how dates and numbers were always written.
        let is_theirs = language == Language::English || languages.first().and_then(|first| Language::from_code(first)) == Some(language);
        let region = is_theirs.then(|| place_of(region)).flatten().unwrap_or_default();
        Box::leak(Box::new(Viewer { language, region, uses_24_hours, languages, formats: OnceLock::new() }))
    }
}

/// "GB" from "en-GB" or "GB".
fn place_of(region: &str) -> Option<String> {
    region
        .split(['-', '_'])
        .rev()
        .find(|part| {
            part.len() == 2 && (part.bytes().all(|byte| byte.is_ascii_uppercase())) || part.len() == 3 && part.bytes().all(|byte| byte.is_ascii_digit())
        })
        .map(str::to_owned)
}

/// What the viewer chose for PPlay alone. "-AppleLanguages (de)" on the command line does it too, as for the Swift app.
fn chosen() -> Option<Vec<String>> {
    let list: Vec<String> = match crate::signal::untracked(|| Settings::get(AppLanguage::KEY))? {
        Value::List(list) => list
            .into_iter()
            .filter_map(|value| match value {
                Value::Text(text) => Some(text),
                _ => None,
            })
            .collect(),
        Value::Text(text) => {
            text.trim_matches(['(', ')', ' ']).split(',').map(|code| code.trim_matches([' ', '"']).to_owned()).filter(|code| !code.is_empty()).collect()
        }
        _ => return None,
    };
    (!list.is_empty()).then_some(list)
}

/// Before the window says it, and where there is none.
fn spoken_here() -> Vec<String> {
    let said = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|name| std::env::var(name).ok().filter(|said| !said.is_empty())).unwrap_or_default();
    let said = said.split(['.', '@']).next().unwrap_or_default().replace('_', "-");
    vec![if said.is_empty() || said == "C" || said == "POSIX" { "en-US".to_owned() } else { said }]
}

/// The language that the app is shown in. It is picked from those that PPlay has, in the viewer's order, or as they chose it for PPlay alone.
pub struct AppLanguage;

impl AppLanguage {
    /// Under this in the settings is a list with the language that the viewer chose for PPlay alone. It counts from the next start on.
    pub const KEY: &'static str = "AppleLanguages";

    pub fn current() -> Language { Viewer::current().language }
    /// "de" or "pt-BR".
    pub fn code() -> &'static str { AppLanguage::current().code() }
    pub fn is_english() -> bool { AppLanguage::current() == Language::English }

    /// What people who speak it call it: "Deutsch".
    pub fn name() -> String { crate::dates::own_language_name(AppLanguage::code()).map_or_else(|| AppLanguage::code().to_owned(), |name| name.as_heading()) }

    /// What the system says, once the window knows it: the languages in the viewer's order, where they are ("en-GB"), and whether they count the
    /// hours to 24. Before the first view is built, because nothing that is already there is written again.
    pub fn from_system(languages: &[String], region: &str, uses_24_hours: bool) {
        // The one before stays in memory, a few hundred bytes, because others may still read it.
        let viewer = Viewer::make(languages.to_vec(), region, Some(uses_24_hours));
        let mut place = VIEWER.lock().unwrap();
        *place = Some(viewer);
        ROUND.fetch_add(1, AcqRel);
    }

    /// Another language for this thread alone, such as "de", "en-GB" or "pt-BR". For tests, which run side by side.
    pub fn set(code: &str) {
        let language = Language::from_code(code).unwrap_or(Language::English);
        let region = if code == language.code() { String::new() } else { place_of(code).unwrap_or_default() };
        let viewer = Viewer { language, region, uses_24_hours: None, languages: vec![code.to_owned()], formats: OnceLock::new() };
        KNOWN.set(Some((ONLY_HERE, Box::leak(Box::new(viewer)))));
    }

    /// As [`AppLanguage::from_system`], for this thread alone.
    pub fn set_viewer(languages: &[&str], region: &str, uses_24_hours: Option<bool>) {
        KNOWN.set(Some((ONLY_HERE, Viewer::make(languages.iter().map(|code| code.to_string()).collect(), region, uses_24_hours))));
    }

    /// The viewer's languages in their order, also those that PPlay hasn't: what `Locale.preferredLanguages` is.
    pub fn preferred() -> &'static [String] { &Viewer::current().languages }

    /// Where the viewer is, such as "GB". Empty if nobody can say.
    pub fn region() -> &'static str { &Viewer::current().region }

    /// A sentence of the list in the viewer's language, by its key. `None` when the list of sentences doesn't have it.
    pub fn find(key: &str) -> Option<&'static str> { place(hash(BEGIN, key.as_bytes())).map(|place| at(AppLanguage::current(), place)) }

    pub fn form(number: i64) -> Option<&'static str> { AppLanguage::current().form(number) }
}

/// Names inside of sentences and at the top of things.
pub trait InWords {
    /// A name inside a sentence. English writes it small there, and most others begin it so. German keeps its capitals, and so do short forms such as
    /// "TV" everywhere.
    fn in_sentence(&self) -> String;
    /// After a comma: "42% of 14 GB, 6 min left" begins with a word in some languages, as with "noch 6 Min.".
    fn after_comma(&self) -> String;
    /// On its own or at the top of something. Many languages write months and weekdays small.
    fn as_heading(&self) -> String;
}

impl InWords for str {
    fn in_sentence(&self) -> String {
        let language = AppLanguage::current();
        if language == Language::English { return self.to_lowercase() }
        if language == Language::German || self.chars().nth(1).is_some_and(char::is_uppercase) { return self.to_owned() }
        begun_small(self, language)
    }

    fn after_comma(&self) -> String {
        let language = AppLanguage::current();
        if language == Language::English { self.to_owned() } else { begun_small(self, language) }
    }

    fn as_heading(&self) -> String {
        let mut letters = self.chars();
        let Some(first) = letters.next() else { return String::new() };
        let mut text = String::with_capacity(self.len() + 1);
        if first == 'i' && AppLanguage::current() == Language::Turkish { text.push('İ') } else { text.extend(first.to_uppercase()) }
        text.push_str(letters.as_str());
        text
    }
}

fn begun_small(text: &str, language: Language) -> String {
    let mut letters = text.chars();
    let Some(first) = letters.next() else { return String::new() };
    let mut small = String::with_capacity(text.len() + 1);
    match (first, language) {
        ('I', Language::Turkish) => small.push('ı'),
        ('İ', Language::Turkish) => small.push('i'),
        _ => small.extend(first.to_lowercase()),
    }
    small.push_str(letters.as_str());
    small
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_where_the_sentence_wants_them() {
        let text = |values: &[&str], pattern: &str| fill(pattern, &values.iter().map(|value| Put::Text(value)).collect::<Vec<_>>());
        assert_eq!(text(&["100% %@"], "Because you watched %@"), "Because you watched 100% %@");
        assert_eq!(text(&["2026", "3"], "Made in %@, 5%% of %@"), "Made in 2026, 5% of 3");
        assert_eq!(text(&["Dune", "HBO"], "%2$@の%1$@"), "HBOのDune");
        assert_eq!(text(&["5", "8 GB"], "%@ %% von %@"), "5 % von 8 GB");
        assert_eq!(text(&["1"], "%@, %@, %9$@, 7% x, %"), "1, , , 7% x, %");
    }

    #[test]
    fn languages_count_in_their_own_way() {
        let form = |number, code: &str| Language::from_code(code).unwrap().form(number);
        assert_eq!((form(0, "fr"), form(0, "de"), form(1, "ja"), form(1, "pt-BR"), form(1, "tr")), (Some("one"), None, None, Some("one"), Some("one")));
        AppLanguage::set("ru");
        for (number, expected) in
            [(1, "1 сезон"), (2, "2 сезона"), (4, "4 сезона"), (5, "5 сезонов"), (11, "11 сезонов"), (21, "21 сезон"), (112, "112 сезонов")]
        {
            assert_eq!(tr!("%lld seasons", count = number), expected)
        }
    }

    #[test]
    fn the_app_has_its_list() {
        AppLanguage::set("en");
        assert_eq!((tr!("%lld seasons", count = 1), tr!("%lld seasons", count = 2usize)), ("1 season".into(), "2 seasons".into()));
        assert_eq!(tr!("%lld episodes are missing", count = 1), "One episode is missing");
        assert_eq!((tr!("Try again"), tr_str!("Try again")), ("Try again".into(), "Try again"));
        assert_eq!((tr_known("Something new"), tr_known(""), tr_known("science fiction")), ("Something new".into(), String::new(), "science fiction".into()));
        assert_eq!(tr_known("This torrent is damaged."), "This source is damaged.");
        assert_eq!(tr!("%@ left"; "side", 20), "20 left");
        assert_eq!(tr!("%@ and %lld others", "Dune", count = 1), "Dune and 1 other");
        AppLanguage::set("de");
        assert_eq!(
            (tr!("Try again"), tr!("%@ left"; "side", 20), tr!("Watched"; "single")),
            ("Erneut versuchen".into(), "20 links".into(), AppLanguage::find("Watched#single").unwrap().to_owned())
        );
        assert_eq!(
            (tr_known("science fiction"), tr_known("Science fiction"), tr_known("Nonsense")),
            (tr!("Science Fiction"), tr!("Science Fiction"), "Nonsense".into())
        );
        assert_eq!(tr!("%@, %@", "a", 1.5), "a, 1.5");
    }

    #[test]
    fn every_language_has_every_sentence() {
        for language in Language::ALL {
            AppLanguage::set(language.code());
            assert_eq!(AppLanguage::code(), language.code());
            assert_eq!(tr!("Settings") == "Settings", language == Language::English);
            assert!(AppLanguage::find("%lld seasons").unwrap().contains("%lld"));
            for place in 0..HASHES.len() as u16 { assert!(!at(language, place).is_empty()) }
        }
    }

    #[test]
    fn the_language_is_the_first_that_fits() {
        let of = |languages: &[&str], region: &str| { AppLanguage::set_viewer(languages, region, None); (AppLanguage::code(), AppLanguage::region()) };
        assert_eq!(of(&["sv-SE", "de-AT", "en-US"], "SE"), ("de", ""));
        assert_eq!(of(&["de-AT", "en-US"], "de-AT"), ("de", "AT"));
        assert_eq!(of(&["en-US", "de-DE"], "en-GB"), ("en", "GB"));
        assert_eq!(of(&["sv-SE"], "sv-SE"), ("en", "SE"), "in English dates stay as they are where the viewer is");
        assert_eq!(of(&["zh-Hant-TW", "ja-JP"], "TW"), ("ja", ""));
        assert_eq!(of(&["zh-CN"], "CN"), ("zh-Hans", "CN"));
        assert_eq!(of(&["zh-Hans-HK"], "HK"), ("zh-Hans", "HK"));
        assert_eq!(of(&["pt-PT"], "PT"), ("pt-BR", "PT"));
        assert_eq!(of(&[], ""), ("en", ""));
        assert_eq!(AppLanguage::preferred(), [""; 0]);
    }

    #[test]
    fn the_viewer_can_choose_another_language_for_this_app() {
        Settings::alone();
        Settings::with_arguments(&["-AppleLanguages".into(), "(fr)".into()]);
        AppLanguage::set_viewer(&["de-DE"], "DE", None);
        assert_eq!(AppLanguage::code(), "fr");
        Settings::alone();
        Settings::set(AppLanguage::KEY, vec!["it".to_owned()]);
        AppLanguage::set_viewer(&["de-DE"], "DE", None);
        assert_eq!(AppLanguage::code(), "it");
    }

    #[test]
    fn names_fit_into_sentences() {
        let of = |language: &str, text: &str| { AppLanguage::set(language); [text.in_sentence(), text.after_comma(), text.as_heading()] };
        assert_eq!(of("en", "Popular Films"), ["popular films", "Popular Films", "Popular Films"]);
        assert_eq!(of("de", "Beliebte Filme"), ["Beliebte Filme", "beliebte Filme", "Beliebte Filme"]);
        assert_eq!(of("fr", "Films populaires"), ["films populaires", "films populaires", "Films populaires"]);
        assert_eq!(of("fr", "TV"), ["TV", "tV", "TV"]);
        assert_eq!(of("tr", "ilk")[2], "İlk");
        assert_eq!(of("tr", "Işık")[0], "ışık");
        assert_eq!(of("ru", "январь")[2], "Январь");
        assert_eq!(of("it", ""), ["", "", ""]);
        assert_eq!(capitalized("the children's sci-fi OF"), "The Children's Sci-Fi Of");
    }
}
