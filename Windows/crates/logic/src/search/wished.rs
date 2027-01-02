//! What someone looks for without a name, such as "funny korean series from the 90s".

use super::wish_words::{apart, is_letter_or_number};
use super::{Said, Shelf, Spelling, TitleFinder, WishTopic, WishWords};
use crate::core::Poster;
use crate::home::{HomeIdea, HomePlan, Order};
use crate::letterboxd::SeenTitles;
use crate::taste::TasteTable;
use crate::title::{AlikeGenres, AlikeLibrary, AlikeTitle, PopularLists, PopularPage};
use pplay_base::{blocking, exec, tr};
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::ops::RangeInclusive;
use std::sync::{Arc, LazyLock};
use unicode_normalization::UnicodeNormalization;

/// What someone looks for without a name, such as "funny korean series from the 90s". Only words that it knows count. One that it doesn't
/// know mostly makes it a name or a person after all.
#[derive(Clone, Debug, PartialEq)]
pub struct Wished {
    /// One for films, one for series, or both.
    pub ideas: Vec<HomeIdea>,
    /// Hardly anyone means a name by it. "Scary movie" can be one, "scary movies" can't.
    pub is_sure: bool,
    /// The name after "films like". There are no ideas then.
    pub like: Option<String>,
    /// Only films, or only series, like that one.
    pub like_type: Option<&'static str>,
    /// The one word that means nothing here, as it was typed.
    pub left_out: Option<String>,
    /// All of them have to fit too.
    pub topics: Vec<&'static WishTopic>,
    /// "zombie", when that is all it is about. The theme has vampires and werewolves as well.
    pub only: Option<&'static str>,
}

/// What people write in two words or in other ones, and how it is understood.
const SAME: [(&str, &str); 33] = [
    ("science fiction", "scifi"), ("sci fi", "scifi"), ("rom com", "romcom"), ("rom coms", "romcom"), ("feel good", "feelgood"),
    ("tv shows", "series"), ("tv series", "series"), ("tv show", "series"), ("game shows", "gameshows"), ("game show", "gameshows"),
    ("talk shows", "talkshows"), ("talk show", "talkshows"), ("reality tv", "reality"), ("k drama", "kdrama"), ("k dramas", "kdramas"),
    ("mini series", "miniseries"), ("limited series", "miniseries"), ("dark comedy", "darkcomedy"), ("dark comedies", "darkcomedies"),
    ("black comedy", "darkcomedy"), ("black comedies", "darkcomedies"), ("psychological thriller", "psychothriller"),
    ("psychological thrillers", "psychothrillers"), ("of all time", "ever"), ("all time", "ever"), ("must see", "best"), ("must watch", "best"),
    ("best picture", "oscar"), ("date night", "romantic"), ("black and white", "blackandwhite"), ("spaghetti western", "spaghettiwestern"),
    ("spaghetti westerns", "spaghettiwesterns"), ("the series", "show"),
];

impl Wished {
    /// In the viewer's languages and in English.
    /// - `year`: this one.
    pub fn new(text: &str, year: i64) -> Option<Wished> { Wished::read(text, year, &WishWords::in_use()) }

    /// - `languages`: what it may be written in besides English.
    pub fn read(text: &str, year: i64, languages: &[&WishWords]) -> Option<Wished> {
        // The ranges below begin with 1900, and the year 8 of another calendar would stop the app.
        let year = year.max(1900);
        languages.iter().find_map(|language| Wished::in_language(text, year, language)).or_else(|| Wished::english(text, year))
    }

    fn in_language(text: &str, year: i64, language: &WishWords) -> Option<Wished> {
        if let Some(like) = language.likeness(text) {
            let kind = like.said.iter().rev().find_map(|one| match one.meaning { "films" => Some(HomePlan::FILMS), "series" => Some(HomePlan::SERIES), _ => None });
            return Some(Wished::like(like.name, kind));
        }
        let mut found = Findings::default();
        for one in language.read(text)? { if !found.add(&one, year) { return None } }
        Wished::of(found)
    }

    fn like(name: String, r#type: Option<&'static str>) -> Wished {
        Wished { ideas: Vec::new(), is_sure: true, like: Some(name), like_type: r#type, left_out: None, topics: Vec::new(), only: None }
    }

    fn of(found: Findings) -> Option<Wished> {
        if !found.says_something() { return None }
        let ideas: Vec<HomeIdea> = found.types().iter().filter_map(|r#type| found.idea(r#type)).collect();
        if ideas.is_empty() { return None }
        let only = if found.themes.len() == 1 && found.topics.is_empty() { found.theme_said } else { None };
        Some(Wished { ideas, is_sure: found.is_sure, like: None, like_type: None, left_out: found.left_out, topics: found.topics, only })
    }

    fn english(text: &str, year: i64) -> Option<Wished> {
        let mut words = Wished::words(text);
        if words.is_empty() || words.len() > 14 { return None }
        if let Some((r#type, name)) = Wished::likeness(&words) { return Some(Wished::like(name, r#type)) }
        let mut found = Findings::default();
        // Names have "the" where nobody who describes something writes it: "Ted: The Animated Series".
        let (mut is_corrected, mut at) = (false, 0);
        while at < words.len() {
            if let Some(count) = found.read(&words[at..], year) {
                at += count;
                continue;
            }
            if is_corrected || found.left_out.is_some() { return None }
            if let Some(meant) = Findings::meant(&words[at]) {
                (words[at], is_corrected) = (meant.to_owned(), true);
            } else if !DENIALS.contains(&words[at].as_str()) && words.get(at + 1).is_none_or(|next| next != "the") {
                found.left_out = Some(std::mem::take(&mut words[at]));
                at += 1;
            } else { return None }
        }
        // With a word that says nothing here it is only a description when the others leave no doubt.
        if found.left_out.is_some() && !(found.has_many_of_a_kind && found.says_which()) { return None }
        Wished::of(found)
    }

    /// "Something like Heat", "films similar to Heat"
    fn likeness(words: &[String]) -> Option<(Option<&'static str>, String)> {
        let place = words.iter().position(|word| word == "like" || word == "similar").filter(|place| (1..=4).contains(place))?;
        let mut name = &words[place + 1..];
        if words[place] == "similar" { name = name.split_first().filter(|(first, _)| *first == "to")?.1 }
        let before = &words[..place];
        let kind = before.iter().rev().find_map(|word| Findings::kind(word)).map(|(r#type, _)| r#type);
        let is_meant = kind.is_some() || before.iter().any(|word| word == "something" || word == "anything");
        if name.is_empty() || !is_meant || !before.iter().all(|word| Findings::kind(word).is_some() || Findings::is_filler(word)) { return None }
        Some((kind, name.join(" ")))
    }

    /// "Sci-Fi films, from the '90s" is "scifi films from the 90s".
    pub fn words(text: &str) -> Vec<String> {
        let mut said: String = text.nfc().filter(|letter| *letter != '\'' && *letter != '’').flat_map(char::to_lowercase).collect();
        // "2h" is "2 h".
        said = apart(said, &["hours", "hour", "hrs", "hr", "h", "minutes", "minute", "mins", "min"]);
        let mut text = String::with_capacity(said.len() + 2);
        text.push(' ');
        text.extend(said.chars().map(|letter| if is_letter_or_number(letter) { letter } else { ' ' }));
        text.push(' ');
        for (long, short) in SAME {
            let long = format!(" {long} ");
            if text.contains(&long) { text = text.replace(&long, &format!(" {short} ")) }
        }
        text.split(' ').filter(|word| !word.is_empty()).map(str::to_owned).collect()
    }
}

/// What the words said so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Findings {
    pub r#type: Option<&'static str>,
    pub genres: Vec<&'static str>,
    pub countries: Vec<&'static str>,
    pub years: Option<RangeInclusive<i64>>,
    pub themes: Vec<&'static [&'static str]>,
    /// The word for the last of them.
    pub theme_said: Option<&'static str>,
    pub topics: Vec<&'static WishTopic>,
    pub left_out: Option<String>,
    pub has_many_of_a_kind: bool,
    /// "Something" alone says that a description comes.
    pub is_anything: bool,
    pub prize: bool,
    pub is_best: bool,
    pub is_hidden: bool,
    pub is_popular: bool,
    pub longest: Option<i64>,
    pub is_sure: bool,
}

impl Findings {
    /// Both when no kind was named.
    pub fn types(&self) -> &'static [&'static str] {
        match self.r#type {
            Some(HomePlan::FILMS) => &[HomePlan::FILMS],
            Some(_) => &[HomePlan::SERIES],
            None => &[HomePlan::FILMS, HomePlan::SERIES],
        }
    }

    /// A good one, or a series, is not enough of a description by itself. Neither is a year, which can be a film's name.
    pub fn says_something(&self) -> bool {
        self.says_which() || !self.countries.is_empty()
            || self.r#type.is_some() && (self.years.is_some() || self.prize || self.is_best || self.is_hidden || self.is_popular || self.longest.is_some())
            || self.years.as_ref().is_some_and(|years| years.end() > years.start()) && self.is_sure || self.prize || self.is_hidden || self.is_best && self.is_sure
            || self.is_anything && self.longest.is_some()
    }

    pub fn says_which(&self) -> bool { !self.genres.is_empty() || !self.themes.is_empty() || !self.topics.is_empty() }

    /// Says how many of the next words it understood, or `None` for none.
    pub fn read(&mut self, words: &[String], year: i64) -> Option<usize> {
        let (word, next) = (words.first()?.as_str(), words.get(1).map(String::as_str));
        let number = |place: usize| words.get(place).and_then(|word| word.parse::<i64>().ok());

        if word == "show" && next == Some("me") { return Some(2) }
        if let Some((r#type, is_many)) = Findings::kind(word) {
            self.r#type = Some(r#type);
            if is_many { (self.is_sure, self.has_many_of_a_kind) = (true, true) }
            return Some(1);
        }
        // "Top 10", "IMDb top 250"
        if word == "top" && number(1).is_some_and(|count| (1..=1000).contains(&count)) {
            self.is_best = true;
            return Some(2);
        }
        // "Under 90 minutes", "less than 2 hours", "shorter than 100 min"
        let under = match (word, next) { ("under" | "below", _) => 1, ("less" | "shorter", Some("than")) => 2, _ => 0 };
        if under > 0 && let Some(count) = number(under) && let Some(unit) = words.get(under + 1) {
            let minutes = match unit.as_str() {
                "minutes" | "minute" | "min" | "mins" => count,
                "hours" | "hour" | "h" | "hr" | "hrs" => count.checked_mul(60)?,
                _ => return None,
            };
            if !(50..=240).contains(&minutes) { return None }
            (self.longest, self.is_sure) = (Some(minutes), true);
            return Some(under + 2);
        }
        // "Before 1970", "since 2015"
        if let Some(edge) = number(1).filter(|edge| (1900..=year).contains(edge)) {
            self.years = Some(match word {
                "before" if edge > 1900 => 1900..=edge - 1,
                "after" if edge < year => edge + 1..=year,
                "since" => edge..=year,
                _ => return self.other(words, year),
            });
            self.is_sure = true;
            return Some(2);
        }
        self.other(words, year)
    }

    fn other(&mut self, words: &[String], year: i64) -> Option<usize> {
        let word = words[0].as_str();
        if let Some(begins) = Findings::decade(word) {
            (self.years, self.is_sure) = (Some(begins..=begins + 9), true);
            return Some(1);
        }
        if let Some(one) = word.parse().ok().filter(|one| (1900..=year).contains(one)) {
            self.years = Some(one..=one);
            return Some(1);
        }
        if let Some((topic, is_sure, count)) = WishTopic::read(words) {
            self.add_topic(topic);
            if is_sure { self.is_sure = true }
            return Some(count);
        }
        if let Some(known) = GENRES.get(word) {
            for genre in known.genres { self.add_genre(genre) }
            if let Some(country) = known.country { self.countries = vec![country] }
            if known.is_many { self.is_sure = true }
            return Some(1);
        }
        if let Some(place) = COUNTRIES.get(word) {
            self.countries.clone_from(place);
            return Some(1);
        }
        if let Some(next) = words.get(1) && let Some(place) = COUNTRIES.get(format!("{word} {next}").as_str()) {
            self.countries.clone_from(place);
            return Some(2);
        }
        match word {
            "best" | "acclaimed" | "excellent" | "masterpiece" | "masterpieces" => self.is_best = true,
            "ever" => return self.is_best.then_some(1),
            "imdb" | "imdbs" => (self.is_best, self.is_sure) = (true, true),
            "rated" => return (self.is_best || self.is_popular).then_some(1),
            "highly" | "top" => self.is_best = true,
            "hidden" | "underrated" | "overlooked" | "unknown" => self.is_hidden = true,
            "gems" | "gem" => return self.is_hidden.then_some(1),
            "popular" | "trending" | "famous" => self.is_popular = true,
            "oscar" | "oscars" | "emmy" | "emmys" | "award" | "awards" | "prize" | "prizes" => self.prize = true,
            "winning" | "winner" | "winners" | "won" => return self.prize.then_some(1),
            "short" => self.longest = Some(95),
            "silent" => self.years = Some(1900..=1929),
            "blackandwhite" => self.years = Some(1900..=1960),
            "something" | "anything" => self.is_anything = true,
            "old" | "older" | "classic" | "classics" => self.years = Some(1900..=1979),
            "new" | "newest" | "recent" | "latest" => self.years = Some(year - 1..=year),
            _ => {
                if let Some((theme, said, count)) = Findings::theme(words) {
                    self.themes.push(theme);
                    self.theme_said = Some(said);
                    return Some(count);
                }
                return Findings::is_filler(word).then_some(1);
            }
        }
        Some(1)
    }

    fn add_genre(&mut self, genre: &'static str) { if !self.genres.contains(&genre) { self.genres.push(genre) } }

    fn add_topic(&mut self, topic: &'static WishTopic) {
        if !self.topics.contains(&topic) { self.topics.push(topic) }
        if topic.r#type.is_some() { self.r#type = topic.r#type }
        for genre in topic.genres { self.add_genre(genre) }
    }

    /// What a list of another language says. False when it makes no sense, such as "before 3000".
    pub fn add(&mut self, said: &Said, year: i64) -> bool {
        let number = said.number.unwrap_or(0);
        if said.is_sure { self.is_sure = true }
        match said.meaning {
            "films" => self.r#type = Some(HomePlan::FILMS),
            "series" => self.r#type = Some(HomePlan::SERIES),
            "best" => self.is_best = true,
            "hidden" => self.is_hidden = true,
            "popular" => self.is_popular = true,
            "prize" => self.prize = true,
            "short" => self.longest = Some(95),
            "old" => self.years = Some(1900..=1979),
            "new" => self.years = Some(year - 1..=year),
            "minutes" | "hours" => {
                let minutes = if said.meaning == "hours" { number * 60 } else { number };
                if !(50..=240).contains(&minutes) { return false }
                (self.longest, self.is_sure) = (Some(minutes), true);
            }
            "before" | "after" | "since" | "year" => {
                if !(1900..=year).contains(&number) { return false }
                self.years = Some(match said.meaning {
                    "before" if number > 1900 => 1900..=number - 1,
                    "after" if number < year => number + 1..=year,
                    "since" => number..=year,
                    "year" => number..=number,
                    _ => return false,
                });
                if said.meaning != "year" { self.is_sure = true }
            }
            "decade" => {
                let begins = Findings::decade(&format!("{}s", said.number.unwrap_or(1))).or((said.number == Some(0)).then_some(2000));
                let Some(begins) = begins else { return false };
                (self.years, self.is_sure) = (Some(begins..=begins + 9), true);
            }
            "filler" | "something" => {}
            other => {
                if let Ok(begins) = other.parse::<i64>() {
                    (self.years, self.is_sure) = (Some(begins..=begins + 9), true);
                } else if WishWords::GENRES.contains(&other) {
                    self.add_genre(other);
                } else if let Some(topic) = WishTopic::named(other) {
                    self.add_topic(topic);
                } else if let Some(theme) = WishWords::theme(other) {
                    self.themes.push(theme.words);
                } else {
                    let Some(found) = COUNTRIES.get(other.to_lowercase().as_str()) else { return false };
                    self.countries.clone_from(found);
                }
            }
        }
        true
    }

    /// `None` for what there can't be, such as films that are talk shows.
    pub fn idea(&self, r#type: &'static str) -> Option<HomeIdea> {
        let is_films = r#type == HomePlan::FILMS;
        if is_films && self.genres.iter().any(|genre| AlikeGenres::LISTED_FOR_SERIES.contains(genre)) { return None }
        // The more is asked for, the farther down the lists it has to look.
        let pages = if self.is_hidden {
            HomePlan::farther_down(&HomePlan::pages(r#type, if self.genres.is_empty() { &["Drama", "Comedy", "Thriller", "Sci-Fi", "Crime"] } else { &self.genres }, 1))
        } else if self.genres.is_empty() {
            (0..2).flat_map(|number| HomePlan::usual(Some(r#type)).into_iter().map(move |page| PopularPage { number, ..page })).collect()
        } else { HomePlan::pages(r#type, &self.genres, 4) };
        let (rating, order) = if self.is_hidden { (Some(if is_films { 7.0 } else { 7.6 }), Order::Rating) }
            else if self.is_best { (Some(if is_films { 7.5 } else { 8.0 }), Order::Rating) } else { (None, Order::Trend) };
        Some(HomeIdea {
            id: format!("described/{type}", type = r#type),
            name: if is_films { tr!("Films that fit") } else { tr!("Series that fit") },
            pages,
            genres: self.genres.clone(),
            years: self.years.clone(),
            countries: self.countries.clone(),
            prize: self.prize.then_some(if is_films { "Oscar" } else { "Emmy" }),
            words: self.themes.first().map(|words| words.to_vec()).unwrap_or_default(),
            also_words: self.themes.iter().skip(1).copied().collect(),
            longest: self.longest.filter(|_| is_films),
            rating,
            is_hidden: self.is_hidden,
            order,
            ..HomeIdea::default()
        })
    }

    // Words

    /// Whether it is films or series, and whether it is more than one.
    pub fn kind(word: &str) -> Option<(&'static str, bool)> { KINDS.iter().find(|(known, ..)| *known == word).map(|(_, r#type, is_many)| (*r#type, *is_many)) }

    /// "80s", "1980s" and "eighties"
    fn decade(word: &str) -> Option<i64> {
        const NAMED: [&str; 8] = ["twenties", "thirties", "forties", "fifties", "sixties", "seventies", "eighties", "nineties"];
        if let Some(place) = NAMED.iter().position(|name| *name == word) { return Some(1920 + 10 * place as i64) }
        let number: i64 = word.strip_suffix('s')?.parse().ok()?;
        if number % 10 != 0 { return None }
        if (1900..=2090).contains(&number) { return Some(number) }
        if word.len() != 3 || !(0..=90).contains(&number) { return None }
        Some(if number < 30 { 2000 + number } else { 1900 + number })
    }

    /// What Home has a row about: "vampires", "time travel", "a heist". Its words, the one that was said, and how many were.
    fn theme(words: &[String]) -> Option<(&'static [&'static str], &'static str, usize)> {
        let is_same = |one: &str, said: &str| one.len() == said.len() && one.bytes().zip(said.bytes()).all(|(one, other)| one == other || one == b'-' && other == b' ')
            || said.strip_prefix(one).is_some_and(|rest| rest == "s" || rest == "es");
        (1..=3.min(words.len())).rev().find_map(|count| {
            let said = words[..count].join(" ");
            HomePlan::THEMES.iter().find_map(|theme| theme.words.iter().find(|one| is_same(one, &said)).map(|one| (theme.words, *one, count)))
        })
    }

    /// The one known word that this is with a letter wrong, too few or too many. Short words are too much alike.
    pub fn meant(word: &str) -> Option<&'static str> {
        let letters: Vec<char> = word.chars().collect();
        if letters.len() <= 4 || letters.iter().any(|letter| letter.is_numeric()) { return None }
        // "Thrillers" and "thriller" are both one letter from "thrilles", and mean the same.
        let near: Vec<&str> = KNOWN.iter().filter(|(_, known)| Spelling::distance(&letters, known, 1).is_some()).map(|(word, _)| *word).collect();
        let first = near.iter().max_by_key(|word| word.chars().count())?;
        near.iter().all(|word| first.starts_with(word)).then_some(first)
    }

    pub fn is_filler(word: &str) -> bool { FILLERS.contains(&word) }
}

const KINDS: [(&str, &str, bool); 9] = [
    ("film", HomePlan::FILMS, false), ("movie", HomePlan::FILMS, false), ("films", HomePlan::FILMS, true), ("movies", HomePlan::FILMS, true),
    ("flicks", HomePlan::FILMS, true), ("show", HomePlan::SERIES, false), ("series", HomePlan::SERIES, true), ("shows", HomePlan::SERIES, true),
    ("tv", HomePlan::SERIES, false),
];

#[derive(Clone, Copy)]
struct Genre { genres: &'static [&'static str], country: Option<&'static str>, is_many: bool }

static GENRES: LazyLock<FxHashMap<&'static str, Genre>> = LazyLock::new(|| {
    let mut all = FxHashMap::default();
    let mut add = |genres: &'static [&'static str], one: &[&'static str], many: &[&'static str], country: Option<&'static str>| {
        for word in one { all.insert(*word, Genre { genres, country, is_many: false }); }
        for word in many { all.insert(*word, Genre { genres, country, is_many: true }); }
    };
    add(&["Action"], &["action"], &[], None);
    add(&["Adventure"], &["adventure", "adventurous"], &["adventures"], None);
    add(&["Animation"], &["animation", "animated", "cartoon"], &["cartoons", "animations"], None);
    add(&["Animation"], &["anime"], &["animes"], Some("Japan"));
    add(&["Biography"], &["biography", "biopic", "biographical"], &["biographies", "biopics"], None);
    add(&["Comedy"], &["comedy", "funny", "hilarious", "lighthearted", "feelgood"], &["comedies"], None);
    add(&["Romance", "Comedy"], &["romcom"], &["romcoms"], None);
    add(&["Comedy", "Crime"], &["darkcomedy"], &["darkcomedies"], None);
    add(&["Thriller", "Mystery"], &["psychothriller"], &["psychothrillers"], None);
    add(&["Crime"], &["crime"], &[], None);
    add(&["Documentary"], &["documentary", "doc"], &["documentaries", "docs"], None);
    add(&["Drama"], &["drama", "dramatic", "emotional"], &["dramas"], None);
    add(&["Family"], &["family", "kids", "children", "childrens", "kid"], &[], None);
    add(&["Fantasy"], &["fantasy"], &["fantasies"], None);
    add(&["History"], &["history", "historical", "historic"], &[], None);
    add(&["Horror"], &["horror", "scary", "creepy", "terrifying"], &["horrors"], None);
    add(&["Mystery"], &["mystery", "whodunit"], &["mysteries", "whodunits"], None);
    add(&["Romance"], &["romance", "romantic"], &["romances"], None);
    add(&["Sci-Fi"], &["scifi", "futuristic"], &[], None);
    add(&["Sport"], &["sport", "sports"], &[], None);
    add(&["Thriller"], &["thriller", "suspense", "suspenseful", "tense", "thrilling"], &["thrillers"], None);
    add(&["War"], &["war"], &[], None);
    add(&["Western"], &["western"], &["westerns"], None);
    add(&["Western"], &["spaghettiwestern"], &["spaghettiwesterns"], Some("Italy"));
    add(&["Reality-TV"], &["reality"], &[], None);
    add(&["Talk-Show"], &[], &["talkshows"], None);
    add(&["Game-Show"], &[], &["gameshows"], None);
    all
});

/// "Korean", and "Korea" too.
static COUNTRIES: LazyLock<FxHashMap<String, Vec<&'static str>>> = LazyLock::new(|| {
    let mut all: FxHashMap<String, Vec<&'static str>> = HomePlan::PLACES.iter().map(|place| (place.word.to_lowercase(), place.countries.to_vec())).collect();
    for country in HomePlan::PLACES.iter().flat_map(|place| place.countries) { all.insert(country.to_lowercase(), vec![country]); }
    for (word, same) in [("turkey", "turkish"), ("türkiye", "turkish"), ("uk", "british"), ("english", "british"), ("britain", "british"), ("england", "british"),
                         ("korea", "korean"), ("scandinavian", "nordic"), ("bollywood", "indian")] {
        if let Some(same) = all.get(same).cloned() { all.insert(word.to_owned(), same); }
    }
    for (word, country) in [("danish", "Denmark"), ("swedish", "Sweden"), ("norwegian", "Norway"), ("finnish", "Finland"), ("icelandic", "Iceland"),
                            ("american", "United States"), ("usa", "United States"), ("belgian", "Belgium"), ("belgium", "Belgium"), ("austrian", "Austria"),
                            ("swiss", "Switzerland"), ("argentinian", "Argentina"), ("thai", "Thailand"), ("thailand", "Thailand"), ("iranian", "Iran"),
                            ("russian", "Russia"), ("israeli", "Israel"), ("taiwanese", "Taiwan")] { all.insert(word.to_owned(), vec![country]); }
    all
});

/// Each with its letters, to compare them.
static KNOWN: LazyLock<Vec<(&'static str, Vec<char>)>> = LazyLock::new(|| {
    KINDS.iter().map(|(word, ..)| *word).chain(GENRES.keys().copied()).chain(COUNTRIES.keys().map(String::as_str)).chain(WishTopic::singles())
        .chain(["popular", "famous", "hidden", "underrated", "classic", "classics", "oscar", "newest", "recent"])
        .map(|word| (word, word.chars().collect::<Vec<char>>())).filter(|(word, letters)| letters.len() > 4 && !word.contains(' ')).collect()
});

/// "Superheroes but not Marvel" is no wish for Marvel.
const DENIALS: [&str; 6] = ["not", "no", "without", "except", "but", "never"];

const FILLERS: [&str; 63] = [
    "a", "an", "the", "some", "any", "me", "i", "we", "us", "my", "something", "anything", "stuff", "one", "ones", "to", "watch", "see", "find", "show", "want", "need",
    "for", "about", "with", "from", "in", "of", "on", "and", "that", "thats", "is", "are", "was", "were", "it", "its", "set", "based", "made", "good", "great", "nice",
    "really", "very", "please", "like", "lots", "lot", "full", "years", "year", "tonight", "night", "evening", "during", "over", "by", "story", "stories", "having", "has",
];

/// Finds what fits a description in the lists of popular titles.
#[derive(Clone)]
pub struct DescribedFinder {
    pub lists: PopularLists,
    pub alike: AlikeLibrary,
    /// These two take a moment the first time, so they are never asked for on the window's thread.
    pub table: fn() -> &'static TasteTable,
    pub shelf: fn() -> Arc<Shelf>,
}

impl Default for DescribedFinder {
    fn default() -> DescribedFinder {
        DescribedFinder { lists: PopularLists::shared().clone(), alike: AlikeLibrary::shared(), table: TasteTable::shared, shelf: Shelf::shared }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DescribedRow {
    pub id: String,
    pub name: String,
    pub items: Vec<Poster>,
}

impl DescribedFinder {
    pub const MOST: usize = 60;
    /// So many pages of each list are looked through for a name.
    const PAGES: usize = 3;
    /// With fewer than these the search goes further.
    const ENOUGH: usize = 12;

    /// What the viewer has seen comes last: they may want to see it again, but more likely something else.
    /// - `day`: as "2026-12-26". `None` when the lists don't answer.
    pub async fn rows(&self, described: &Wished, seen: SeenTitles, day: &str) -> Option<Vec<DescribedRow>> {
        if let Some(name) = &described.like { return self.rows_like(name, described.like_type, seen).await }
        let (described, day): (Arc<Wished>, Arc<str>) = (Arc::new(described.clone()), day.into());
        let answers = exec::all((0..described.ideas.len()).map(|at| {
            let (described, seen, day) = (described.clone(), seen.clone(), day.clone());
            async move {
                let (listed, table) = (self.lists.titles(&described.ideas[at].pages).await, self.table);
                blocking(move || DescribedFinder::row(&described.ideas[at], listed, table(), &described, &seen, &day)).await
            }
        })).await;
        // An idea without titles is an answer too, as long as somebody answered.
        answers.iter().any(Option::is_some).then(|| answers.into_iter().flatten().flatten().collect())
    }

    /// `None` when nobody answers, and nothing inside when nothing fits.
    fn row(idea: &HomeIdea, listed: Option<Vec<AlikeTitle>>, table: &TasteTable, described: &Wished, seen: &SeenTitles, day: &str) -> Option<Option<DescribedRow>> {
        let own = DescribedFinder::known(table, idea, &described.topics);
        if listed.is_none() && own.is_empty() { return None }
        let listed = listed.unwrap_or_default();
        let fitting = DescribedFinder::fitting(table, idea, &listed, &own, described, day);
        let (old, mut items): (Vec<Poster>, Vec<Poster>) =
            fitting.iter().filter(|title| title.poster.is_some()).map(|title| title.as_poster()).partition(|poster| seen.contains_poster(poster));
        items.extend(old);
        items.truncate(DescribedFinder::MOST);
        Some((!items.is_empty()).then(|| DescribedRow { id: idea.id.clone(), name: idea.name.clone(), items }))
    }

    /// What PPlay ships with: the topics' collections, or otherwise the good titles of a genre or a time. They have no story, country, length or
    /// rating, so whoever asks for one of those gets the lists alone.
    fn known<'a>(table: &'a TasteTable, idea: &HomeIdea, topics: &[&WishTopic]) -> Vec<&'a AlikeTitle> {
        if topics.is_empty() && idea.genres.is_empty() && idea.years.is_none() || idea.is_hidden { return Vec::new() }
        // They are all good ones.
        let idea = HomeIdea { rating: None, ..idea.clone() };
        let r#type = idea.id.strip_prefix("described/").unwrap_or_default();
        table.titles.iter().filter(|title| title.r#type == r#type && topics.iter().all(|topic| topic.is_known_to(table, &title.id)) && idea.takes(title, 0)).collect()
    }

    fn fitting<'a>(table: &TasteTable, idea: &HomeIdea, listed: &'a [AlikeTitle], own: &[&'a AlikeTitle], described: &Wished, day: &str) -> Vec<Cow<'a, AlikeTitle>> {
        if let Some(only) = described.only {
            let found = HomeIdea { words: vec![only], ..idea.clone() }.fitting(listed, day);
            if found.len() >= DescribedFinder::ENOUGH { return found.into_iter().map(Cow::Borrowed).collect() }
        }
        let topics = &described.topics;
        let mut found = idea.fitting(listed, day);
        found.retain(|title| topics.iter().all(|topic| topic.takes(title, topic.is_known_to(table, &title.id))));
        if own.is_empty() || topics.is_empty() && found.len() >= DescribedFinder::ENOUGH { return found.into_iter().map(Cow::Borrowed).collect() }
        let all = AlikeTitle::once_of(found.into_iter().chain(own.iter().copied()));
        let mut all: Vec<(f64, Cow<AlikeTitle>)> = all.into_iter().map(|title| (table.entry(&title).quality, title)).collect();
        all.sort_by(|one, other| other.0.total_cmp(&one.0));
        all.into_iter().map(|(_, title)| title).collect()
    }

    async fn rows_like(&self, name: &str, r#type: Option<&str>, seen: SeenTitles) -> Option<Vec<DescribedRow>> {
        let title = self.title(name).await?;
        let (id, name) = (format!("described/like/{}", title.id), tr!("Like %@", title.name));
        let mut items = self.alike.titles(&title, &[]).await;
        items.retain(|poster| poster.poster.is_some() && !seen.contains_poster(poster));
        items.truncate(DescribedFinder::MOST);
        // Films that are like a series aren't in any list, so whoever asks for those gets series.
        let _ = r#type;
        Some(if items.is_empty() { Vec::new() } else { vec![DescribedRow { id, name, items }] })
    }

    /// The one that the Search page has first for this name.
    pub async fn title(&self, name: &str) -> Option<AlikeTitle> {
        let pages: Vec<PopularPage> = [HomePlan::FILMS, HomePlan::SERIES].into_iter().flat_map(|r#type| {
            (0..DescribedFinder::PAGES).flat_map(move |number| HomePlan::usual(Some(r#type)).into_iter().map(move |page| PopularPage { number, ..page }))
        }).collect();
        let listed = self.lists.titles(&pages).await.unwrap_or_default();
        let (table, shelf, name) = (self.table, self.shelf, name.to_owned());
        blocking(move || {
            let popular = listed.iter().enumerate().map(|(place, title)| (title.as_poster(), place)).collect();
            let id = TitleFinder::with(shelf(), popular, Vec::new()).find(&name).top.into_iter().next()?.id;
            listed.into_iter().find(|title| title.id == id).or_else(|| table().titles.iter().find(|title| title.id == id).cloned())
        }).await
    }
}
