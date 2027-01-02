//! A name of a title, or what the viewer types, ready to be compared with others.

use super::Spelling;
use crate::letterboxd::FilmName;
use std::borrow::Cow;
use std::ops::Range;
use unicode_normalization::char::is_combining_mark;

/// How well a name fits. The best one is the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NameFit {
    /// Every word is in the name or begins one of its words. "of" and the like may be missing.
    Words,
    /// The name begins like this.
    Beginning,
    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NameMatch {
    /// From 0.5 on. A whole name has 1.5, and every word of it 1 at most.
    pub score: f64,
    /// `None` when it only fits with other letters than those that were typed.
    pub fit: Option<NameFit>,
    /// "lotr" stands for the first letters of its words.
    pub is_short: bool,
}

impl NameMatch { fn new(score: f64, fit: Option<NameFit>) -> NameMatch { NameMatch { score, fit, is_short: false } } }

#[derive(Clone, Debug, PartialEq)]
struct Word {
    /// Where its letters are in `text`.
    at: Range<u32>,
    /// Of "4", "four" and "IV".
    number: Option<u16>,
    /// It says little, so it may be missing.
    is_small: bool,
}

impl Word {
    fn count(&self) -> usize { (self.at.end - self.at.start) as usize }
    /// Long words say more.
    fn weight(&self) -> f64 { if self.is_small { 0.25 } else { self.count().clamp(3, 8) as f64 } }
}

/// A name of a title, or what the viewer types, ready to be compared with others.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchName {
    /// Without accents, capitals, gaps and signs, without "the" at its beginning, and without "and", which some leave out.
    plain: String,
    /// All letters of its words, one after the other, with the article at its beginning.
    text: Vec<char>,
    words: Vec<Word>,
    article: Option<&'static str>,
    /// Of `plain`, and how many of them there are after each word.
    letters: Vec<char>,
    ends: Vec<u32>,
    /// And how many before a colon, as that part is a name by itself.
    main: Option<usize>,
    /// The same with every number written as one, "rocky4" for "Rocky IV". `None` where there is none.
    counted: Option<Vec<char>>,
    /// "lotr", with and without the article, and of what stands before a colon. Two letters could be anything.
    short: Vec<Vec<char>>,
    /// Languages without gaps between their words.
    has_no_gaps: bool,
}

const ARTICLES: [&str; 3] = ["the", "a", "an"];
const SMALL: [&str; 14] = ["the", "a", "an", "of", "and", "or", "in", "to", "no", "part", "chapter", "vol", "volume", "episode"];
const ROMANS: [&str; 12] = ["ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii"];
const SPELT: [&str; 13] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen"];

fn place(list: &[&str], word: &str, first: u16) -> Option<u16> { list.iter().position(|one| *one == word).map(|place| place as u16 + first) }

/// A mark belongs to the letter before it.
fn is_letter_or_number(letter: char) -> bool { letter.is_alphanumeric() || !letter.is_ascii() && is_combining_mark(letter) }

/// As they are written: "Spider", "Man", "2" for "Spider-Man 2" and for "Spider Man2", but "Ocean’s".
fn split(name: &str) -> Vec<String> {
    let text = if name.contains('&') { Cow::Owned(name.replace('&', " and ")) } else { Cow::Borrowed(name) };
    let mut words = Vec::new();
    for word in text.split(|letter: char| !is_letter_or_number(letter) && letter != '\'' && letter != '’') {
        if !word.contains(is_letter_or_number) { continue }
        // "rocky4", but not "se7en" or "s2e5".
        let letters = word.trim_end_matches(char::is_numeric);
        let digits = word[letters.len()..].chars().count();
        if (1..=2).contains(&digits) && letters.chars().nth(2).is_some() && letters.chars().all(|letter| is_letter_or_number(letter) && !letter.is_numeric()) {
            words.push(letters.to_owned());
            words.push(word[letters.len()..].to_owned());
        } else {
            words.push(word.to_owned());
        }
    }
    words
}

fn has_no_gaps(letter: char) -> bool { matches!(letter as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF) }

impl SearchName {
    pub fn new(name: &str) -> SearchName {
        let all: Vec<String> = split(name).iter().map(|word| FilmName::plain(word)).collect();
        let mut text = Vec::with_capacity(name.len());
        let words: Vec<Word> = all.iter().enumerate().map(|(at, word)| {
            let from = text.len() as u32;
            text.extend(word.chars());
            // "I" and "X" can be words, and a first "V" is one.
            let number = (word.len() < 5).then(|| word.parse().ok()).flatten()
                .or_else(|| if at > 0 || all.len() == 1 { place(&ROMANS, word, 2) } else { None }).or_else(|| place(&SPELT, word, 1));
            Word { at: from..text.len() as u32, number, is_small: SMALL.contains(&word.as_str()) }
        }).collect();
        let article = if all.len() > 1 { ARTICLES.into_iter().find(|one| *one == all[0]) } else { None };
        let first = usize::from(article.is_some());
        let leaves_out_and = all[first.min(all.len())..].iter().any(|word| word != "and");
        let said: Vec<usize> = (first..all.len()).filter(|at| !leaves_out_and || all[*at] != "and").collect();

        let (mut plain, mut letters, mut ends) = (String::with_capacity(name.len()), Vec::with_capacity(text.len()), Vec::with_capacity(said.len()));
        for &at in &said {
            plain.push_str(&all[at]);
            letters.extend_from_slice(&text[words[at].at.start as usize..words[at].at.end as usize]);
            ends.push(letters.len() as u32);
        }
        let counted = said.iter().any(|at| words[*at].number.is_some()).then(|| {
            let mut counted = Vec::with_capacity(letters.len());
            for &at in &said {
                match words[at].number { Some(number) => counted.extend(number.to_string().chars()), None => counted.extend(all[at].chars()) }
            }
            counted
        });

        let before = name.split_once(':').map_or(words.len(), |(before, _)| split(before).len());
        let has_main = before > 0 && before < words.len();
        let mut short = Vec::new();
        for part in [Some(words.len()), has_main.then_some(before)].into_iter().flatten() {
            for from in 0..=first {
                let one: Vec<char> = words[from.min(part)..part].iter().map(|word| text[word.at.start as usize]).collect();
                if one.len() > 2 { short.push(one) }
            }
        }
        let main = has_main.then(|| (first.min(before)..before).filter(|at| all[*at] != "and").map(|at| words[at].count()).sum());
        let has_no_gaps = letters.iter().copied().any(has_no_gaps);
        SearchName { plain, text, words, article, letters, ends, main, counted, short, has_no_gaps }
    }

    fn letters_of(&self, word: &Word) -> &[char] { &self.text[word.at.start as usize..word.at.end as usize] }

    pub fn plain(&self) -> &str { &self.plain }

    /// For a list by name: "The Glass Regent" stands under G.
    pub fn for_order(&self) -> String {
        let mut name = String::with_capacity(self.text.len() + self.words.len());
        for word in &self.words[usize::from(self.article.is_some())..] {
            if !name.is_empty() { name.push(' ') }
            name.extend(self.letters_of(word));
        }
        name
    }

    /// One letter fits half of everything, but "the g" says more, and in Chinese, Japanese and Korean it is a word.
    pub fn is_enough(&self) -> bool { self.letters.len() > 1 || self.has_no_gaps || self.article.is_some() }
    pub fn is_empty(&self) -> bool { self.letters.is_empty() }
    /// How many words it has.
    pub fn count(&self) -> usize { self.words.len() }
    /// How many letters `plain` has.
    pub fn letter_count(&self) -> usize { self.letters.len() }
    /// The other one is a whole word of this.
    pub fn has_word(&self, other: &SearchName) -> bool { self.words.iter().any(|word| self.letters_of(word) == other.letters) }

    /// The viewer went on typing, took something back, or put a letter right.
    pub fn goes_on(&self, other: &SearchName) -> bool {
        if self.is_empty() || other.is_empty() { return false }
        self.letters.starts_with(&other.letters) || other.letters.starts_with(&self.letters) || Spelling::distance(&self.letters, &other.letters, 1).is_some()
    }

    // Comparing

    /// `None` when these words aren't in the name. An add-on can have found it all the same, by an actor for example.
    pub fn fit(&self, typed: &SearchName) -> Option<NameFit> { self.matching(typed, false).and_then(|found| found.fit) }

    /// - `corrects`: takes words with a letter or two that are wrong. That takes longer.
    pub fn matching(&self, typed: &SearchName, corrects: bool) -> Option<NameMatch> {
        if typed.is_empty() { return None }
        // Whoever writes "the" means a name with it.
        let is_other = typed.article.is_some() && typed.article != self.article;
        if self.letters == typed.letters || self.counted.is_some() && self.counted == typed.counted {
            return Some(NameMatch::new(if is_other { 1.48 } else { 1.5 }, Some(NameFit::Whole)));
        }
        if let Some(is_whole) = self.begins_like(typed) {
            return Some(NameMatch::new(if is_whole { 1.18 } else { 1.0 } - if is_other { 0.25 } else { 0.0 }, Some(NameFit::Beginning)));
        }
        if typed.count() == 1 && typed.letters.len() > 2 {
            let short = |score| Some(NameMatch { score, fit: Some(NameFit::Words), is_short: true });
            if self.short.contains(&typed.letters) { return short(1.12) }
            if typed.letters.len() > 3 && self.short.iter().any(|one| one.starts_with(&typed.letters)) { return short(1.05) }
        }
        if !typed.is_enough() { return None }
        if typed.has_no_gaps {
            return if self.contains(typed) { Some(NameMatch::new(0.85, Some(NameFit::Words))) } else if corrects { self.corrected(typed) } else { None };
        }
        if let Some(score) = self.in_words(typed, false) { return Some(NameMatch::new(score, Some(NameFit::Words))) }
        if corrects { self.corrected(typed) } else { None }
    }

    /// Whether it does so up to the end of a word. `None` when it doesn't at all.
    fn begins_like(&self, typed: &SearchName) -> Option<bool> {
        // The 2 of "dune 2" isn't the one of "Dune 2000".
        let begins = |all: &[char], first: &[char]| {
            all.len() > first.len() && all.starts_with(first) && first.last().is_some_and(|last| !(last.is_ascii_digit() && all[first.len()].is_ascii_digit()))
        };
        if begins(&self.letters, &typed.letters) { return Some(self.ends.contains(&(typed.letters.len() as u32))) }
        if !begins(self.counted.as_ref()?, typed.counted.as_ref()?) { return None }
        // Its last word is mostly the number.
        Some(typed.words.last().is_some_and(|word| word.number.is_some()))
    }

    fn contains(&self, typed: &SearchName) -> bool { self.letters.windows(typed.letters.len()).any(|part| part == typed.letters) }

    /// Each typed word at the word of the name that it fits best. From 0 to 1, or `None` when one is missing.
    fn in_words(&self, typed: &SearchName, corrects: bool) -> Option<f64> {
        let (mut used, mut sum, mut weight, mut is_in_order, mut last, mut is_part) = (0_usize, 0.0, 0.0, true, -1_isize, false);
        for (place, word) in typed.words.iter().enumerate() {
            let (is_last, letters) = (place + 1 == typed.words.len(), typed.letters_of(word));
            let (mut best, mut at) = (0.0, -1_isize);
            for (other, mine) in self.words.iter().enumerate() {
                // Of two that fit as well, the one after the last is meant.
                let one = self.like(typed, word, mine, is_last, corrects) + if other as isize == last + 1 { 0.001 } else { 0.0 };
                if one > best + 0.0001 && one > 0.01 { (best, at) = (one, other as isize) }
            }
            // "Spiderman" is two words of "Spider-Man: No Way Home".
            if at < 0 && let Some(first) = self.words.windows(2).position(|pair| *letters == self.text[pair[0].at.start as usize..pair[1].at.end as usize]) {
                (best, at, used) = (1.0, first as isize + 1, used + 1);
            }
            if at < 0 {
                if !word.is_small { return None }
                weight += word.weight();
                continue;
            }
            if word.number.is_some() && best < 0.8 { is_part = true }
            used += 1;
            if at < last { is_in_order = false }
            last = at;
            sum += best.min(1.0) * word.weight();
            weight += word.weight();
        }
        if used == 0 { return None }
        let share = used as f64 / self.words.iter().filter(|word| !word.is_small).count().max(1) as f64;
        let score = sum / weight * (0.9 + 0.1 * share.min(1.0)) - if is_in_order { 0.0 } else { 0.04 };
        if is_part { Some(score.min(0.6)) } else { Some(score).filter(|score| *score > 0.5) }
    }

    /// How well a typed word stands for one of the name, from 0 to 1.
    fn like(&self, by: &SearchName, typed: &Word, word: &Word, is_last: bool, corrects: bool) -> f64 {
        let (written, letters) = (by.letters_of(typed), self.letters_of(word));
        if written == letters { return 1.0 }
        let is_begun = letters.starts_with(written);
        if let (Some(one), Some(other)) = (typed.number, word.number) {
            if one == other { return 0.95 }
            // The viewer may be on their way to 1917.
            return if is_last && letters.len() > written.len() && is_begun && letters[0].is_ascii_digit() { 0.6 } else { 0.0 };
        }
        if (written.len() > 1 || is_last) && is_begun { return if !is_last { 0.8 } else if written.len() == 1 && word.is_small { 0.3 } else { 0.93 } }
        if !corrects || typed.number.is_some() || word.number.is_some() && letters.len() <= 3 { return 0.0 }
        Spelling::likeness(written, letters, is_last)
    }

    /// With letters that are wrong, and with gaps in other places too.
    fn corrected(&self, typed: &SearchName) -> Option<NameMatch> {
        let mut best = if typed.has_no_gaps { 0.0 } else { self.in_words(typed, true).unwrap_or(0.0) };
        let limit = Spelling::limit_of_name(typed.letters.len());
        if best < 0.6 && limit > 0 {
            let digits = |letters: &[char]| letters.iter().copied().filter(char::is_ascii_digit).collect::<String>();
            let asked = digits(&typed.letters);
            for name in [Some(&self.letters[..]), self.main.map(|main| &self.letters[..main.min(self.letters.len())])].into_iter().flatten() {
                // Another number is another film, and not a slip.
                if digits(name) != asked { continue }
                if let Some(wrong) = Spelling::distance(&typed.letters, name, limit) { best = best.max(0.8 - 0.1 * wrong as f64) }
            }
        }
        (best > 0.5).then(|| NameMatch::new(best, None))
    }

    /// What was typed with the words of a name in the place of the mistyped ones: "Harry Potter" for "harry poter", and not all of the
    /// film's name. Where only the whole fits, such as "Spider-Man" for "spidr man", it is the name up to its colon.
    pub fn corrected_by(typed: &str, name: &str) -> String {
        let (asked, known, written) = (SearchName::new(typed), SearchName::new(name), split(name));
        if known.in_words(&asked, true).is_none() { return name.split(':').find(|part| !part.is_empty()).map_or(name, str::trim).to_owned() }
        let mut last = -1_isize;
        let words: Vec<String> = split(typed).into_iter().zip(&asked.words).enumerate().map(|(place, (text, word))| {
            let (mut best, mut at) = (0.01, None);
            for (other, mine) in known.words.iter().enumerate() {
                let one = known.like(&asked, word, mine, place + 1 == asked.words.len(), true) + if other as isize == last + 1 { 0.001 } else { 0.0 };
                if one > best { (best, at) = (one, Some(other)) }
            }
            let Some(at) = at else { return text };
            last = at as isize;
            written[at].clone()
        }).collect();
        let words = words.join(" ");
        let mut letters = words.chars();
        letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
    }
}
