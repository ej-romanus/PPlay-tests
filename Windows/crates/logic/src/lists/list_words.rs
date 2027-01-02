//! What someone types who looks for a list, and how well a list's name fits it.

use super::TitleList;
use crate::core::{Url, address};
use crate::letterboxd::FilmName;
use unicode_normalization::char::is_combining_mark;

pub struct ListWords;

/// Sites that people have lists on, as they are typed.
const SITES: &[&str] = &["letterboxd", "letterbox", "imdb", "trakt", "metacritic", "mdblist", "tspdt", "rotten tomatoes", "sight and sound"];
/// "List" in the languages that PPlay has. "Liste" is one in German and several in Italian, and counts as one.
const ONE: &[&str] = &["list", "lista", "liste", "listesi", "список"];
const MANY: &[&str] = &["lists", "listas", "listes", "listen", "listeleri", "списки"];
/// Languages without gaps between their words.
const INSIDE: &[&str] = &["リスト", "一覧", "목록", "리스트", "片单", "榜单"];
const RANKS: &[&str] = &["top", "best", "greatest", "ranked", "must"];
/// Say that a list is meant, or what is in it, and are seldom in its name.
const FILLERS: &[&str] = &["the", "a", "an", "of", "about", "with", "for", "on", "from", "by", "in", "all", "show", "me", "find", "public", "list", "lists"];
const KINDS: &[&str] = &["film", "films", "movie", "movies", "series", "show", "shows", "tv"];
const SMALL: &[&str] = &["the", "a", "an", "list", "lists"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListFit { None, Words, Beginning, Whole }

#[derive(Clone, Debug, PartialEq)]
pub enum LinkedTo {
    List(TitleList),
    /// One of a site that lets nobody read its lists.
    Closed(&'static str),
}

impl ListWords {
    /// Its words without capitals, accents and signs.
    pub fn plain(text: &str) -> Vec<String> {
        let text: String = text.chars().filter(|letter| !['\'', '’'].contains(letter)).collect();
        text.split(|letter: char| !letter.is_alphanumeric() && !is_combining_mark(letter)).filter(|word| !word.is_empty()).map(FilmName::plain).collect()
    }

    /// These words can hardly be a film's name: they have a site in them, "top 100", "lists", or "list" beside what one can describe.
    /// - `year`: this one.
    /// - `is_wished`: whether the words describe films without naming one, which is `Wished`.
    pub fn asks(text: &str, year: i64, is_wished: impl Fn(&str, i64) -> bool) -> bool {
        let words = ListWords::plain(text);
        let all = format!(" {} ", words.join(" "));
        if SITES.iter().any(|site| all.contains(&format!(" {site} "))) { return true }
        if let Some(top) = words.iter().position(|word| word == "top" || word == "топ")
            && words.get(top + 1).and_then(|word| word.parse::<i64>().ok()).is_some_and(|number| (10..=5000).contains(&number)) { return true }
        let has_inside = INSIDE.iter().any(|part| all.contains(part));
        if words.len() <= 1 && !has_inside { return false }
        if has_inside || words.iter().any(|word| MANY.contains(&word.as_str())) { return true }
        let Some(place) = words.iter().position(|word| ONE.contains(&word.as_str())) else { return false };
        if words.get(place + 1).is_some_and(|word| ["of", "about", "with"].contains(&word.as_str())) && words.len() > place + 2 { return true }
        let rest: Vec<&str> = words.iter().map(String::as_str).filter(|word| !ONE.contains(word) && !FILLERS.contains(word)).collect();
        if rest.is_empty() { return false }
        rest.iter().any(|word| RANKS.contains(word) || word.parse::<i64>().is_ok()) || is_wished(&rest.join(" "), year)
    }

    pub fn has_letterboxd(text: &str) -> bool { ListWords::plain(text).iter().any(|word| word == "letterboxd" || word == "letterbox") }

    /// What to ask for: the words as they are, and if nobody has a list called that, without those that only say that one is wanted.
    pub fn questions(text: &str) -> Vec<String> {
        fn without<'a>(words: &[(&'a str, String)], others: &[&[&str]]) -> Vec<(&'a str, String)> {
            words.iter().filter(|word| !others.iter().any(|some| some.contains(&word.1.as_str()))).cloned().collect()
        }
        fn joined(words: &[(&str, String)]) -> String { words.iter().map(|word| word.0).collect::<Vec<_>>().join(" ") }
        let words: Vec<(&str, String)> = text.split_whitespace().map(|word| (word, FilmName::plain(word))).collect();
        let first = joined(&words);
        let mut rest = without(&words, &[FILLERS, ONE, MANY]);
        // Whose top 250 it is matters. For everything else a list only seldom has the site in its name.
        let is_ranked = rest.iter().any(|word| RANKS.contains(&word.1.as_str()));
        let bare = without(&rest, &[SITES, KINDS]);
        if !is_ranked && !bare.is_empty() { rest = bare }
        let second = joined(&rest);
        if second.is_empty() || second.to_lowercase() == first.to_lowercase() { vec![first] } else { vec![first, second] }
    }

    /// Looks for lists by what they are about, on Letterboxd's own page.
    pub fn letterboxd_search(text: &str) -> Option<Url> {
        let words: Vec<String> = text.split_whitespace().filter(|word| {
            let plain = FilmName::plain(word);
            !ONE.contains(&plain.as_str()) && !MANY.contains(&plain.as_str()) && !ListWords::has_letterboxd(word)
        }).map(written).collect();
        if words.is_empty() { return address("https://letterboxd.com/lists/") }
        address(&format!("https://letterboxd.com/search/lists/{}/", words.join("+")))
    }

    // Names

    /// "Movies" and "the" make no difference: "imdb top 250" is all of "IMDb Top 250 Movies". Nor does what only says that a list is wanted.
    pub fn fit(name: &str, typed: &str) -> ListFit {
        fn without<'a>(words: &[&'a str], others: &[&[&str]]) -> Option<Vec<&'a str>> {
            let rest: Vec<&str> = words.iter().copied().filter(|word| !others.iter().any(|some| some.contains(word))).collect();
            (!rest.is_empty()).then_some(rest)
        }
        fn meant<'a>(words: &[&'a str]) -> Vec<&'a str> { without(words, &[SMALL, KINDS]).or_else(|| without(words, &[SMALL])).unwrap_or_else(|| words.to_vec()) }
        let (name, typed) = (ListWords::plain(name), ListWords::plain(typed));
        let (name, words): (Vec<&str>, Vec<&str>) = (name.iter().map(String::as_str).collect(), typed.iter().map(String::as_str).collect());
        let name = meant(&name);
        let fit = |typed: Vec<&str>| {
            let Some((last, others)) = typed.split_last() else { return ListFit::None };
            if name == typed { return ListFit::Whole }
            if name.starts_with(others) && name.get(others.len()).is_some_and(|word| word.starts_with(last)) { return ListFit::Beginning }
            if typed.iter().all(|word| name.iter().any(|one| one.starts_with(word))) { ListFit::Words } else { ListFit::None }
        };
        fit(meant(&words)).max(fit(meant(&without(&words, &[FILLERS]).unwrap_or(words))))
    }

    // Addresses

    /// The list that an address leads to, with or without "https://".
    pub fn linked(text: &str) -> Option<LinkedTo> {
        let address = if text.to_lowercase().starts_with("http") { Url::parse(text) } else { Url::parse(&format!("https://{text}")) }.ok()?;
        if !["http", "https"].contains(&address.scheme()) { return None }
        let host = address.host_str()?.to_lowercase();
        let host = host.strip_prefix("www.").or_else(|| host.strip_prefix("m.")).unwrap_or(&host);
        let parts: Vec<String> = address.path().split('/').filter(|part| !part.is_empty()).map(str::to_lowercase).collect();
        match host {
            "mdblist.com" if parts.len() >= 3 && parts[0] == "lists" && parts[1..=2].iter().all(|part| is_slug(part)) => {
                Some(LinkedTo::List(TitleList::of(&parts[1], &parts[2])))
            }
            "letterboxd.com" if parts.len() >= 3 && parts[1] == "list" => Some(LinkedTo::Closed("Letterboxd")),
            "imdb.com" => {
                // Also "imdb.com/de/list/ls012345678/".
                let has_language = parts.first().is_some_and(|part| part.chars().count() == 2 || part.contains('-'));
                let parts = &parts[usize::from(has_language)..];
                (parts.len() >= 2 && ["list", "chart"].contains(&parts[0].as_str())).then_some(LinkedTo::Closed("IMDb"))
            }
            _ => None,
        }
    }
}

fn is_slug(part: &str) -> bool {
    let is_plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-';
    (1..=255).contains(&part.len()) && is_plain(part.as_bytes()[0]) && part.bytes().all(|byte| is_plain(byte) || byte == b'.')
}

/// As a part of an address: only letters, digits, - and _ stay as they are.
pub(crate) fn written(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' { written.push(byte as char) } else { written.push_str(&format!("%{byte:02X}")) }
    }
    written
}
