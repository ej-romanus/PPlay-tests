//! What was typed: a name, maybe with a year or an episode behind it.

use super::SearchName;
use crate::letterboxd::FilmName;
use pplay_base::{Calendar, Date};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, PartialEq)]
pub struct SearchWords {
    pub text: String,
    pub name: SearchName,
    /// Without the year or the episode. `None` where there is neither.
    pub rest: Option<SearchName>,
    /// The same as it was typed.
    pub rest_text: Option<String>,
    pub year: Option<i64>,
    pub is_episode: bool,
}

const SEASONS: [&str; 15] =
    ["season", "episode", "staffel", "folge", "temporada", "episodio", "capitulo", "saison", "stagione", "puntata", "сезон", "серия", "эпизод", "sezon", "bolum"];

impl SearchWords {
    pub fn new(text: &str) -> SearchWords { SearchWords::at(text, SearchWords::this_year()) }

    pub fn this_year() -> i64 { Calendar::viewers().parts(Date::now()).year }

    /// - `now`: this year. The next one is the last that a film can be from.
    pub fn at(text: &str, now: i64) -> SearchWords {
        let mut words: Vec<&str> = text.split_whitespace().collect();
        let count = words.len();
        drop_episode(&mut words);
        let is_episode = words.len() < count;
        let year = words.last().filter(|_| words.len() > 1).and_then(|last| year(last, now));
        if year.is_some() { words.pop(); }
        let rest_text = (is_episode || year.is_some()).then(|| words.join(" "));
        SearchWords { name: SearchName::new(text), rest: rest_text.as_deref().map(SearchName::new), rest_text, year, is_episode, text: text.to_owned() }
    }
}

/// "2021" and "(2021)".
fn year(word: &str, now: i64) -> Option<i64> {
    let digits = word.trim_matches(|letter: char| !letter.is_alphanumeric() && !"+$<=>^`|~".contains(letter));
    if digits.len() != 4 { return None }
    digits.parse().ok().filter(|number| (1900..=now + 1).contains(number))
}

/// "s2 e5", "2x05", "season 3", "2. Staffel" and "シーズン2", but never the first word.
fn drop_episode(words: &mut Vec<&str>) {
    fn is_number(words: &[&str], at: usize) -> bool {
        at > 0 && words.get(at).is_some_and(|word| word.chars().count() < 5 && word.chars().all(|letter| letter.is_numeric() || letter == '.'))
    }
    let mut place = 1;
    while place < words.len() {
        // What was folded has its marks apart from their letters.
        let word: String = FilmName::plain(words[place]).nfc().collect();
        let is_season = SEASONS.contains(&word.as_str());
        if is_part(&word) {
            words.remove(place);
        } else if is_season && is_number(words, place + 1) {
            words.drain(place..=place + 1);
        } else if is_season && place > 1 && is_number(words, place - 1) {
            words.drain(place - 1..=place);
            place -= 1;
        } else { place += 1 }
    }
}

/// "s2", "s02e05", "e5", "2x05", "シーズン2", "시즌2", "第2季".
fn is_part(word: &str) -> bool {
    /// What comes after so many digits.
    fn digits(text: &str, most: usize) -> Option<&str> {
        let count = text.bytes().take_while(u8::is_ascii_digit).count();
        (1..=most).contains(&count).then(|| &text[count..])
    }
    if let Some(rest) = word.strip_prefix('s').and_then(|rest| digits(rest, 2)) {
        return rest.is_empty() || rest.strip_prefix('e').and_then(|rest| digits(rest, 4)) == Some("")
    }
    if let Some(rest) = word.strip_prefix('e') { return digits(rest, 4) == Some("") }
    if let Some(rest) = digits(word, 2).and_then(|rest| rest.strip_prefix('x')) { return digits(rest, 3) == Some("") }
    ["シーズン", "시즌", "第"].iter().find_map(|start| word.strip_prefix(start)).and_then(|rest| digits(rest, 4))
        .is_some_and(|rest| ["", "季", "話", "话", "集", "期", "화", "기"].contains(&rest))
}
