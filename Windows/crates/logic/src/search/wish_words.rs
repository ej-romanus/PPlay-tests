//! What one language calls the things a description is made of.

use crate::home::{HomePlan, Theme};
use pplay_base::AppLanguage;
use pplay_base::order::folded;
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// What one language calls the things a description is made of. English has rules of its own in `Findings`; the others are lists, in
/// wish_lists.rs, because their words change with each other and some languages put no gaps between them.
#[derive(Debug)]
pub struct WishWords {
    has_gaps: bool,
    /// By their first letter, the longest first.
    forms: FxHashMap<char, Vec<Form>>,
    likes: Vec<LikeForm>,
    /// What "^" stands for.
    endings: String,
}

/// One thing that was said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Said {
    /// "films", "Comedy", "Japan", "time", "before" and so on.
    pub meaning: &'static str,
    pub number: Option<i64>,
    pub is_sure: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Like {
    pub said: Vec<Said>,
    pub name: String,
}

#[derive(Clone, Debug)]
struct Form {
    /// "#" is a number and "*" the rest of a word.
    letters: Box<[char]>,
    /// Three at most.
    meanings: [Option<&'static str>; 3],
    is_sure: bool,
}

impl Form { fn meanings(&self) -> impl Iterator<Item = &'static str> { self.meanings.into_iter().flatten() } }

/// "~" is a kind, "@" a name: "~ como @" and "@ gibi ~".
#[derive(Clone, Debug)]
struct LikeForm {
    before: Vec<char>,
    between: Vec<char>,
    is_name_first: bool,
}

/// A word has at most so many letters where a list has "*".
const LONGEST_END: usize = 7;
/// Nobody describes anything with more.
const MOST_LETTERS: usize = 90;

impl WishWords {
    /// - `list`: a line for each meaning, "Comedy! = comedias, pelicula(s|) comica(s|)". "!" says that nobody means a name by it, "^" stands
    ///   for the usual endings, which the line `endings` has, and "&" joins two meanings.
    pub fn new(list: &'static str, has_gaps: bool) -> WishWords {
        WishWords::read_list(list, WishWords { has_gaps, forms: FxHashMap::default(), likes: Vec::new(), endings: String::new() })
    }

    /// The same language with more words. What both have means what the new one says.
    pub fn before(more: &'static str, other: &WishWords) -> WishWords {
        WishWords::read_list(more, WishWords { has_gaps: other.has_gaps, forms: other.forms.clone(), likes: other.likes.clone(), endings: other.endings.clone() })
    }

    fn read_list(list: &'static str, other: WishWords) -> WishWords {
        let WishWords { has_gaps, forms: others, mut likes, mut endings } = other;
        let mut forms: FxHashMap<char, Vec<Form>> = FxHashMap::default();
        let mut words = Vec::new();
        for line in list.lines() {
            let Some((said, written)) = line.split_once('=') else { continue };
            let (said, written) = (said.trim(), written.trim());
            if said == "endings" {
                endings = format!("({written})");
                continue;
            }
            let (said, is_sure) = said.strip_suffix('!').map_or((said, false), |said| (said, true));
            let mut all = said.split('&').map(str::trim);
            let meanings = [all.next(), all.next(), all.next()];
            debug_assert!(all.next().is_none() && !said.contains('!'), "{said}");
            for word in written.split(',').map(str::trim).filter(|word| !word.is_empty()) {
                words.clear();
                spell(Cow::Owned(word.replace('^', &endings)), &mut words);
                for word in &words {
                    if said == "like" {
                        likes.push(LikeForm::new(word, has_gaps));
                        continue;
                    }
                    let letters: Box<[char]> = WishWords::plain_keeping(word, has_gaps, "#*").chars().collect();
                    let Some(first) = letters.first() else { continue };
                    forms.entry(*first).or_default().push(Form { letters, meanings, is_sure });
                }
            }
        }
        for (first, others) in others { forms.entry(first).or_default().extend(others) }
        // Sorting keeps the order of those that are as long.
        for forms in forms.values_mut() {
            forms.sort_by_key(|form| std::cmp::Reverse(form.letters.len()));
            forms.shrink_to_fit();
        }
        likes.sort_by_key(|like| std::cmp::Reverse(like.between.len()));
        WishWords { has_gaps, forms, likes, endings }
    }

    pub(super) fn has_gaps(&self) -> bool { self.has_gaps }

    /// All that is in the list, for the tests.
    pub fn everything(&self) -> impl Iterator<Item = (String, Vec<&'static str>)> {
        self.forms.values().flatten().map(|form| (form.letters.iter().collect(), form.meanings().collect()))
    }

    /// Everything that a text says, or `None` when it has a word that isn't in the list.
    pub fn read(&self, text: &str) -> Option<Vec<Said>> {
        let letters: Vec<char> = WishWords::plain(text, self.has_gaps).chars().collect();
        if letters.is_empty() || letters.len() > MOST_LETTERS { None } else { self.read_letters(&letters) }
    }

    /// "Something like Heat", and the name in it.
    pub fn likeness(&self, text: &str) -> Option<Like> {
        let letters: Vec<char> = WishWords::plain(text, self.has_gaps).chars().collect();
        if letters.len() > MOST_LETTERS { return None }
        for form in &self.likes {
            for place in 0..letters.len() {
                if !letters[place..].starts_with(&form.between) { continue }
                let (first, second) = (&letters[..place], &letters[place + form.between.len()..]);
                let (name, kind) = if form.is_name_first { (first, second) } else { (second, first) };
                let Some(name) = name.strip_prefix(&form.before[..]) else { continue };
                if kind.is_empty() || name.iter().all(|letter| *letter == ' ') { continue }
                let Some(said) = self.read_letters(trimmed(kind)) else { continue };
                if said.iter().any(|one| one.meaning != "filler") && said.iter().all(|one| matches!(one.meaning, "films" | "series" | "something" | "filler")) {
                    return Some(Like { said, name: trimmed(name).iter().collect() });
                }
            }
        }
        None
    }

    // Reading

    /// The longest words first. Where those leave something over, shorter ones are tried.
    fn read_letters(&self, letters: &[char]) -> Option<Vec<Said>> {
        let (mut dead, mut said) = ([false; MOST_LETTERS], Vec::new());
        self.rest(letters, 0, &mut dead, &mut said).then_some(said)
    }

    /// What everything from here on says goes to the end of `said`. False when a word isn't in the list, and then `said` is as before.
    /// - `dead`: from these places on nothing makes sense.
    fn rest(&self, letters: &[char], start: usize, dead: &mut [bool; MOST_LETTERS], said: &mut Vec<Said>) -> bool {
        let Some(&first) = letters.get(start) else { return true };
        if dead[start] { return false }
        let had = said.len();
        let numbers = if first.is_ascii_digit() { self.forms.get(&'#') } else { None };
        for form in self.forms.get(&first).into_iter().chain(numbers).flatten() {
            let Some((end, number)) = self.end(form, letters, start) else { continue };
            said.extend(form.meanings().map(|meaning| Said { meaning, number, is_sure: form.is_sure }));
            if self.rest(letters, end, dead, said) { return true }
            said.truncate(had);
        }
        if first.is_ascii_digit() && let Some((value, end)) = number(letters, start) && value > 999 && let Some(end) = self.word_end(letters, end) {
            said.push(Said { meaning: "year", number: Some(value), is_sure: false });
            if self.rest(letters, end, dead, said) { return true }
            said.truncate(had);
        }
        dead[start] = true;
        false
    }

    fn end(&self, form: &Form, letters: &[char], start: usize) -> Option<(usize, Option<i64>)> {
        let (mut place, mut value) = (start, None);
        for letter in &form.letters {
            match letter {
                '#' => {
                    let (found, end) = number(letters, place)?;
                    (value, place) = (Some(found), end);
                }
                '*' => {
                    let count = letters[place..].iter().take_while(|letter| **letter != ' ').count();
                    if count > LONGEST_END { return None }
                    place += count;
                }
                _ => {
                    if letters.get(place) != Some(letter) { return None }
                    place += 1;
                }
            }
        }
        self.word_end(letters, place).map(|end| (end, value))
    }

    /// Where the next word begins, if one ends here.
    fn word_end(&self, letters: &[char], place: usize) -> Option<usize> {
        if !self.has_gaps || place >= letters.len() { return Some(place) }
        (letters[place] == ' ').then_some(place + 1)
    }

    // Spelling

    /// Small letters without accents and signs, and one gap between words, or none where the language has none. What someone types without
    /// its accents is understood too.
    pub fn plain(text: &str, has_gaps: bool) -> String { WishWords::plain_keeping(text, has_gaps, "") }

    fn plain_keeping(text: &str, has_gaps: bool, marks: &str) -> String {
        // Folding an accent away would make another letter of a Japanese one.
        let mut text = if has_gaps { folded(&text.replace(['ı', 'İ'], "i").replace('ß', "ss")).nfc().collect() } else { WishWords::folded_with_accents(text) };
        // "2h" is "2 h".
        if has_gaps && marks.is_empty() { text = apart(text, &["h", "std", "min"]) }
        let mut plain = String::with_capacity(text.len());
        let mut is_apart = false;
        for letter in text.chars() {
            if is_letter_or_number(letter) || marks.contains(letter) {
                if is_apart && has_gaps && !plain.is_empty() { plain.push(' ') }
                plain.push(letter);
                is_apart = false;
            } else { is_apart = true }
        }
        plain
    }

    /// Small letters, and wide forms as the usual ones.
    pub(super) fn folded_with_accents(text: &str) -> String {
        let mut usual = String::with_capacity(text.len());
        for letter in text.chars() {
            match letter { '\u{ff01}'..='\u{ffee}' => usual.extend(std::iter::once(letter).nfkc()), _ => usual.push(letter) }
        }
        usual.nfc().flat_map(char::to_lowercase).collect()
    }

    // Languages

    /// The viewer's own language first, then the others that their device is set to. English is always understood.
    pub fn in_use() -> Vec<&'static WishWords> { WishWords::in_use_of(AppLanguage::code(), AppLanguage::preferred()) }
    pub fn in_use_of(code: &str, others: &[impl AsRef<str>]) -> Vec<&'static WishWords> { WishWords::first(code, others, WishWords::named) }

    pub(super) fn first(code: &str, others: &[impl AsRef<str>], find: fn(&str) -> Option<&'static WishWords>) -> Vec<&'static WishWords> {
        let mut seen: Vec<&str> = Vec::new();
        let codes = std::iter::once(code).chain(others.iter().map(AsRef::as_ref)).map(|code| code.get(..2).unwrap_or(code));
        for code in codes { if !seen.contains(&code) { seen.push(code) } }
        seen.into_iter().filter_map(find).collect()
    }

    /// Each list is read when it is first needed.
    pub fn named(code: &str) -> Option<&'static WishWords> {
        Some(match code.get(..2)? {
            "es" => WishWords::spanish(),
            "pt" => WishWords::portuguese(),
            "fr" => WishWords::french(),
            "de" => WishWords::german(),
            "it" => WishWords::italian(),
            "ru" => WishWords::russian(),
            "tr" => WishWords::turkish(),
            "ja" => WishWords::japanese(),
            "ko" => WishWords::korean(),
            "zh" => WishWords::chinese(),
            _ => return None,
        })
    }

    /// Home's themes, by a word for each. `WishTopic` has two of them itself.
    pub const THEMES: [(&'static str, &'static str); 28] = [
        ("heists", "Heists and robberies"), ("spies", "Spies and secret agents"), ("space", "Lost in space"), ("vampires", "Vampires, zombies and werewolves"),
        ("detectives", "Detectives on the case"), ("killers", "Serial killers"), ("lawyers", "Lawyers and courtrooms"), ("time", "Time travel"),
        ("hospitals", "Hospitals and doctors"), ("school", "School and college"), ("superheroes", "Superheroes"), ("robots", "Robots and artificial minds"),
        ("mobsters", "Mobsters"), ("kings", "Kings, queens and thrones"), ("apocalypse", "The end of the world"), ("magic", "Magic and witches"),
        ("animals", "Animals"), ("revenge", "Revenge"), ("ghosts", "Haunted houses and ghosts"), ("musicians", "Music and musicians"),
        ("newyork", "In New York"), ("sea", "At sea"), ("police", "Police and patrols"), ("assassins", "Fighters and assassins"), ("soldiers", "Soldiers"),
        ("road", "On the road"), ("weddings", "Weddings"), ("kitchen", "In the kitchen"),
    ];

    pub const GENRES: [&'static str; 22] = [
        "Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy", "History", "Horror", "Mystery", "Romance",
        "Sci-Fi", "Sport", "Thriller", "War", "Western", "Reality-TV", "Talk-Show", "Game-Show",
    ];

    pub(super) fn theme(word: &str) -> Option<&'static Theme> {
        let id = WishWords::THEMES.iter().find(|(known, _)| *known == word)?.1;
        HomePlan::THEMES.iter().find(|theme| theme.id == id)
    }
}

/// A mark belongs to the letter before it.
pub(super) fn is_letter_or_number(letter: char) -> bool { letter.is_alphanumeric() || !letter.is_ascii() && is_combining_mark(letter) }

/// "2h" is "2 h" and "90min" is "90 min", with these units.
/// - `units`: of two that begin alike the longer one first.
pub(super) fn apart(text: String, units: &[&str]) -> String {
    let has_ended = |rest: &str| !rest.starts_with(|letter: char| is_letter_or_number(letter) || letter == '_');
    let is_unit = |(at, letter): &(usize, char)| {
        letter.is_ascii_alphabetic() && text[..*at].ends_with(char::is_numeric) && units.iter().any(|unit| text[*at..].strip_prefix(unit).is_some_and(has_ended))
    };
    let places: Vec<usize> = text.char_indices().filter(is_unit).map(|(at, _)| at).collect();
    if places.is_empty() { return text }
    let (mut all, mut last) = (String::with_capacity(text.len() + places.len()), 0);
    for place in places {
        all.push_str(&text[last..place]);
        all.push(' ');
        last = place;
    }
    all.push_str(&text[last..]);
    all
}

/// At most four digits.
fn number(letters: &[char], start: usize) -> Option<(i64, usize)> {
    let count = letters[start.min(letters.len())..].iter().take_while(|letter| letter.is_ascii_digit()).count();
    if !(1..=4).contains(&count) { return None }
    Some((letters[start..start + count].iter().fold(0, |value, digit| value * 10 + i64::from(digit.to_digit(10).unwrap_or(0))), start + count))
}

fn trimmed(mut letters: &[char]) -> &[char] {
    while let [' ', rest @ ..] = letters { letters = rest }
    while let [rest @ .., ' '] = letters { letters = rest }
    letters
}

/// "corean(o|a)" is "coreano" and "coreana", each once. The innermost come first: "(anterior(|es) a|antes de) #".
fn spell(word: Cow<str>, all: &mut Vec<String>) {
    let Some((open, close)) = word.find(')').and_then(|close| Some((word[..close].rfind('(')?, close))) else {
        if !all.iter().any(|known| *known == word) { all.push(word.into_owned()) }
        return;
    };
    for part in word[open + 1..close].split('|') { spell(Cow::Owned([&word[..open], part, &word[close + 1..]].concat()), all) }
}

impl LikeForm {
    fn new(word: &str, has_gaps: bool) -> LikeForm {
        let part = |text: &str| -> Vec<char> {
            let plain = WishWords::plain(text, has_gaps);
            if plain.is_empty() || !has_gaps { plain.chars().collect() } else { format!(" {plain} ").chars().collect() }
        };
        let mut halves = word.split(['@', '~']).map(part);
        // What stands before the name begins the text.
        let mut before = halves.next().unwrap_or_default();
        if before.first() == Some(&' ') { before.remove(0); }
        LikeForm { before, between: halves.next().unwrap_or_default(), is_name_first: word.ends_with('~') }
    }
}
