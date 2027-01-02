//! A question in everyday words that has films or series for an answer.

use super::{Findings, WishWords, Wished};
use crate::home::HomePlan;
use crate::lists::Rater;
use rustc_hash::FxHashMap;
use std::ops::RangeInclusive;
use std::sync::LazyLock;

/// A question in everyday words that has films or series for an answer, such as "highest rated Metacritic movie", "longest film ever" or
/// "Nolan films ranked": who or what puts them in order, and which of them. What it can't make sense of is no question.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub order: QuestionOrder,
    /// The highest, longest, newest or best known comes first.
    pub is_highest: bool,
    /// `None` when nobody is named.
    pub rater: Option<Rater>,
    /// "Top 10"
    pub count: Option<usize>,
    /// Someone who played in them or made them, or something else that a few titles have to do with, such as "marvel". Whoever answers has
    /// to know it.
    pub name: Option<Name>,
    /// Which of them. Its kind is `None` when both were asked for, or none was named.
    pub findings: Findings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuestionOrder { Rating, Length, Day, Oscars, BestPicture, Emmys, Money, Fame }

impl QuestionOrder {
    pub fn raw(self) -> &'static str { ["rating", "length", "day", "oscars", "bestPicture", "emmys", "money", "fame"][self as usize] }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role { Played, Made }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    /// As it was typed, which can be a last name alone.
    pub text: String,
    pub role: Option<Role>,
}

impl Question {
    /// Both when no kind was named.
    pub fn types(&self) -> &'static [&'static str] { self.findings.types() }

    /// In the viewer's languages and in English.
    /// - `year`: this one.
    pub fn new(text: &str, year: i64) -> Option<Question> { Question::read(text, year, &WishWords::questions_in_use()) }

    /// - `languages`: what it may be written in besides English.
    pub fn read(text: &str, year: i64, languages: &[&WishWords]) -> Option<Question> {
        languages.iter().find_map(|language| Question::in_language(text, year, language)).or_else(|| Question::english(text, year))
    }
}

// What was said

/// What a word can say besides what a description has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// "Highest" and "lowest" say something only together with a rating.
    High,
    Low,
    Best,
    Worst,
    Longest,
    Shortest,
    Newest,
    Oldest,
    MostPopular,
    Oscars,
    BestPicture,
    Emmys,
    Money,
    Ranked,
    InOrder,
    Score,
    Count,
    Critics,
    Audience,
    ThisYear,
    LastYear,
    ThisDecade,
    ThisCentury,
    Films,
    Series,
    Filler,
}

impl Meaning {
    /// By its name in the lists.
    pub fn from_raw(name: &str) -> Option<Meaning> {
        Some(match name {
            "high" => Meaning::High,
            "low" => Meaning::Low,
            "best" => Meaning::Best,
            "worst" => Meaning::Worst,
            "longest" => Meaning::Longest,
            "shortest" => Meaning::Shortest,
            "newest" => Meaning::Newest,
            "oldest" => Meaning::Oldest,
            "mostPopular" => Meaning::MostPopular,
            "oscars" => Meaning::Oscars,
            "bestPicture" => Meaning::BestPicture,
            "emmys" => Meaning::Emmys,
            "money" => Meaning::Money,
            "ranked" => Meaning::Ranked,
            "inOrder" => Meaning::InOrder,
            "score" => Meaning::Score,
            "count" => Meaning::Count,
            "critics" => Meaning::Critics,
            "audience" => Meaning::Audience,
            "thisYear" => Meaning::ThisYear,
            "lastYear" => Meaning::LastYear,
            "thisDecade" => Meaning::ThisDecade,
            "thisCentury" => Meaning::ThisCentury,
            "films" => Meaning::Films,
            "series" => Meaning::Series,
            "filler" => Meaning::Filler,
            _ => return None,
        })
    }
}

/// Puts together what the words said.
#[derive(Default)]
struct Reading {
    year: i64,
    findings: Findings,
    rater: Option<Rater>,
    count: Option<i64>,
    name: Option<Name>,
    /// It came after "by" or "with". "Of" says nothing: "The Best of Youth".
    is_marked: bool,
    order: Option<(QuestionOrder, bool)>,
    level: Option<bool>,
    is_best: Option<bool>,
    is_mixed: bool,
    has_score: bool,
    is_ranked: bool,
    is_in_order: bool,
    has_films: bool,
    has_series: bool,
}

impl Reading {
    fn new(year: i64) -> Reading { Reading { year, ..Reading::default() } }

    /// Something that puts them in order was said.
    fn has_order(&self) -> bool { self.order.is_some() || self.level.is_some() || self.is_best.is_some() || self.is_ranked || self.is_in_order }
    fn has_type(&self) -> bool { self.has_films || self.has_series }

    fn add(&mut self, meaning: Meaning, number: Option<i64>) {
        let year = self.year;
        match meaning {
            Meaning::High => { self.level.get_or_insert(true); }
            Meaning::Low => { self.level.get_or_insert(false); }
            // "Best Worst Movie" is one.
            Meaning::Best => self.is_mixed |= !*self.is_best.get_or_insert(true),
            Meaning::Worst => self.is_mixed |= *self.is_best.get_or_insert(false),
            Meaning::Longest => self.put(QuestionOrder::Length, true),
            Meaning::Shortest => self.put(QuestionOrder::Length, false),
            Meaning::Newest => self.put(QuestionOrder::Day, true),
            Meaning::Oldest => self.put(QuestionOrder::Day, false),
            Meaning::MostPopular => self.put(QuestionOrder::Fame, true),
            Meaning::Oscars => self.put(QuestionOrder::Oscars, true),
            Meaning::BestPicture => self.put(QuestionOrder::BestPicture, true),
            Meaning::Emmys => self.put(QuestionOrder::Emmys, true),
            Meaning::Money => self.put(QuestionOrder::Money, true),
            Meaning::Ranked => self.is_ranked = true,
            Meaning::InOrder => self.is_in_order = true,
            Meaning::Score => self.has_score = true,
            Meaning::Count => self.count = number,
            Meaning::Critics => { self.rater.get_or_insert(Rater::Metacritic); }
            // "Rotten Tomatoes audience score"
            Meaning::Audience => if matches!(self.rater, None | Some(Rater::Tomatoes)) { self.rater = Some(Rater::Audience) },
            Meaning::ThisYear => self.years(year..=year),
            Meaning::LastYear => self.years(year - 1..=year - 1),
            Meaning::ThisDecade => self.years(year / 10 * 10..=year),
            Meaning::ThisCentury => self.years(2000..=year),
            Meaning::Films => self.has_films = true,
            Meaning::Series => self.has_series = true,
            Meaning::Filler => {}
        }
    }

    fn add_rater(&mut self, rater: Rater) { if (self.rater, rater) != (Some(Rater::Audience), Rater::Tomatoes) { self.rater = Some(rater) } }

    fn years(&mut self, years: RangeInclusive<i64>) { (self.findings.years, self.findings.is_sure) = (Some(years), true) }

    fn put(&mut self, what: QuestionOrder, is_highest: bool) { self.order.get_or_insert((what, is_highest)); }

    /// `None` when they aren't enough of a question. "Best" alone isn't, and "best comedy" could be a name.
    fn question(self) -> Option<Question> {
        use QuestionOrder::*;
        let (order, is_highest) = if let Some(order) = self.order { order }
            else if let Some(is_best) = self.is_best { (Rating, is_best) }
            else if let Some(level) = self.level.filter(|_| self.has_score || self.rater.is_some()) { (Rating, level) }
            else if self.is_ranked || self.rater.is_some() && self.has_score { (Rating, true) }
            else if self.is_in_order { (Day, false) }
            // "Top 10"
            else if self.count.is_some() { (Rating, true) }
            else { return None };
        // Those are found in a way of their own.
        if self.is_mixed || self.findings.is_hidden || !(1..=100).contains(&self.count.unwrap_or(1)) { return None }
        let (has_kind, says_enough) = (self.has_type() || self.findings.is_sure, matches!(order, Oscars | BestPicture | Emmys | Money));
        if !(has_kind || self.rater.is_some() && order == Rating || self.is_marked || says_enough) { return None }
        if self.name.is_some() && !self.is_marked && !has_kind { return None }
        let r#type = match (self.has_films, self.has_series) { (true, false) => Some(HomePlan::FILMS), (false, true) => Some(HomePlan::SERIES), _ => None };
        Some(Question { order, is_highest, rater: self.rater.filter(|_| order == Rating), count: self.count.and_then(|count| count.try_into().ok()), name: self.name,
                        findings: Findings { r#type, ..self.findings } })
    }
}

// Who rates

/// Without gaps, as "Rotten Tomatoes" and "letter boxd" are written in many ways.
const WRITTEN: [(&str, Rater); 30] = [
    ("imdb", Rater::Imdb), ("internetmoviedatabase", Rater::Imdb), ("metacritic", Rater::Metacritic), ("metascore", Rater::Metacritic), ("metacriticscore", Rater::Metacritic),
    ("rottentomatoes", Rater::Tomatoes), ("rottentomato", Rater::Tomatoes), ("tomatometer", Rater::Tomatoes), ("rt", Rater::Tomatoes), ("popcornmeter", Rater::Audience),
    ("letterboxd", Rater::Letterboxd), ("letterbox", Rater::Letterboxd), ("trakt", Rater::Trakt), ("tmdb", Rater::Tmdb), ("themoviedb", Rater::Tmdb),
    ("themoviedatabase", Rater::Tmdb), ("ebert", Rater::Ebert), ("eberts", Rater::Ebert), ("rogerebert", Rater::Ebert), ("rogereberts", Rater::Ebert),
    ("myanimelist", Rater::Anime), ("mdblist", Rater::Together), ("메타크리틱", Rater::Metacritic), ("로튼토마토", Rater::Tomatoes), ("레터박스", Rater::Letterboxd),
    ("メタクリティック", Rater::Metacritic), ("ロッテントマト", Rater::Tomatoes), ("ロッテントマトズ", Rater::Tomatoes), ("烂番茄", Rater::Tomatoes), ("метакритик", Rater::Metacritic),
];

/// The site that these words begin with, and how many of them are its name.
fn named<Word: AsRef<str>>(words: &[Word]) -> Option<(Rater, usize)> {
    let (mut joined, mut ends) = (String::new(), [0; 3]);
    let most = words.len().min(3);
    for (word, end) in words.iter().zip(&mut ends) {
        joined.push_str(word.as_ref());
        *end = joined.len();
    }
    for count in (1..=most).rev() {
        let name = &joined[..ends[count - 1]];
        if let Some((_, rater)) = WRITTEN.iter().find(|(written, _)| *written == name) { return Some((*rater, count)) }
    }
    // Longer names can be mistyped.
    (1..=most).find_map(|count| {
        let name = &joined[..ends[count - 1]];
        if !is_long(name) { return None }
        WRITTEN.iter().find(|(written, _)| is_long(written) && is_nearly(name.as_bytes(), written.as_bytes())).map(|(_, rater)| (*rater, count))
    })
}

fn is_long(name: &str) -> bool { name.chars().nth(6).is_some() }

/// One letter is missing, too many or wrong, or two are in each other's place.
fn is_nearly(one: &[u8], other: &[u8]) -> bool {
    if one.len().abs_diff(other.len()) > 1 { return false }
    let Some(place) = one.iter().zip(other).position(|(one, other)| one != other) else { return true };
    let (rest, others) = (&one[place..], &other[place..]);
    if one.len() > other.len() { return rest[1..] == *others }
    if one.len() < other.len() { return *rest == others[1..] }
    rest[1..] == others[1..] || rest.len() > 1 && rest[0] == others[1] && rest[1] == others[0] && rest[2..] == others[2..]
}

// English

static PHRASES: LazyLock<FxHashMap<&'static str, Meaning>> = LazyLock::new(|| {
    let all = [
        (Meaning::High, "highest"), (Meaning::Low, "lowest"),
        (Meaning::Best, "best, top, greatest, finest, favourite, favorite, favourites, favorites, most acclaimed, most loved, most liked, most beloved, most praised, highest rated, \
                         top rated, best rated, best reviewed"),
        (Meaning::Worst, "worst, bottom, poorest, least liked, most hated, most disliked, lowest rated, worst rated, worst reviewed"),
        (Meaning::Longest, "longest"), (Meaning::Shortest, "shortest"), (Meaning::Newest, "newest, latest, most recent"), (Meaning::Oldest, "oldest, earliest"),
        (Meaning::MostPopular, "most popular, most watched, most famous, most known, best known, most well known, biggest"),
        (Meaning::Oscars, "most oscars, most oscar, most oscar wins, most oscars won, most academy awards, most academy award wins, most awards, most award wins, most awarded, \
                           most prizes, most decorated"),
        (Meaning::BestPicture, "bestpicture, bestpictures, bestpicture oscar, bestpicture oscars, bestpicture winner, bestpicture winners, bestpicture oscar winners, \
                                oscar bestpicture, oscar bestpicture winner, oscar bestpicture winners, oscars bestpicture, oscar for bestpicture"),
        (Meaning::Emmys, "most emmys, most emmy, most emmy wins, most emmys won, most emmy awards"),
        (Meaning::Money, "highest grossing, highest earning, biggest box office, highest box office, most money, most successful, most profitable, top grossing, best selling"),
        (Meaning::Ranked, "ranked, ranking, rankings, in order of rating, from best to worst, best to worst"),
        (Meaning::InOrder, "in order, in order of release, in release order, by release date, in chronological order, chronologically, by year"),
        (Meaning::Score, "rated, rating, ratings, score, scores, scored, scoring, rates, reviewed, reviews, review, stars"),
        (Meaning::Critics, "critics, critic, critics score, the critics"), (Meaning::Audience, "audience, audiences, audience score, audiences score, viewers"),
        (Meaning::ThisYear, "this year, of the year, this years"), (Meaning::LastYear, "last year, last years"), (Meaning::ThisDecade, "this decade, of the decade"),
        (Meaning::ThisCentury, "this century, of the century, 21st century"),
        (Meaning::Filler, "show me, give me, tell me, of all time, all time, ever made, ever, what, whats, which, who, whos, do, does, did, think, thinks, say, says, give, list, \
                           lists, according, according to, there, be, been, have, or, all, average, overall, right now, currently, can, could, you, im, looking, in the world, as, \
                           per, win, wins, won, winning, how, get, got, gets, got the, out there, exists, id, just, only, released, called, ranks, at"),
    ];
    let mut phrases = FxHashMap::default();
    for (meaning, words) in all { for word in words.split(',') { phrases.entry(word.trim()).or_insert(meaning); } }
    phrases
});
const LONGEST_PHRASE: usize = 4;

/// What a name comes after, and what whoever it is did then.
fn marker(word: &str) -> Option<Option<Role>> {
    Some(match word {
        "by" | "from" | "director" => Some(Role::Made),
        "with" | "starring" | "featuring" | "actor" | "actress" => Some(Role::Played),
        "of" => None,
        _ => return None,
    })
}

fn spelt(word: &str) -> Option<i64> {
    [("three", 3), ("five", 5), ("ten", 10), ("twenty", 20), ("thirty", 30), ("fifty", 50), ("hundred", 100)].iter().find(|(name, _)| *name == word).map(|(_, number)| *number)
}

fn phrase(words: &[String]) -> Option<(Meaning, usize)> {
    let (mut joined, mut ends) = (String::new(), [0; LONGEST_PHRASE]);
    for (word, end) in words.iter().zip(&mut ends) {
        if !joined.is_empty() { joined.push(' ') }
        joined.push_str(word);
        *end = joined.len();
    }
    (1..=words.len().min(LONGEST_PHRASE)).rev().find_map(|count| PHRASES.get(&joined[..ends[count - 1]]).map(|meaning| (*meaning, count)))
}

/// Says whether one of these words means something here. Not for a name.
fn is_understood(words: &[String], findings: &Findings, year: i64) -> bool {
    let Some(word) = words.first() else { return false };
    named(words).is_some() || phrase(words).is_some() || matches!(word.as_str(), "directed" | "made" | "by") || marker(word).is_some() || Findings::kind(word).is_some()
        || findings.clone().read(words, year).is_some()
}

impl Question {
    fn english(text: &str, year: i64) -> Option<Question> {
        // Elsewhere that is any film with an Oscar.
        let text = text.to_lowercase().replace("best picture", "bestpicture");
        let all = Wished::words(&text);
        let (mut words, mut reading) = (&all[..], Reading::new(year));
        if !(2..=18).contains(&words.len()) { return None }
        // The word before was "by" or "with", or it put them in order, or was "in".
        let (mut marked, mut was_order, mut was_in) = (None::<Option<Role>>, false, false);

        while let Some(word) = words.first().map(String::as_str) {
            let (role, after_order, after_in) = (marked, was_order, was_in);
            (marked, was_order, was_in) = (None, false, word == "in");
            let (site, said, kind) = (named(words), phrase(words), Findings::kind(word));

            // "With Oscar Isaac"
            if role.is_some() && words.len() > 1 && site.is_none() && said.is_none() && !Findings::is_filler(word) && kind.is_none() {
                let mut findings = reading.findings.clone();
                if findings.read(words, year) == Some(1) && !is_understood(&words[1..], &findings, year) {
                    take(&mut words, 2, role, &mut reading)?;
                    continue;
                }
            }
            if let Some((rater, count)) = site {
                reading.add_rater(rater);
                words = &words[count..];
                continue;
            }
            if let Some((meaning, count)) = said {
                let had_order = reading.has_order();
                reading.add(meaning, None);
                was_order = reading.has_order() && !had_order || after_order && meaning == Meaning::Score;
                words = &words[count..];
                continue;
            }
            if let Some((r#type, is_many)) = kind {
                // "Best in show" is a prize for dogs.
                if after_in && !is_many { return None }
                reading.add(if r#type == HomePlan::FILMS { Meaning::Films } else { Meaning::Series }, None);
                words = &words[1..];
                continue;
            }
            if let Some(count) = word.parse().ok().or_else(|| spelt(word)).filter(|count| *count < 1000) && (after_order || puts_in_order(&words[1..])) {
                reading.add(Meaning::Count, Some(count));
                words = &words[1..];
                continue;
            }
            if let Some((years, count)) = years(words, year) {
                reading.years(years);
                words = &words[count..];
                continue;
            }
            marked = if matches!(word, "directed" | "made") { Some(Some(Role::Made)) } else { marker(word) };
            if marked.is_some() {
                words = &words[1..];
                continue;
            }
            if let Some(count) = reading.findings.read(words, year) {
                // "By the Coens"
                if Findings::is_filler(word) { marked = role }
                words = &words[count..];
                continue;
            }
            take(&mut words, 1, role, &mut reading)?;
        }
        reading.question()
    }
}

/// "Ten best"
fn puts_in_order(words: &[String]) -> bool {
    use Meaning::*;
    phrase(words).is_some_and(|(meaning, _)| matches!(meaning, Best | Worst | High | Low | Longest | Shortest | Newest | Oldest | MostPopular))
}

/// A name, up to the next word that means something. There can only be one, and without "by" or "with" it stands before the kind. `None` when it isn't one.
fn take(words: &mut &[String], least: usize, role: Option<Option<Role>>, reading: &mut Reading) -> Option<()> {
    if reading.name.is_some() || role.is_none() && reading.has_type() || !words.first()?.contains(char::is_alphabetic) { return None }
    let mut count = least.min(words.len());
    while count < 5 && count < words.len() && !is_understood(&words[count..], &reading.findings, reading.year) { count += 1 }
    let role = role.flatten();
    (reading.name, reading.is_marked) = (Some(Name { text: words[..count].join(" "), role }), role.is_some());
    *words = &words[count..];
    Some(())
}

/// "Between 1990 and 1999", "1990 to 1999"
fn years(words: &[String], year: i64) -> Option<(RangeInclusive<i64>, usize)> {
    let start = usize::from(words.first()? == "between");
    let number = |place: usize| words.get(place).and_then(|word| word.parse::<i64>().ok());
    let first = number(start).filter(|first| (1900..=year).contains(first))?;
    let second = if matches!(words.get(start + 1)?.as_str(), "to" | "and" | "until" | "till") { start + 2 } else { start + 1 };
    let last = number(second).filter(|last| (first..=first.max(year)).contains(last))?;
    Some((first..=last, second + 1))
}

// Other languages

#[derive(Clone)]
struct Part {
    text: String,
    is_latin: bool,
    /// There was a gap before it.
    is_apart: bool,
}

impl AsRef<str> for Part { fn as_ref(&self) -> &str { &self.text } }

impl Question {
    /// The site is written the same everywhere, and so is most people's name. The language's own list has to know everything else.
    fn in_language(text: &str, year: i64, language: &WishWords) -> Option<Question> {
        let (mut parts, mut rater) = (parts(text, language.has_gaps()), None);
        if parts.len() >= 20 || parts.len() < 2 && language.has_gaps() { return None }
        let mut place = 0;
        while place < parts.len() {
            let latin = parts[place..].iter().take_while(|part| part.is_latin).count();
            if let Some((site, count)) = named(&parts[place..place + latin]) {
                rater = Some(site);
                parts.drain(place..place + count);
                // What it was stands apart from what comes after it.
                if let Some(next) = parts.get_mut(place) { next.is_apart = true }
            } else { place += 1 }
        }
        let mut text = String::new();
        // - `name`: which of the parts are one.
        let mut question = |name: std::ops::Range<usize>| -> Option<Question> {
            text.clear();
            for (place, part) in parts.iter().enumerate().filter(|(place, _)| !name.contains(place)) {
                if part.is_apart || !name.is_empty() && place == name.end { text.push(' ') }
                text.push_str(&part.text);
            }
            let said = language.read(&text)?;
            let mut reading = Reading::new(year);
            if let Some(rater) = rater { reading.add_rater(rater) }
            for one in said {
                if let Some(meaning) = Meaning::from_raw(one.meaning) {
                    reading.add(meaning, one.number);
                    if one.is_sure { reading.findings.is_sure = true }
                } else if !reading.findings.add(&one, year) { return None }
            }
            if !name.is_empty() { reading.name = Some(Name { text: parts[name].iter().map(|part| part.text.as_str()).collect::<Vec<_>>().join(" "), role: None }) }
            reading.question()
        };
        if let Some(found) = question(0..0) { return Some(found) }
        // One of the others may be a name.
        let can_be = |name: &[Part]| {
            name.iter().all(|part| part.is_latin && !part.text.bytes().all(|letter| letter.is_ascii_digit())) && name.iter().map(|part| part.text.len()).sum::<usize>() > 3
        };
        (1..=4).flat_map(|count| (0..(parts.len() + 1).saturating_sub(count)).map(move |start| start..start + count)).filter(|name| can_be(&parts[name.clone()])).find_map(question)
    }
}

/// The words, and "imdb에서" as two of them.
fn parts(text: &str, has_gaps: bool) -> Vec<Part> {
    let (mut parts, mut is_apart) = (Vec::<Part>::new(), true);
    // Without gaps `plain` would join the words of a name.
    let text = if has_gaps { WishWords::plain(text, true) } else { WishWords::folded_with_accents(text) };
    for letter in text.chars() {
        if !super::wish_words::is_letter_or_number(letter) {
            is_apart = true;
            continue;
        }
        let is_latin = letter.is_ascii();
        match parts.last_mut() {
            Some(last) if !is_apart && last.is_latin == is_latin => last.text.push(letter),
            // "90年代"
            Some(last) if !is_apart && letter.is_ascii_digit() && !last.is_latin => last.text.push(letter),
            _ => parts.push(Part { text: letter.into(), is_latin, is_apart }),
        }
        is_apart = false;
    }
    parts
}
