//! Looks for the answer to a question.

use super::{Fact, FactTable, Findings, Question, QuestionOrder, Role};
use crate::core::Poster;
use crate::home::{HomePlan, HomeWords};
use crate::lists::{ListedTitle, MdbFailure, MdbList, Rater};
use crate::people::{Job, PeopleFinder, Person, Wikidata, Work, Works};
use crate::platform::Later;
use crate::taste::TasteTable;
use crate::title::{AlikeGenres, AlikeTitle, PopularLists, PopularPage};
use pplay_base::{blocking, dates, exec, spawn, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::cmp::Reverse;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

/// What a question has for an answer: the first films, the first series, or both.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub question: Question,
    /// The name as it is written, "Christopher Nolan".
    pub person: Option<String>,
    pub parts: Vec<Part>,
    pub lack: Option<Lack>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub poster: Poster,
    /// What put it there, as "97%" or "3 h 58 min". `None` where that has no number.
    pub value: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub r#type: &'static str,
    /// Whose rating it goes by, which can be another one than was asked for.
    pub rater: Option<Rater>,
    pub entries: Vec<Entry>,
}

/// Why it goes by somebody else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack { Key(Rater), Refused, UsedUp }

/// What is known of a title from all of them together.
struct Known {
    fact: Cow<'static, Fact>,
    listed: Option<AlikeTitle>,
    ratings: Vec<(Rater, f64)>,
    votes: Vec<(Rater, i64)>,
    /// Everyone knows it, whatever the votes say.
    is_well_known: bool,
    day: Option<String>,
}

impl Known { fn new(fact: Cow<'static, Fact>) -> Known { Known { fact, listed: None, ratings: Vec::new(), votes: Vec::new(), is_well_known: false, day: None } } }

/// By their ids.
type All = FxHashMap<Cow<'static, str>, Known>;
/// What the sites said about some titles when they were asked for each, by the id.
type Asked = FxHashMap<String, Vec<(Rater, f64)>>;

/// What is asked of MDBList: where, and with which names and values.
type Catalogue = (String, Vec<(&'static str, String)>);

/// Something outside that is asked and answers later. On the window's thread.
type Asks<Question, Answer> = Rc<dyn Fn(Question) -> Later<Answer>>;

/// Looks for the answer: in what comes with PPlay, in the lists of popular titles, and with the viewer's own key at MDBList.
#[derive(Clone)]
pub struct Answers {
    /// What comes with PPlay is read at the first question, and never on the window's thread.
    pub facts: fn() -> &'static [Fact],
    pub people: fn() -> &'static PeopleFinder,
    pub lists: PopularLists,
    pub table: fn() -> &'static TasteTable,
    pub base: MdbList,
    /// By the person's number.
    pub works: Asks<String, Option<Vec<Work>>>,
    /// All that MDBList has for one title.
    pub ratings: Asks<Poster, FxHashMap<Rater, f64>>,
}

impl Default for Answers {
    fn default() -> Answers {
        Answers {
            facts: FactTable::shipped,
            people: Answers::everyone,
            lists: PopularLists::shared().clone(),
            table: TasteTable::shared,
            base: MdbList::shared().clone(),
            works: Rc::new(|person| Box::pin(async move { Works::shared().of(&person).await })),
            ratings: Rc::new(|title| Box::pin(async move { MdbList::shared().ratings_of(&title).await })),
        }
    }
}

impl Answers {
    pub const MOST: usize = 60;
    const USUAL: usize = 30;
    /// With fewer it goes on looking elsewhere.
    const ENOUGH: usize = 8;

    fn everyone() -> &'static PeopleFinder {
        static EVERYONE: LazyLock<PeopleFinder> = LazyLock::new(|| PeopleFinder::new(Vec::new()));
        &EVERYONE
    }

    /// `None` when there is none.
    /// - `day`: today, as "2026-12-26".
    pub async fn answer(&self, question: Question, day: &str) -> Option<Answer> {
        let (question, day): (Arc<Question>, Arc<str>) = (Arc::new(question), day.into());
        let (mut known, person) = self.begin(&question).await?;
        // The lists know IMDb's ratings and what is watched these days. Nothing else does.
        let is_by_imdb = question.order == QuestionOrder::Rating && question.rater.unwrap_or(Rater::Imdb) == Rater::Imdb;
        if is_by_imdb || person.is_none() && matches!(question.order, QuestionOrder::Day | QuestionOrder::Fame | QuestionOrder::Length)
            || !question.findings.themes.is_empty() || !question.findings.topics.is_empty() {
            known = self.take_lists(&question, known, person.is_some()).await;
        }
        let has_key = question.order == QuestionOrder::Rating && self.base.has_key().await;
        let (mut lack, mut parts) = (None, Vec::new());
        if question.rater.is_some() && person.is_none() && has_key {
            (known, lack) = self.take_catalogue(&question, &day, known).await;
        }
        for r#type in question.types() {
            let mut asked = Asked::default();
            if person.is_some() && has_key { (known, asked) = self.rated(&question, r#type, &day, known).await }
            let (search, is_person) = (Search { question: question.clone(), day: day.clone(), table: self.table, r#type }, person.is_some());
            let first;
            (known, first) = blocking(move || { let first = search.first(&known, &asked, is_person); (known, first) }).await;
            match first {
                First::Found(part) => parts.extend(part),
                First::NotEnough(best, rater) => {
                    if lack.is_none() && !has_key { lack = Some(Lack::Key(rater)) }
                    if known.values().all(|title| title.listed.is_none()) { known = self.take_lists(&question, known, is_person).await }
                    let search = Search { question: question.clone(), day: day.clone(), table: self.table, r#type };
                    let part;
                    (known, part) = blocking(move || { let part = search.second(&known, best); (known, part) }).await;
                    parts.extend(part);
                }
            }
        }
        // Letting go of thousands of titles takes a moment too.
        spawn(blocking(move || drop(known)));
        // "Most Oscars" isn't about the one series that has any.
        if question.findings.r#type.is_none() && parts.iter().any(|part| part.entries.len() >= Answers::ENOUGH) { parts.retain(|part| part.entries.len() >= 3) }
        (!parts.is_empty()).then(|| Answer { question: Arc::unwrap_or_clone(question), person: person.map(|person| person.name), parts, lack })
    }

    // Where they come from

    /// What comes with PPlay. Of a person only what they did. `None` for a name that nobody has.
    async fn begin(&self, question: &Arc<Question>) -> Option<(All, Option<Person>)> {
        let (facts, people) = (self.facts, self.people);
        let of_fact = |fact: &'static Fact| (fact.id.clone(), Known { is_well_known: true, ..Known::new(Cow::Borrowed(fact)) });
        let Some(name) = question.name.clone() else { return Some((blocking(move || facts().iter().map(of_fact).collect()).await, None)) };
        let person = blocking(move || people().find(&name.text).people.into_iter().next()).await?;
        let (works, number, role) = ((self.works)(person.id.clone()).await, person.id.get(1..).and_then(|id| id.parse::<i32>().ok()).unwrap_or(0), name.role);
        let known = blocking(move || {
            let mut works = works.unwrap_or_default();
            works.retain(|work| match role { Some(Role::Played) => work.job == Some(Job::Played), Some(Role::Made) => work.job != Some(Job::Played), None => true });
            let ids: FxHashSet<&str> = works.iter().map(|work| work.id.as_str()).collect();
            let is_theirs = |fact: &Fact| role != Some(Role::Played) && fact.makers.contains(&number) || role != Some(Role::Made) && fact.cast.contains(&number);
            let mut theirs: All = facts().iter().filter(|fact| ids.contains(&*fact.id) || is_theirs(fact)).map(of_fact).collect();
            for work in works {
                let title = theirs.entry(Cow::Owned(work.id)).or_insert_with_key(|id| {
                    let year = work.day.as_ref().and_then(|day| day.get(..4)?.parse().ok());
                    Known::new(Cow::Owned(Fact { id: id.clone(), r#type: work.r#type.into(), name: work.name.into(), year, fame: work.fame, ..Fact::default() }))
                });
                title.day = work.day;
            }
            theirs
        }).await;
        Some((known, Some(person)))
    }

    async fn take_lists(&self, question: &Arc<Question>, mut known: All, is_person: bool) -> All {
        let findings = &question.findings;
        let mut named: Vec<&'static str> = Vec::new();
        for genre in findings.genres.iter().chain(findings.topics.iter().flat_map(|topic| topic.genres)) {
            if (AlikeGenres::LISTED.contains(genre) || AlikeGenres::LISTED_FOR_SERIES.contains(genre)) && !named.contains(genre) { named.push(genre) }
        }
        let pages: Vec<PopularPage> = question.types().iter().flat_map(|r#type| {
            let mut pages: Vec<PopularPage> = if named.is_empty() { (0..3).flat_map(|number| HomePlan::usual(Some(r#type)).into_iter().map(move |page| PopularPage { number, ..page })).collect() }
                else { HomePlan::pages(r#type, &named, 5) };
            // The best ones of all times, which aren't what most people watch now.
            if question.order == QuestionOrder::Rating && question.is_highest { pages.extend(PopularLists::best(r#type, &named)) }
            pages
        }).collect();
        let listed = self.lists.titles(&pages).await.unwrap_or_default();
        let table = self.table;
        blocking(move || {
            let table = table();
            for title in listed {
                if is_person && !known.contains_key(title.id.as_str()) { continue }
                let one = known.entry(Cow::Owned(title.id.clone())).or_insert_with(|| Known {
                    is_well_known: table.known(&title.id).is_some(),
                    ..Known::new(Cow::Owned(Fact {
                        id: title.id.clone().into(),
                        r#type: title.r#type.clone().into(),
                        name: title.name.clone().into(),
                        year: title.year(),
                        minutes: title.minutes,
                        countries: title.country.as_deref().and_then(FactTable::code).map(Cow::Borrowed).into_iter().collect(),
                        genres: title.genres.iter().map(|genre| genre.clone().into()).collect(),
                        ..Fact::default()
                    }))
                });
                if title.day.is_some() { one.day.clone_from(&title.day) }
                if let Some(rating) = title.rating.filter(|rating| *rating > 0.0) { put(&mut one.ratings, Rater::Imdb, rating) }
                one.listed = Some(title);
            }
            known
        }).await
    }

    /// Asks for the site's own order and for what most people know. An order by a rating alone begins with titles that three people have seen.
    async fn take_catalogue(&self, question: &Arc<Question>, day: &str, mut known: All) -> (All, Option<Lack>) {
        let (Some(rater), countries) = (question.rater, FactTable::codes(&question.findings.countries)) else { return (known, None) };
        for r#type in question.types() {
            // All ways at once. What counts of them is what would if one had waited for the other.
            let answers = exec::all(Answers::ways(question, r#type, rater, day, &countries).into_iter().map(|(path, asked)| async move {
                let asked: Vec<(&str, &str)> = asked.iter().map(|(name, value)| (*name, value.as_str())).collect();
                self.base.page(&path, &asked).await
            })).await;
            let (question, countries) = (question.clone(), countries.clone());
            let lack;
            (known, lack) = blocking(move || {
                for (place, answer) in answers.into_iter().enumerate() {
                    let page = match answer { Ok(page) => page, Err(failure) => return (known, Some(failure)) };
                    for title in ListedTitle::read(&page.answer).map(|page| page.titles).unwrap_or_default() {
                        if title.r#type != *r#type { continue }
                        let one = known.entry(Cow::Owned(title.id)).or_insert_with_key(|id| Known::new(Cow::Owned(Fact {
                            id: id.clone(),
                            r#type: Cow::Borrowed(*r#type),
                            name: title.name.into(),
                            year: title.year,
                            countries: countries.iter().map(|code| Cow::Borrowed(*code)).collect(),
                            genres: question.findings.genres.iter().map(|genre| Cow::Borrowed(*genre)).collect(),
                            ..Fact::default()
                        })));
                        for (rater, value) in title.ratings { put(&mut one.ratings, rater, value) }
                        for (rater, count) in title.votes { put(&mut one.votes, rater, count) }
                        if place < 2 { one.is_well_known = true }
                    }
                }
                (known, None)
            }).await;
            if let Some(failure) = lack { return (known, match failure { MdbFailure::Refused => Some(Lack::Refused), MdbFailure::UsedUp => Some(Lack::UsedUp), _ => None }) }
        }
        (known, None)
    }

    fn ways(question: &Question, r#type: &str, rater: Rater, day: &str, countries: &[&str]) -> Vec<Catalogue> {
        let findings = &question.findings;
        let mut asked = vec![("limit", "100".to_owned()), ("released_to", day.to_owned()), ("append_to_response", "poster,ratings_all,genres".to_owned())];
        for genre in &findings.genres { asked.push(("genre", if *genre == "Sci-Fi" { "science-fiction".to_owned() } else { genre.to_lowercase() })) }
        if findings.genres.len() > 1 { asked.push(("genre_mode", "and".to_owned())) }
        if !countries.is_empty() { asked.push(("country", countries.join(",").to_lowercase())) }
        if let Some(years) = &findings.years { asked.extend([("year_min", years.start().to_string()), ("year_max", years.end().to_string())]) }
        if let Some(longest) = findings.longest.filter(|_| r#type == HomePlan::FILMS) { asked.extend([("runtime_min", "41".to_owned()), ("runtime_max", longest.to_string())]) }
        let range = if question.is_highest { ("score_min", "70") } else { ("score_max", "50") };
        let way = |more: &[(&'static str, &str)]| -> Catalogue {
            (["catalog/", if r#type == HomePlan::FILMS { "movie" } else { "show" }].concat(),
             asked.iter().cloned().chain(more.iter().map(|(name, value)| (*name, (*value).to_owned()))).collect())
        };
        let mut ways = vec![way(&[("sort", "imdbvotes"), ("sort_order", "desc"), range]), way(&[("sort", "imdbvotes"), ("sort_order", "desc")])];
        if let Some(order) = rater.catalogue_order() { ways.push(way(&[("sort", order), ("sort_order", if question.is_highest { "desc" } else { "asc" })])) }
        ways
    }

    /// What the site says about each of the best known of someone's titles that nobody rated yet.
    async fn rated(&self, question: &Arc<Question>, r#type: &'static str, day: &Arc<str>, known: All) -> (All, Asked) {
        let search = Search { question: question.clone(), day: day.clone(), table: self.table, r#type };
        let rater = question.rater.unwrap_or(Rater::Imdb);
        let (known, missing) = blocking(move || {
            let mut missing: Vec<&Known> = search.fitting(&known).into_iter().filter(|title| title.score(rater).is_none()).collect();
            missing.sort_unstable_by(|one, other| (Reverse(one.fact.fame), &one.fact.id).cmp(&(Reverse(other.fact.fame), &other.fact.id)));
            let posters: Vec<Poster> = missing.into_iter().take(24).map(|title| title.fact.poster()).collect();
            (known, posters)
        }).await;
        let found = exec::all(missing.into_iter().map(|poster| { let (id, ratings) = (poster.id.clone(), (self.ratings)(poster)); async move { (id, ratings.await.into_iter().collect()) } })).await;
        (known, found.into_iter().collect())
    }

    /// "$2.9B", "$845M"
    pub fn money(dollars: f64) -> String { dates::money(dollars) }
}

impl MdbList {
    /// What each site gives one title. Only IMDb's own ids are sent.
    pub async fn ratings_of(&self, title: &Poster) -> FxHashMap<Rater, f64> {
        if !Wikidata::is_title(&title.id) { return FxHashMap::default() }
        let path = format!("imdb/{}/{}", if title.r#type == HomePlan::FILMS { "movie" } else { "show" }, title.id);
        let Ok(page) = self.page(&path, &[]).await else { return FxHashMap::default() };
        let Ok(entry) = serde_json::from_slice::<serde_json::Value>(&page.answer) else { return FxHashMap::default() };
        ListedTitle::ratings(entry.get("ratings"), entry.get("score")).into_iter().map(|(rater, (value, _))| (rater, value)).collect()
    }
}

/// So many people or critics have to have rated something before it can be the best of all.
fn votes(rater: Rater) -> f64 {
    match rater {
        Rater::Imdb => 25_000.0,
        Rater::Letterboxd => 10_000.0,
        Rater::Metacritic => 15.0,
        Rater::Tomatoes => 40.0,
        Rater::Audience | Rater::Trakt | Rater::Tmdb => 1000.0,
        Rater::Ebert => 1.0,
        Rater::Anime | Rater::Together => 20.0,
    }
}

impl PopularLists {
    /// The best of all times, as the add-on has them.
    fn best(r#type: &'static str, genres: &[&'static str]) -> Vec<PopularPage> {
        (if genres.is_empty() { &[""] } else { genres }).iter()
            .flat_map(|genre| (0..5).map(|number| PopularPage { list: "imdbRating", ..PopularPage::new(r#type, genre, number) })).collect()
    }
}

fn put<Value>(all: &mut Vec<(Rater, Value)>, rater: Rater, value: Value) {
    match all.iter_mut().find(|(known, _)| *known == rater) { Some(known) => known.1 = value, None => all.push((rater, value)) }
}

fn of<Value: Copy>(all: &[(Rater, Value)], rater: Rater) -> Option<Value> { all.iter().find(|(known, _)| *known == rater).map(|(_, value)| *value) }

// Which of them

impl Known {
    fn score(&self, rater: Rater) -> Option<f64> { self.score_with(rater, &[]) }

    /// - `asked`: what the sites said since.
    fn score_with(&self, rater: Rater, asked: &[(Rater, f64)]) -> Option<f64> {
        of(&self.ratings, rater).or_else(|| of(asked, rater)).or_else(|| match rater {
            Rater::Metacritic => self.fact.metacritic.map(|score| score as f64),
            Rater::Tomatoes => self.fact.tomatoes.map(|score| score as f64),
            _ => None,
        })
    }

    fn minutes(&self) -> Option<i64> { self.fact.minutes.or(self.listed.as_ref().and_then(|listed| listed.minutes)) }

    fn poster(&self) -> Poster { self.listed.as_ref().filter(|listed| listed.poster.is_some()).map_or_else(|| self.fact.poster(), AlikeTitle::as_poster) }

    fn is_out(&self, day: &str) -> bool {
        if let Some(first) = &self.day { return first.as_str() <= day }
        self.fact.year.zip(day.get(..4).and_then(|year| year.parse().ok())).is_none_or(|(year, now): (i64, i64)| year <= now)
    }
}

/// What the first look found for one kind.
enum First {
    Found(Option<Part>),
    /// The few that this site has.
    NotEnough(Option<Part>, Rater),
}

/// Looks through all that is known for the titles of one kind.
struct Search { question: Arc<Question>, day: Arc<str>, table: fn() -> &'static TasteTable, r#type: &'static str }

impl Search {
    fn first(&self, known: &All, asked: &Asked, is_person: bool) -> First {
        let (question, fitting) = (&*self.question, self.fitting(known));
        if question.order != QuestionOrder::Rating {
            let best = self.sorted(&fitting, None, asked);
            return First::Found((!best.is_empty()).then(|| self.part(None, &best, asked)));
        }
        let rater = if is_person && question.rater.is_none() { Search::speaker(&fitting, asked) } else { question.rater.unwrap_or(Rater::Imdb) };
        let best = self.sorted(&fitting, Some(rater), asked);
        let least = if !is_person && question.rater.is_some() && rater != Rater::Imdb { Answers::ENOUGH } else { 1 };
        if best.len() >= least { return First::Found(Some(self.part(Some(rater), &best, asked))) }
        if rater != Rater::Imdb { return First::NotEnough((!best.is_empty()).then(|| self.part(Some(rater), &best, asked)), rater) }
        First::Found(self.critics(&fitting, asked))
    }

    /// The few that it has are still what was asked for.
    fn second(&self, known: &All, best: Option<Part>) -> Option<Part> {
        let (fitting, asked) = (self.fitting(known), Asked::default());
        let others = self.sorted(&fitting, Some(Rater::Imdb), &asked);
        if !others.is_empty() { return Some(self.part(Some(Rater::Imdb), &others, &asked)) }
        best.or_else(|| self.critics(&fitting, &asked))
    }

    /// Without a connection only the critics' scores are here.
    fn critics(&self, fitting: &[&Known], asked: &Asked) -> Option<Part> {
        [Rater::Metacritic, Rater::Tomatoes].into_iter().find_map(|rater| {
            let best = self.sorted(fitting, Some(rater), asked);
            (!best.is_empty()).then(|| self.part(Some(rater), &best, asked))
        })
    }

    /// Nobody was named, so it goes by whoever has rated nearly all of someone's titles.
    fn speaker(titles: &[&Known], asked: &Asked) -> Rater {
        let count = |rater: Rater| titles.iter().filter(|title| title.score_with(rater, also(asked, title)).is_some()).count();
        let (imdb, metacritic, tomatoes) = (count(Rater::Imdb), count(Rater::Metacritic), count(Rater::Tomatoes));
        if imdb * 10 >= metacritic.max(tomatoes) * 7 { return Rater::Imdb }
        if metacritic * 10 >= tomatoes * 7 { Rater::Metacritic } else { Rater::Tomatoes }
    }

    fn part(&self, rater: Option<Rater>, titles: &[&Known], asked: &Asked) -> Part {
        let most = self.question.count.unwrap_or(Answers::USUAL).min(Answers::MOST);
        let entries = titles.iter().take(most).map(|title| Entry { poster: title.poster(), value: self.value(title, rater, asked) }).collect();
        Part { r#type: self.r#type, rater, entries }
    }

    fn fitting<'a>(&self, known: &'a All) -> Vec<&'a Known> {
        let codes = FactTable::codes(&self.question.findings.countries);
        known.values().filter(|title| title.fact.r#type == self.r#type && self.fits(title, &self.question.findings, &codes) && title.is_out(&self.day)).collect()
    }

    /// - `codes`: of the countries that were named.
    fn fits(&self, title: &Known, findings: &Findings, codes: &[&str]) -> bool {
        let (fact, listed) = (&*title.fact, title.listed.as_ref());
        if !findings.genres.iter().all(|genre| fact.genres.iter().any(|one| one == *genre) || listed.is_some_and(|listed| listed.genres.iter().any(|one| one == *genre))) { return false }
        if let Some(years) = &findings.years && !fact.year.or_else(|| listed?.year()).is_some_and(|year| years.contains(&year)) { return false }
        if !findings.countries.is_empty() && !fact.countries.iter().any(|country| codes.iter().any(|code| country == code)) { return false }
        if let Some(longest) = findings.longest && self.r#type == HomePlan::FILMS && !title.minutes().is_some_and(|minutes| (41..=longest).contains(&minutes)) { return false }
        if findings.prize && !(fact.oscars > 0 || fact.emmys > 0 || listed.is_some_and(|listed| listed.has_won("Oscar") || listed.has_won("Emmy"))) { return false }
        if findings.themes.is_empty() && findings.topics.is_empty() { return true }
        let story = listed.map_or_else(|| Cow::Owned(AlikeTitle {
            id: fact.id.to_string(), r#type: fact.r#type.to_string(), name: fact.name.to_string(), release: fact.year.map(|year| year.to_string()), ..AlikeTitle::default()
        }), Cow::Borrowed);
        findings.themes.iter().all(|words| story.speaks(words)) && findings.topics.iter().all(|topic| topic.takes(&story, topic.is_known_to((self.table)(), &story.id)))
    }

    fn sorted<'a>(&self, titles: &[&'a Known], rater: Option<Rater>, asked: &Asked) -> Vec<&'a Known> {
        let question = &*self.question;
        match question.order {
            QuestionOrder::Rating => {
                let Some(rater) = rater else { return Vec::new() };
                let findings = &question.findings;
                // A handful of votes can put anything at the top.
                let is_narrow = findings.says_which() || findings.years.is_some() || !findings.countries.is_empty() || question.name.is_some();
                let mut least = if is_narrow { votes(rater) / 10.0 } else { votes(rater) };
                let rated: Vec<(&Known, f64)> = titles.iter().filter_map(|title| Some((*title, title.score_with(rater, also(asked, title))?))).collect();
                loop {
                    let found: Vec<(&Known, f64)> =
                        rated.iter().filter(|(title, _)| of(&title.votes, rater).map_or(title.is_well_known, |count| count as f64 >= least)).copied().collect();
                    if found.len() >= Answers::ENOUGH || least < 1.0 { return self.ordered(if found.is_empty() { rated } else { found }) }
                    least /= 2.0;
                }
            }
            // Films of a minute from the beginning of cinema aren't what anyone means.
            QuestionOrder::Length => self.ordered_by(titles, |title| {
                if self.r#type == HomePlan::SERIES { title.fact.seasons } else { title.minutes().filter(|minutes| *minutes >= 40) }.map(|number| number as f64)
            }),
            QuestionOrder::Day => self.ordered_by(titles, |title| {
                let digits = |day: &String| day.chars().filter(char::is_ascii_digit).collect::<String>().parse::<f64>().ok();
                title.day.as_ref().and_then(digits).or_else(|| title.fact.year.map(|year| (year * 10_000) as f64))
            }),
            QuestionOrder::BestPicture => self.ordered_by(titles, |title| title.fact.year.filter(|_| title.fact.is_best_picture).map(|year| year as f64)),
            QuestionOrder::Oscars => self.ordered_by(titles, |title| (title.fact.oscars > 0).then_some(title.fact.oscars as f64)),
            QuestionOrder::Emmys => self.ordered_by(titles, |title| (title.fact.emmys > 0).then_some(title.fact.emmys as f64)),
            QuestionOrder::Money => self.ordered_by(titles, |title| title.fact.money),
            QuestionOrder::Fame => self.ordered_by(titles, |title| Some(title.listed.as_ref().map_or(title.fact.fame as f64, |listed| listed.trend.unwrap_or(0) as f64 + 1000.0))),
        }
    }

    fn ordered_by<'a>(&self, titles: &[&'a Known], number: impl Fn(&Known) -> Option<f64>) -> Vec<&'a Known> {
        self.ordered(titles.iter().filter_map(|title| Some((*title, number(title)?))).collect())
    }

    /// Of two that are even the better known one comes first.
    fn ordered<'a>(&self, mut titles: Vec<(&'a Known, f64)>) -> Vec<&'a Known> {
        let is_highest = self.question.is_highest;
        titles.sort_unstable_by(|(one, value), (other, next)| {
            if is_highest { next.total_cmp(value) } else { value.total_cmp(next) }.then_with(|| other.fact.fame.cmp(&one.fact.fame)).then_with(|| one.fact.id.cmp(&other.fact.id))
        });
        titles.into_iter().map(|(title, _)| title).collect()
    }

    fn value(&self, title: &Known, rater: Option<Rater>, asked: &Asked) -> Option<String> {
        let fact = &*title.fact;
        match self.question.order {
            QuestionOrder::Rating => rater.and_then(|rater| title.score_with(rater, also(asked, title)).map(|value| rater.text(value))),
            QuestionOrder::Length if self.r#type == HomePlan::SERIES => fact.seasons.map(|seasons| tr!("%lld seasons", count = seasons)),
            QuestionOrder::Length => title.minutes().map(HomeWords::length),
            QuestionOrder::Day => title.day.as_ref().map(|day| day.chars().take(4).collect()).or_else(|| fact.year.map(|year| year.to_string())),
            QuestionOrder::BestPicture => fact.year.map(|year| year.to_string()),
            QuestionOrder::Oscars => Some(tr!("%lld Oscars", count = fact.oscars)),
            QuestionOrder::Emmys => Some(tr!("%lld Emmys", count = fact.emmys)),
            QuestionOrder::Money => fact.money.map(Answers::money),
            QuestionOrder::Fame => None,
        }
    }
}

fn also<'a>(asked: &'a Asked, title: &Known) -> &'a [(Rater, f64)] { if asked.is_empty() { &[] } else { asked.get(&*title.fact.id).map_or(&[], Vec::as_slice) } }
