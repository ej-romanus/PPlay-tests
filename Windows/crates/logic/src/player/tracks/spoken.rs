//! Languages. Files and add-ons write them in many ways, so everything goes by one short code.

use std::sync::LazyLock;

use pplay_base::dates::{language_code, language_name, languages_in, own_language_name};
use pplay_base::words::{AppLanguage, Language};
use rustc_hash::FxHashMap;
use unicode_normalization::char::is_combining_mark;

use crate::languages::standard_compare;
use crate::player::pattern::Pattern;

pub struct Spoken;

/// The name of a kind, and the words that tell it.
type Kinds = Vec<(&'static str, Pattern)>;

/// Those that films and subtitles are commonly in.
const FILMED: [&str; 48] = [
    "ar", "bg", "bn", "bs", "ca", "cs", "da", "de", "el", "en", "es", "et", "fa", "fi", "fr", "he", "hi", "hr", "hu", "id", "is", "it", "ja", "ko", "lt", "lv",
    "mk", "ml", "ms", "nl", "no", "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv", "ta", "te", "th", "tr", "uk", "ur", "vi", "zh",
];

/// Older codes that MKVs still use, a few that only OpenSubtitles has, and those that say nothing.
fn other(code: &str) -> Option<&'static str> {
    Some(match code {
        "alb" => "sq", "arm" => "hy", "baq" => "eu", "bur" => "my", "chi" => "zh", "cze" => "cs", "dut" => "nl", "fre" => "fr", "geo" => "ka", "ger" => "de",
        "gre" => "el", "ice" => "is", "iw" => "he", "mac" => "mk", "mao" => "mi", "may" => "ms", "per" => "fa", "rum" => "ro", "slo" => "sk", "tib" => "bo",
        "wel" => "cy", "in" => "id",
        "cmn" | "yue" => "zh",
        "nb" | "nn" | "nob" | "nno" => "no",
        "pob" | "pb" => "pt",
        "spl" | "spn" | "ea" => "es",
        "zht" | "zhe" | "ze" => "zh",
        "scc" | "mne" => "sr",
        "scr" => "hr",
        "jap" | "jp" => "ja",
        "und" | "unk" | "mis" | "mul" | "zxx" | "qaa" | "" => "",
        _ => return None,
    })
}

/// Short ones that are no other word, too.
fn short(word: &str) -> Option<&'static str> {
    Some(match word { "eng" => "en", "jpn" | "jap" => "ja", "rus" => "ru", "日本語" => "ja", "русский" => "ru", _ => return None })
}

/// The first that fits counts.
static VARIANTS: LazyLock<[(&str, Kinds); 4]> = LazyLock::new(|| {
    let kinds = |all: &[(&'static str, &str)]| all.iter().map(|(name, words)| (*name, Pattern::new(words))).collect::<Kinds>();
    [
        ("pt", kinds(&[("br", r"\bbr\b|bra[sz]il|\bpob\b|\bpb\b"), ("pt", r"pt[-_]pt|portugal|europ|iberian")])),
        ("es", kinds(&[("419", r"\b419\b|latin|latam|m[eé]xic|\bspl\b|\bes[-_](mx|ar|co|cl|pe|ve|us)\b"),
                       ("es", r"es[-_]es|spain|espa[nñ]a\b|castil|castel|europ|\bspn\b")])),
        ("fr", kinds(&[("ca", r"\bvfq\b|qu[eé]b|canad|\bfr[-_]ca\b"), ("fr", r"\bvff\b|fr[-_]fr|france|europ|parisi")])),
        ("zh", kinds(&[("yue", r"canton|\byue\b|粤|粵"), ("hant", r"\bhant\b|tradi|\bzh[-_](tw|hk)\b|taiwan|hong kong|\bzht\b|\bcht\b|繁"),
                       ("hans", r"\bhans\b|simpl|\bzh[-_](cn|sg)\b|\bchs\b|简|簡"), ("cmn", r"mandarin|\bcmn\b|国语|國語")])),
    ]
});

/// By their English names, and what those who speak them call them.
static NAMES: LazyLock<FxHashMap<String, String>> = LazyLock::new(|| {
    let mut names: FxHashMap<String, String> =
        [("castilian", "es"), ("flemish", "nl"), ("mandarin", "zh"), ("farsi", "fa"), ("brazilian", "pt")]
            .map(|(name, code)| (name.to_owned(), code.to_owned())).into_iter().collect();
    for (code, name) in languages_in(Language::English).filter(|(code, _)| code.len() == 2) {
        names.insert(name.to_lowercase(), other(code).unwrap_or(code).to_owned());
    }
    for code in FILMED {
        let Some(own) = own_language_name(code).map(|name| name.to_lowercase()) else { continue };
        // "Tiếng Việt" is "the language Việt".
        for name in [own.as_str(), own.split(' ').rfind(|word| !word.is_empty()).unwrap_or(&own)] {
            if !names.contains_key(name) { names.insert(name.to_owned(), code.to_owned()); }
        }
    }
    names
});

/// An accent can be a letter of its own.
fn is_letter(letter: char) -> bool { letter.is_alphabetic() || is_combining_mark(letter) }

fn words(text: &str) -> impl Iterator<Item = &str> { text.split(|letter: char| !is_letter(letter)).filter(|word| !word.is_empty()) }

/// Whether it can be a name. Shorter ones are codes, except in letters that need fewer, as in "中文".
fn is_whole(word: &str) -> bool {
    let count = word.chars().filter(|letter| !is_combining_mark(*letter)).count();
    count > 3 || (count > 1 && word.chars().all(|letter| letter as u32 >= 0x370))
}

/// The first letter large, as Swift does it in every language.
fn begun_large(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

impl Spoken {
    /// "en" for "eng", "en-GB" and "English", "fr" for "Français". Empty if nobody can say.
    pub fn code(language: &str) -> String {
        let raw = language.trim().to_lowercase();
        let first = words(&raw).next().unwrap_or_default();
        if let Some(other) = other(&raw).or_else(|| other(first)) { return other.to_owned() }
        if is_whole(first) { return NAMES.get(first).or_else(|| NAMES.get(&raw)).cloned().unwrap_or_default() }
        language_code(first).unwrap_or_default()
    }

    /// The language that a track's title begins with, as in "English (SDH)", for files that say it nowhere else.
    pub fn code_in_title(title: &str) -> String {
        let title = title.to_lowercase();
        words(&title).find_map(|word| short(word).or_else(|| if is_whole(word) { NAMES.get(word).map(String::as_str) } else { None }))
            .unwrap_or_default().to_owned()
    }

    /// Which kind of a language it is, for those whose kinds many viewers don't take for each other: "br" for Portuguese from Brazil.
    /// - `language`: as `code` says it.
    /// - `text`: what a file or add-on calls the language, and the track's title.
    pub fn variant(language: &str, text: &str) -> Option<&'static str> {
        let (_, kinds) = VARIANTS.iter().find(|(known, _)| *known == language)?;
        kinds.iter().find(|(_, words)| words.is_in(text)).map(|(name, _)| *name)
    }

    /// The kind that is the viewer's own, as far as this device says where they are from.
    /// - `is_sound`: Chinese is told apart by how it is spoken there, and by how it is written otherwise.
    pub fn own_variant(language: &str, is_sound: bool) -> Option<&'static str> { Spoken::own_variant_among(language, is_sound, AppLanguage::preferred()) }

    pub fn own_variant_among(language: &str, is_sound: bool, wanted: &[impl AsRef<str>]) -> Option<&'static str> {
        if !["pt", "es", "fr", "zh"].contains(&language) { return None }
        let own = wanted.iter().map(AsRef::as_ref).find(|own| Spoken::code(own) == language)?;
        let mut parts = own.split(['-', '_']);
        let (spoken, mut script, mut place) = (parts.next().unwrap_or_default(), None, None);
        for part in parts {
            match part.len() { 4 if script.is_none() => script = Some(part), 2 | 3 if place.is_none() => place = Some(part.to_ascii_uppercase()), _ => {} }
        }
        let place = place.as_deref();
        match language {
            "zh" => {
                if is_sound { return Some(if matches!(place, Some("HK" | "MO")) { "yue" } else { "cmn" }) }
                // Without one in it, the place says which script it writes.
                let is_traditional = script.map_or_else(
                    || matches!(place, Some("TW" | "HK" | "MO")) || spoken.eq_ignore_ascii_case("yue") && place != Some("CN"),
                    |script| script.eq_ignore_ascii_case("hant"),
                );
                Some(if is_traditional { "hant" } else { "hans" })
            }
            "es" => place.map(|place| if place == "ES" { "es" } else { "419" }),
            "fr" => place.map(|place| if place == "CA" { "ca" } else { "fr" }),
            "pt" => place.map(|place| if place == "BR" { "br" } else { "pt" }),
            _ => None,
        }
    }

    /// In the viewer's own language, and `None` if nobody can say.
    pub fn name(code: &str) -> Option<String> { if code.is_empty() { None } else { language_name(code).map(begun_large) } }

    /// The same, but Cantonese has a name of its own. It counts as Chinese, and a film can have both.
    pub fn name_of(code: &str, variant: Option<&str>) -> Option<String> { Spoken::name(if code == "zh" && variant == Some("yue") { "yue" } else { code }) }

    /// What this device is set to.
    pub fn own() -> String { AppLanguage::preferred().iter().map(|code| Spoken::code(code)).find(|code| !code.is_empty()).unwrap_or_else(|| "en".into()) }

    /// What this device is set to, in the viewer's order.
    pub fn mine() -> Vec<String> { AppLanguage::preferred().iter().map(|code| Spoken::code(code)).collect() }

    /// To choose from: what this device is set to first, then the rest by name.
    pub fn choices() -> Vec<String> {
        let mut first: Vec<String> = Vec::new();
        for code in Spoken::mine() { if !code.is_empty() && !first.contains(&code) { first.push(code) } }
        let mut rest: Vec<(String, &str)> =
            FILMED.into_iter().filter(|code| !first.iter().any(|one| one == code)).map(|code| (Spoken::name(code).unwrap_or_else(|| code.to_owned()), code))
                .collect();
        rest.sort_by(|one, other| standard_compare(&one.0, &other.0));
        first.extend(rest.into_iter().map(|(_, code)| code.to_owned()));
        first
    }
}
