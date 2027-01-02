//! Which rows Home can fill by itself.

use crate::taste::{Lately, Mood, TasteOrder, TastePlace};
use crate::title::{AlikeGenres, AlikeOrder, AlikeTitle, PopularPage};
use pplay_base::{InWords, tr, tr_known, tr_str};
use rustc_hash::FxHashSet;
use std::cmp::Reverse;
use std::ops::RangeInclusive;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Way {
    /// What fits all of the rules below.
    #[default]
    Fitting,
    /// What is most like a title.
    Like(Box<AlikeTitle>),
    /// The same, for one of those that the viewer has seen. Which one is only known once the lists are there.
    LikeSeen(usize),
    /// Films with someone who is in many of them, or who made many.
    Person(usize),
    /// The best for the viewer of all that there is.
    Picks,
    /// What most people in the viewer's country watch this week.
    Chart,
    /// What belongs together because it feels alike.
    Mood(Mood),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order { #[default] Usual, Trend, Rating }

/// A row that Home can fill by itself: which lists it looks in, and what it takes from them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HomeIdea {
    pub id: String,
    /// Empty where it is only known later.
    pub name: String,
    pub pages: Vec<PopularPage>,
    pub way: Way,
    /// All of them.
    pub genres: Vec<&'static str>,
    pub years: Option<RangeInclusive<i64>>,
    /// One of them.
    pub countries: Vec<&'static str>,
    /// One that it won, such as "Oscar".
    pub prize: Option<&'static str>,
    /// One of them in the name or the story.
    pub words: Vec<&'static str>,
    /// And one of each of these.
    pub also_words: Vec<&'static [&'static str]>,
    pub longest: Option<i64>,
    pub rating: Option<f64>,
    /// Good, but not so good that everyone knows it, few people watch it now, and it hasn't won much.
    pub is_hidden: bool,
    pub order: Order,
}

impl HomeIdea {
    pub fn takes(&self, title: &AlikeTitle, usual_trend: i64) -> bool {
        if !self.has_genres(title) { return false }
        if let Some(years) = &self.years && !title.year().is_some_and(|year| years.contains(&year)) { return false }
        if !self.countries.is_empty() && !title.country.as_deref().is_some_and(|country| self.countries.contains(&country)) { return false }
        if self.prize.is_some_and(|prize| !title.has_won(prize)) { return false }
        if let Some(longest) = self.longest && !title.minutes.is_some_and(|minutes| minutes > 40 && minutes <= longest) { return false }
        let has = title.rating.unwrap_or(0.0);
        if self.rating.is_some_and(|rating| has < rating) { return false }
        if self.is_hidden && !(title.trend.is_some_and(|trend| trend <= usual_trend) && title.wins() < 40
            && self.rating.is_some_and(|rating| has < rating + 0.9)) { return false }
        (self.words.is_empty() || title.speaks(&self.words)) && self.also_words.iter().all(|words| title.speaks(words))
    }

    pub fn has_genres(&self, title: &AlikeTitle) -> bool { self.genres.iter().all(|genre| title.genres.iter().any(|one| one == genre)) }

    /// Those of these titles that it takes, in its order.
    /// - `day`: as "2026-12-26". What isn't out by then can't be watched.
    pub fn fitting<'a>(&self, titles: impl IntoIterator<Item = &'a AlikeTitle>, day: &str) -> Vec<&'a AlikeTitle> {
        let mut out: Vec<&AlikeTitle> = titles.into_iter().filter(|title| AlikeOrder::is_out(title, day)).collect();
        let mut trends: Vec<i64> = out.iter().filter_map(|title| title.trend).collect();
        let middle = trends.len() / 2;
        let usual = if trends.is_empty() { 0 } else { *trends.select_nth_unstable(middle).1 };
        out.retain(|title| self.takes(title, usual));
        // The highest first. Those that are even stay in their order.
        match self.order {
            Order::Usual => {}
            Order::Trend => out.sort_by_key(|title| Reverse(title.trend.unwrap_or(0))),
            Order::Rating => out.sort_by(|one, other| other.rating.unwrap_or(0.0).total_cmp(&one.rating.unwrap_or(0.0))),
        }
        out
    }

    pub fn watched(title: &AlikeTitle) -> HomeIdea { HomeIdea::like(format!("like/{}", title.id), tr!("Because you watched %@", title.name), title) }
    pub fn loved(title: &AlikeTitle) -> HomeIdea { HomeIdea::like(HomeIdea::loved_id(&title.id), tr!("Because you loved %@", title.name), title) }
    pub fn liked(title: &AlikeTitle) -> HomeIdea { HomeIdea::like(format!("liked/{}", title.id), tr!("Because you liked %@", title.name), title) }
    fn like(id: String, name: String, title: &AlikeTitle) -> HomeIdea { HomeIdea { id, name, way: Way::Like(Box::new(title.clone())), ..HomeIdea::default() } }
    pub fn mood(mood: Mood) -> HomeIdea { HomeIdea { id: format!("mood/{}", mood.key), name: mood.name.into(), way: Way::Mood(mood), ..HomeIdea::default() } }
    pub fn loved_id(id: &str) -> String { format!("loved/{id}") }
}

impl AlikeTitle {
    /// A title as this row would have them.
    pub fn of_idea(idea: &HomeIdea) -> AlikeTitle {
        AlikeTitle {
            r#type: idea.pages.first().map_or(HomePlan::FILMS, |page| page.r#type).into(),
            release: idea.years.as_ref().map(|years| ((years.start() + years.end()) / 2).to_string()),
            genres: idea.genres.iter().map(|genre| (*genre).into()).collect(), country: idea.countries.first().map(|country| (*country).into()),
            ..AlikeTitle::default()
        }
    }

    /// Of all prizes together.
    pub fn wins(&self) -> i64 {
        let Some(awards) = self.awards.as_deref() else { return 0 };
        // The digits right before the word.
        awards.match_indices(" win").find_map(|(at, _)| awards[..at].rsplit(|letter: char| !letter.is_ascii_digit()).next()?.parse().ok()).unwrap_or(0)
    }

    /// Also with an "s" at the end. Of a long word its beginning is enough, and more than one word has to be there as it is.
    pub fn speaks(&self, words: &[&str]) -> bool {
        let text = [self.name.as_str(), " ", self.about.as_deref().unwrap_or_default()].concat().to_lowercase();
        let has = |said: &str, word: &str| said.strip_prefix(word).is_some_and(|rest| rest.is_empty() || rest == "s" || word.chars().count() > 5);
        text.split(|letter: char| !letter.is_alphabetic()).filter(|said| !said.is_empty()).any(|said| words.iter().any(|word| has(said, word)))
            || words.iter().any(|word| word.contains(' ') && text.contains(word))
    }
}

pub struct Theme { pub id: &'static str, films: fn() -> &'static str, series: fn() -> &'static str, pub words: &'static [&'static str] }

impl Theme { pub fn name(&self, r#type: &str) -> &'static str { if r#type == HomePlan::FILMS { (self.films)() } else { (self.series)() } } }

#[derive(Debug)]
pub struct Place { pub word: &'static str, pub countries: &'static [&'static str] }

macro_rules! themes {
    ($(($id:literal, $films:literal, $series:literal, [$($word:literal),* $(,)?]),)*) => {
        &[$(Theme { id: $id, films: || tr_str!($films), series: || tr_str!($series), words: &[$($word),*] }),*]
    };
}

macro_rules! places { ($(($word:literal, [$($country:literal),*]),)*) => { &[$(Place { word: $word, countries: &[$($country),*] }),*] }; }

/// Which rows Home makes, in order: a few that everyone knows first, and then hundreds, in another order every day.
pub struct HomePlan;

type MakesIdea = fn(&AlikeTitle) -> HomeIdea;

/// What the rows are made for.
pub struct PlanFor<'a> {
    /// One of the two types, or `None` for both.
    pub only: Option<&'static str>,
    /// What the viewer is in the middle of.
    pub watching: &'a [AlikeTitle],
    /// What they said was good. Some of it gets rows, and others of it on another day.
    pub loved: &'a [AlikeTitle],
    /// What was good enough for one thumb. It takes turns with the others.
    pub liked: &'a [AlikeTitle],
    /// What they have watched to its end lately.
    pub finished: &'a Lately,
    /// Decides which rows come early.
    pub taste: &'a TasteOrder,
    /// As "2026-12-26".
    pub day: &'a str,
    /// Another one gives the rows of the same day in another order.
    pub seed: &'a str,
}

impl HomePlan {
    pub const FILMS: &'static str = "movie";
    pub const SERIES: &'static str = "series";

    pub fn ideas(of: PlanFor) -> Vec<HomeIdea> {
        let PlanFor { only, watching, loved, liked, finished, taste, day, seed } = of;
        let (mut dice, mut others) = (Dice::new(seed), Dice::new(&format!("{seed}/loved")));
        let watched: Vec<HomeIdea> = watching.iter().map(HomeIdea::watched).collect();
        // A film can be in both: in PPlay and on Letterboxd.
        let mut had: FxHashSet<&str> = watching.iter().map(|title| title.id.as_str()).collect();
        let (loved, liked) = (loved.iter().map(|title| (title, HomeIdea::loved as MakesIdea)), liked.iter().map(|title| (title, HomeIdea::liked as _)));
        let mut favourites: Vec<HomeIdea> = Vec::new();
        let mut all: Vec<(&AlikeTitle, MakesIdea)> = Vec::new();
        for (title, idea) in loved.chain(liked) { if had.insert(&title.id) { all.push((title, idea)) } }
        all.truncate(60);
        others.shuffle(&mut all);
        favourites.extend(all.into_iter().take(20).map(|(title, idea)| idea(title)));
        // "And now?" is what someone asks right after the end.
        let ended: Vec<&AlikeTitle> = finished.titles.iter().filter(|title| !had.contains(title.id.as_str())).collect();
        let first = usize::from(ended.first().map(|title| &title.id) == finished.just_now.as_ref()).min(ended.len());
        let mut likes: Vec<HomeIdea> = ended[..first].iter().map(|title| HomeIdea::watched(title)).collect();
        // One of each in turn.
        let (mut watched, mut favourites) = (watched.into_iter(), favourites.into_iter());
        loop {
            let (one, other) = (watched.next(), favourites.next());
            if one.is_none() && other.is_none() { break }
            likes.extend(one.into_iter().chain(other));
        }
        likes.extend(ended[first..].iter().map(|title| HomeIdea::watched(title)));
        likes.extend((0..40).map(|place| HomeIdea {
            id: format!("seen/{place}"), pages: HomePlan::usual(only), way: Way::LikeSeen(place), ..HomeIdea::default()
        }));
        if let Some(only) = only { likes.retain(|idea| if let Way::Like(title) = &idea.way { title.r#type == only } else { true }) }
        let people = (0..60).map(|place| HomeIdea {
            id: format!("person/{place}"), pages: HomePlan::usual(only), way: Way::Person(place), ..HomeIdea::default()
        });

        let has_moods = !taste.table.titles.is_empty();
        let mut moods = if has_moods {
            early(Mood::all().into_iter().map(HomeIdea::mood).collect(), taste, &mut dice, |_| 0.0, |idea| {
                if let Way::Mood(mood) = &idea.way { taste.table.middle(mood.key) } else { None }
            })
        } else { Vec::new() };
        let (mut known, mut rest) = (known(only, day), many(only, has_moods));
        if taste.is_known {
            let ids: FxHashSet<String> = known.iter().map(|idea| idea.id.clone()).collect();
            known.append(&mut rest);
            rest = early(std::mem::take(&mut known), taste, &mut dice, |idea| if ids.contains(&idea.id) { 0.12 } else { 0.0 },
                         |idea| Some(taste.table.entry(&AlikeTitle::of_idea(idea)).place));
        } else {
            // Of someone new nothing is known, so it starts with what most people like.
            rest = early(rest, taste, &mut dice, |_| 0.0, |_| None);
            moods.sort_by_key(|idea| !BROAD.contains(&idea.id.trim_start_matches("mood/")));
        }
        // The best for the viewer, what everyone talks about, and then a mood in every second place as long as there are any.
        let mut ideas = vec![HomeIdea { id: "picks".into(), pages: HomePlan::usual(only), way: Way::Picks, ..HomeIdea::default() }, trending(only)];
        ideas.extend(season(only, day, has_moods));
        let mut mood = moods.into_iter();
        for idea in known.into_iter().chain(rest) {
            ideas.extend(mood.next());
            ideas.push(idea);
        }

        // One for the viewer comes third, and then every sixth. Someone's films come in between.
        let mut mixed = Vec::with_capacity(ideas.len() + 400);
        let (mut like, mut person) = (likes.into_iter(), people);
        for (place, idea) in ideas.into_iter().enumerate() {
            mixed.push(idea);
            if place % 5 == 1 { mixed.extend(like.next()) }
            if place > 12 && place % 7 == 3 { mixed.extend(person.next()) }
        }
        mixed
    }

    /// After all of those: further and further down each genre's list. It ends where the lists do.
    pub fn further(round: usize, only: Option<&'static str>) -> Vec<HomeIdea> {
        types(only).iter().flat_map(|r#type| genres(r#type).into_iter().map(move |genre| {
            let name = small(&HomePlan::name(genre, r#type));
            HomeIdea {
                id: format!("more/{type}/{genre}/{round}"), name: if round == 0 { tr!("More %@", name) } else { tr!("Even more %@", name) },
                pages: vec![PopularPage::new(r#type, genre, 3 + round)], genres: vec![genre], ..HomeIdea::default()
            }
        })).collect()
    }

    pub const THEMES: &'static [Theme] = themes![
        ("Heists and robberies", "Heists and robberies", "Series about heists", ["heist", "robber", "robbery", "robberies", "rob a", "thief", "thieves",
         "burglar"]),
        ("Spies and secret agents", "Spies and secret agents", "Spy series", ["spy", "spies", "cia", "mi6", "secret agent", "espionage", "undercover",
         "intelligence agent"]),
        ("Lost in space", "Lost in space", "Series set in space", ["outer space", "space", "astronaut", "spaceship", "galaxy", "galaxies", "distant planet"]),
        ("Vampires, zombies and werewolves", "Vampires, zombies and werewolves", "Vampire, zombie and werewolf series", ["vampire", "zombie", "werewolf",
         "werewolves", "undead"]),
        ("Detectives on the case", "Detectives on the case", "Detective series", ["detective", "sleuth", "investigator"]),
        ("Serial killers", "Serial killers", "Series about serial killers", ["serial killer", "murderer", "killer"]),
        ("Lawyers and courtrooms", "Lawyers and courtrooms", "Courtroom series", ["lawyer", "attorney", "courtroom", "on trial"]),
        ("Time travel", "Time travel", "Time travel series", ["time travel", "back in time", "time loop", "through time", "timeline", "time machine",
         "travels to the past"]),
        ("Hospitals and doctors", "Hospitals and doctors", "Medical series", ["hospital", "doctor", "surgeon", "medical", "nurse"]),
        ("School and college", "School and college", "School and college series", ["high school", "school", "college", "student", "teacher"]),
        ("Superheroes", "Superheroes", "Superhero series", ["superhero", "superpower", "avenger", "batman", "spider-man", "superman", "x-men", "mutant"]),
        ("Robots and artificial minds", "Robots and artificial minds", "Series about robots and AI", ["robot", "android", "cyborg", "artificial intelligence"]),
        ("Mobsters", "Mobsters", "Mobster series", ["mob", "mafia", "gangster", "cartel", "mob boss", "drug lord", "crime family"]),
        ("Kings, queens and thrones", "Kings, queens and thrones", "Series about kings and queens", ["throne", "kingdom", "royal family", "princess",
         "prince", "queen", "monarch"]),
        ("The end of the world", "The end of the world", "End-of-the-world series", ["apocalypse", "apocalyptic", "extinction", "pandemic",
         "end of the world", "survivor"]),
        ("Magic and witches", "Magic and witches", "Series full of magic", ["magic", "magical", "witch", "witches", "wizard", "sorcerer"]),
        ("Animals", "Animals", "Animal series", ["dog", "cat", "horse", "bear", "wolf", "wolves", "lion", "penguin", "animal"]),
        ("Revenge", "Revenge", "Revenge series", ["revenge", "vengeance", "avenge"]),
        ("Haunted houses and ghosts", "Haunted houses and ghosts", "Ghost series", ["haunted", "ghost", "supernatural", "demon", "demonic"]),
        ("Music and musicians", "Music and musicians", "Music series", ["music", "singer", "rock band", "concert", "musician", "songwriter"]),
        ("In New York", "In New York", "Series set in New York", ["new york", "manhattan", "brooklyn"]),
        ("At sea", "At sea", "Series set at sea", ["ship", "ocean", "pirate", "at sea", "submarine"]),
        ("Police and patrols", "Police and patrols", "Police series", ["police", "cop", "sheriff", "fbi", "police officer"]),
        ("Fighters and assassins", "Fighters and assassins", "Series about fighters and assassins", ["assassin", "hitman", "mercenary", "warrior", "samurai"]),
        ("Soldiers", "Soldiers", "Military series", ["soldier", "army", "world war", "battalion", "platoon"]),
        ("On the road", "On the road", "Road trip series", ["road trip", "cross-country", "journey across", "travel across"]),
        ("Weddings", "Weddings", "Wedding series", ["wedding", "bride", "groom", "honeymoon"]),
        ("In the kitchen", "In the kitchen", "Series for food lovers", ["chef", "restaurant", "cooking", "baker", "kitchen"]),
    ];

    pub const PLACES: &'static [Place] = places![
        ("British", ["United Kingdom"]), ("French", ["France"]), ("Japanese", ["Japan"]), ("Korean", ["South Korea"]), ("Spanish", ["Spain"]),
        ("German", ["Germany"]), ("Italian", ["Italy"]), ("Canadian", ["Canada"]), ("Australian", ["Australia"]), ("Indian", ["India"]),
        ("Nordic", ["Denmark", "Sweden", "Norway", "Finland", "Iceland"]), ("Chinese", ["China", "Hong Kong", "Taiwan"]), ("Irish", ["Ireland"]),
        ("Mexican", ["Mexico"]), ("Dutch", ["Netherlands"]), ("Turkish", ["Turkey", "Türkiye"]), ("Brazilian", ["Brazil"]), ("Polish", ["Poland"]),
    ];

    // Lists and names

    pub fn pages(r#type: &'static str, genres: &[&'static str], count: usize) -> Vec<PopularPage> {
        genres.iter().flat_map(|genre| (0..count).map(|number| PopularPage::new(r#type, genre, number))).collect()
    }

    /// The first pages have what everyone knows.
    pub fn farther_down(pages: &[PopularPage]) -> Vec<PopularPage> {
        pages.iter().flat_map(|page| (2..=4).map(|number| PopularPage::new(page.r#type, page.genre, number))).collect()
    }

    /// A few genres that have most of everything between them, so that the first rows don't ask for all of the lists.
    pub fn usual(only: Option<&'static str>) -> Vec<PopularPage> {
        types(only).iter().flat_map(|r#type| HomePlan::pages(r#type, if *r#type == HomePlan::FILMS {
            &["Action", "Comedy", "Drama", "Horror", "Animation", "Romance", "Sci-Fi", "Family"]
        } else { &["Drama", "Comedy", "Crime", "Animation", "Mystery", "Sci-Fi", "Action"] }, 1)).collect()
    }

    /// "Comedies", or "Comedy series".
    pub fn name(genre: &str, r#type: &str) -> String {
        if r#type == HomePlan::FILMS {
            return match genre {
                "Animation" => tr!("Animated films"),
                "Biography" => tr!("Biographies"),
                "Comedy" => tr!("Comedies"),
                "Documentary" => tr!("Documentaries"),
                "Drama" => tr!("Dramas"),
                "History" => tr!("Historical films"),
                "Mystery" => tr!("Mysteries"),
                "Romance" => tr!("Romantic films"),
                "Sci-Fi" => tr!("Sci-fi films"),
                "Sport" => tr!("Sports films"),
                "Thriller" => tr!("Thrillers"),
                "Western" => tr!("Westerns"),
                _ => tr!("%@ films", tr_known(genre)),
            }
        }
        match genre {
            "Animation" => tr!("Animated series"),
            "Biography" => tr!("Biographical series"),
            "History" => tr!("Historical series"),
            "Romance" => tr!("Romantic series"),
            "Sci-Fi" => tr!("Sci-fi series"),
            "Sport" => tr!("Sports series"),
            "Reality-TV" => tr!("Reality TV"),
            "Talk-Show" => tr!("Talk shows"),
            "Game-Show" => tr!("Game shows"),
            _ => tr!("%@ series", tr_known(genre)),
        }
    }
}

/// What the viewer likes comes earlier, and chance has as much to say, so that every day has other rows. What goes against their
/// taste waits behind everything else.
fn early(
    mut ideas: Vec<HomeIdea>, taste: &TasteOrder, dice: &mut Dice, more: impl Fn(&HomeIdea) -> f64, place: impl Fn(&HomeIdea) -> Option<TastePlace>,
) -> Vec<HomeIdea> {
    dice.shuffle(&mut ideas);
    let mut scored: Vec<(bool, f64, HomeIdea)> = ideas.into_iter().map(|idea| {
        let fit = if taste.is_known { place(&idea).map_or(0.0, |place| taste.fit(&place)) } else { 0.0 };
        (fit < 0.0, fit + more(&idea) + dice.number(0.35), idea)
    }).collect();
    scored.sort_by(|one, other| one.0.cmp(&other.0).then_with(|| other.1.total_cmp(&one.1)));
    scored.into_iter().map(|one| one.2).collect()
}

// Those that everyone knows

/// The moods that most people like.
const BROAD: [&str; 12] = ["twists", "crimecapers", "familyfilms", "warmcomedy", "space", "prestigecop", "romcoms", "superheroes", "mysterybox", "fantasyepic",
                           "inspiring", "actionfast"];

fn trending(only: Option<&'static str>) -> HomeIdea {
    HomeIdea { id: "trending".into(), name: tr!("Trending now"), pages: HomePlan::usual(only), way: Way::Chart, order: Order::Trend, ..HomeIdea::default() }
}

/// One that everyone knows, from a few genres or from all of them.
/// - `genres`: empty for all of them.
fn idea(
    id: &str, name: String, r#type: &'static str, genres: &[&'static str], only: Option<&'static str>, change: impl FnOnce(&mut HomeIdea),
) -> Option<HomeIdea> {
    if only.is_some_and(|only| only != r#type) { return None }
    let pages = if genres.is_empty() { HomePlan::usual(Some(r#type)) } else { HomePlan::pages(r#type, genres, 1) };
    let mut idea = HomeIdea { id: id.into(), name, pages, order: Order::Trend, ..HomeIdea::default() };
    change(&mut idea);
    Some(idea)
}

fn season(only: Option<&'static str>, day: &str, has_moods: bool) -> Option<HomeIdea> {
    let today = day.get(day.len().checked_sub(5)?..)?;
    match () {
        () if ("11-20"..="12-26").contains(&today) && has_moods => Some(HomeIdea::mood(Mood::christmas())),
        () if ("11-20"..="12-26").contains(&today) => idea("christmas", tr!("Christmas films"), HomePlan::FILMS, &[], only, |idea| {
            idea.words = vec!["christmas", "santa", "xmas", "grinch", "scrooge"]
        }),
        () if ("10-10"..="10-31").contains(&today) => idea("halloween", tr!("For Halloween"), HomePlan::FILMS, &["Horror"], only, |_| {}),
        () if ("02-07"..="02-14").contains(&today) => idea("valentine", tr!("For Valentine’s Day"), HomePlan::FILMS, &["Romance"], only, |idea| {
            idea.genres = vec!["Romance"]
        }),
        _ => None,
    }
}

fn known(only: Option<&'static str>, day: &str) -> Vec<HomeIdea> {
    let (films, series) = (HomePlan::FILMS, HomePlan::SERIES);
    let year: i64 = day.get(..4).and_then(|year| year.parse().ok()).unwrap_or(2026);
    let hidden = |rating: f64| move |idea: &mut HomeIdea| {
        (idea.is_hidden, idea.rating, idea.order) = (true, Some(rating), Order::Rating);
        idea.pages = HomePlan::farther_down(&idea.pages);
    };
    let crime = HomeIdea {
        id: "crime".into(), name: tr!("True crime"), pages: types(only).iter().flat_map(|r#type| HomePlan::pages(r#type, &["Documentary"], 1)).collect(),
        genres: vec!["Documentary", "Crime"], order: Order::Trend, ..HomeIdea::default()
    };
    [
        // The lists of popular series hardly have any. With this order those of the table come too.
        idea("retro", tr!("Retro TV"), series, &[], only, |idea| (idea.years, idea.order) = (Some(1950..=1994), Order::Usual)),
        idea("hidden/movie", tr!("Hidden gems"), films, &["Drama", "Comedy", "Thriller", "Sci-Fi"], only, hidden(7.1)),
        idea("acclaimed/series", tr!("Top rated series"), series, &[], only, |idea| idea.rating = Some(8.6)),
        idea("oscar", tr!("Oscar winners"), films, &[], only, |idea| idea.prize = Some("Oscar")),
        idea("anime", tr!("Anime"), series, &["Animation"], only, |idea| (idea.genres, idea.countries) = (vec!["Animation"], vec!["Japan"])),
        idea("eighties", tr!("80s and 90s films"), films, &[], only, |idea| idea.years = Some(1980..=1999)),
        Some(crime),
        idea("new/series", tr!("New series this year"), series, &[], only, |idea| idea.years = Some(year..=year)),
        idea("short", tr!("Films under 90 minutes"), films, &[], only, |idea| idea.longest = Some(90)),
        idea("emmy", tr!("Emmy winners"), series, &[], only, |idea| idea.prize = Some("Emmy")),
        idea("romcom", tr!("Romantic comedies"), films, &["Romance"], only, |idea| idea.genres = vec!["Romance", "Comedy"]),
        idea("british", tr!("British series"), series, &[], only, |idea| idea.countries = vec!["United Kingdom"]),
        idea("new/movie", tr!("New films this year"), films, &[], only, |idea| idea.years = Some(year..=year)),
        idea("korean", tr!("Korean series"), series, &["Drama", "Romance", "Thriller", "Reality-TV", "Fantasy"], only,
             |idea| idea.countries = vec!["South Korea"]),
        idea("acclaimed/movie", tr!("Top rated films"), films, &[], only, |idea| idea.rating = Some(8.2)),
        idea("hidden/series", tr!("Series you may have missed"), series, &["Drama", "Comedy", "Crime", "Sci-Fi"], only, hidden(7.7)),
        idea("family", tr!("For the whole family"), films, &["Family", "Animation"], only, |idea| (idea.genres, idea.rating) = (vec!["Family"], Some(7.0))),
        idea("classics", tr!("Classics"), films, &[], only, |idea| idea.years = Some(1920..=1969)),
    ].into_iter().flatten().collect()
}

// The many

type Pair = ([&'static str; 2], fn() -> &'static str);

macro_rules! pairs { ($(($one:literal, $other:literal, $name:literal),)*) => { &[$(([$one, $other], || tr_str!($name))),*] }; }

const PAIRS_OF_FILMS: &[Pair] = pairs![
    ("Action", "Comedy", "Action comedies"), ("Crime", "Thriller", "Crime thrillers"), ("Horror", "Sci-Fi", "Sci-fi horror"),
    ("Horror", "Comedy", "Horror comedies"), ("Crime", "Comedy", "Crime comedies"), ("Sci-Fi", "Action", "Sci-fi action"),
    ("Fantasy", "Adventure", "Fantasy adventures"), ("Mystery", "Thriller", "Mysteries that keep you guessing"),
    ("Biography", "Sport", "True sports stories"), ("War", "Drama", "War dramas"), ("Romance", "Drama", "Romantic dramas"),
    ("History", "Drama", "Historical dramas"), ("Animation", "Family", "Animated family films"),
    ("Animation", "Comedy", "Animated comedies"), ("Documentary", "History", "Documentaries about history"),
    ("Sport", "Documentary", "Sports documentaries"), ("Action", "Thriller", "Action thrillers"), ("Sport", "Comedy", "Sports comedies"),
    ("Horror", "Mystery", "Horror mysteries"), ("Fantasy", "Romance", "Fantasy romances"), ("Biography", "Crime", "Real-life criminals"),
    ("Sci-Fi", "Comedy", "Sci-fi comedies"), ("War", "History", "War stories from history"), ("Comedy", "Drama", "Bittersweet comedies"),
    ("Western", "Action", "Action-packed westerns"), ("Fantasy", "Horror", "Dark fantasy"),
    ("Sci-Fi", "Thriller", "Sci-fi thrillers"), ("Family", "Adventure", "Family adventures"), ("Biography", "Drama", "Based on real lives"),
];

const PAIRS_OF_SERIES: &[Pair] = pairs![
    ("Crime", "Drama", "Crime dramas"), ("Comedy", "Drama", "Comedy dramas"), ("Sci-Fi", "Drama", "Sci-fi dramas"),
    ("Crime", "Mystery", "Detectives and mysteries"), ("Animation", "Comedy", "Animated comedies"), ("Animation", "Action", "Animated action"),
    ("Fantasy", "Drama", "Fantasy dramas"), ("History", "Drama", "Historical dramas"), ("Horror", "Drama", "Horror dramas"),
    ("Crime", "Comedy", "Crime comedies"), ("Documentary", "History", "History documentaries"), ("Romance", "Comedy", "Romantic comedy series"),
    ("Romance", "Drama", "Romantic series"), ("Action", "Crime", "Action-packed crime series"), ("Sport", "Documentary", "Sports documentary series"),
    ("Mystery", "Thriller", "Mysteries that keep you guessing"), ("Fantasy", "Adventure", "Fantasy adventure series"),
    ("Animation", "Family", "Cartoons for the family"), ("Animation", "Fantasy", "Animated fantasy"), ("War", "Drama", "Series about war"),
];

/// The themes that no mood is about.
const WORDS_ALONE: [&str; 6] = ["Animals", "Revenge", "In New York", "At sea", "Police and patrols", "Weddings"];

const TIMES: [RangeInclusive<i64>; 5] = [1970..=1979, 1980..=1989, 1990..=1999, 2000..=2009, 2010..=2019];

/// In whole sentences, because in most languages the words stand in another order or change with each other.
fn name_from_time(name: &str, start: i64) -> String {
    match start {
        1970 => tr!("%@ from the 70s", name),
        1980 => tr!("%@ from the 80s", name),
        1990 => tr!("%@ from the 90s", name),
        2000 => tr!("%@ from the 2000s", name),
        _ => tr!("%@ from the 2010s", name),
    }
}

/// - `name`: as inside a sentence.
fn name_from_place(name: &str, place: &str) -> String {
    match place {
        "British" => tr!("British %@", name),
        "French" => tr!("French %@", name),
        "Japanese" => tr!("Japanese %@", name),
        "Korean" => tr!("Korean %@", name),
        "Spanish" => tr!("Spanish %@", name),
        "German" => tr!("German %@", name),
        "Italian" => tr!("Italian %@", name),
        "Canadian" => tr!("Canadian %@", name),
        "Australian" => tr!("Australian %@", name),
        "Indian" => tr!("Indian %@", name),
        "Nordic" => tr!("Nordic %@", name),
        "Chinese" => tr!("Chinese %@", name),
        "Irish" => tr!("Irish %@", name),
        "Mexican" => tr!("Mexican %@", name),
        "Dutch" => tr!("Dutch %@", name),
        "Turkish" => tr!("Turkish %@", name),
        "Brazilian" => tr!("Brazilian %@", name),
        "Polish" => tr!("Polish %@", name),
        _ => format!("{place} {name}"),
    }
}

/// - `has_moods`: then what they are about has no row by a few words of the stories too.
fn many(only: Option<&'static str>, has_moods: bool) -> Vec<HomeIdea> {
    let mut ideas = Vec::with_capacity(1500);
    for r#type in types(only).iter().copied() {
        let is_films = r#type == HomePlan::FILMS;
        for genre in genres(r#type) {
            let (name, id) = (HomePlan::name(genre, r#type), format!("{type}/{genre}"));
            let (one, all, small) = (HomePlan::pages(r#type, &[genre], 1), HomePlan::pages(r#type, &[genre], 3), small(&name));
            let idea = |rest: &str, name: String, pages: &[PopularPage]| HomeIdea {
                id: format!("{id}{rest}"), name, pages: pages.to_vec(), genres: vec![genre], ..HomeIdea::default()
            };
            ideas.push(idea("", name.clone(), &one));
            ideas.push(HomeIdea { order: Order::Trend, ..idea("/trend", tr!("%@ everyone is watching", name), &one) });
            if ["Talk-Show", "Game-Show"].contains(&genre) { continue }
            ideas.push(HomeIdea { rating: Some(if is_films { 7.8 } else { 8.3 }), ..idea("/rated", tr!("Highly rated %@", small), &all) });
            ideas.push(HomeIdea {
                rating: Some(if is_films { 7.0 } else { 7.6 }), is_hidden: true, order: Order::Rating,
                ..idea("/hidden", tr!("%@ you may have missed", name), &HomePlan::farther_down(&one))
            });
            ideas.push(HomeIdea { prize: Some(if is_films { "Oscar" } else { "Emmy" }), ..idea("/won", tr!("Award-winning %@", small), &all) });
            if is_films { ideas.push(HomeIdea { longest: Some(95), ..idea("/short", tr!("%@ under 95 minutes", name), &all) }) }
            ideas.push(HomeIdea { years: Some(1900..=1969), ..idea("/classic", tr!("Classic %@", small), &all) });
            for years in TIMES {
                let start = *years.start();
                ideas.push(HomeIdea { years: Some(years), ..idea(&format!("/{start}"), name_from_time(&name, start), &all) })
            }
            for place in HomePlan::PLACES {
                ideas.push(HomeIdea { countries: place.countries.to_vec(), ..idea(&format!("/{}", place.word), name_from_place(&small, place.word), &all) })
            }
        }
        ideas.extend((if is_films { PAIRS_OF_FILMS } else { PAIRS_OF_SERIES }).iter().map(|(genres, name)| HomeIdea {
            id: format!("{type}/{}", genres.join("+")), name: name().into(), pages: HomePlan::pages(r#type, genres, 2), genres: genres.to_vec(),
            ..HomeIdea::default()
        }));
        let usual = HomePlan::usual(Some(r#type));
        ideas.extend(HomePlan::THEMES.iter().filter(|theme| !has_moods || WORDS_ALONE.contains(&theme.id)).map(|theme| HomeIdea {
            id: format!("{type}/theme/{}", theme.id), name: theme.name(r#type).into(), pages: usual.clone(), words: theme.words.to_vec(), order: Order::Trend,
            ..HomeIdea::default()
        }));
        let whole = small(if is_films { tr_str!("Films") } else { tr_str!("Series") });
        ideas.extend(HomePlan::PLACES.iter().map(|place| HomeIdea {
            id: format!("{type}/place/{}", place.word), name: name_from_place(&whole, place.word), pages: usual.clone(), countries: place.countries.to_vec(),
            order: Order::Trend, ..HomeIdea::default()
        }));
    }
    ideas
}

fn types(only: Option<&'static str>) -> &'static [&'static str] {
    match only { None => &[HomePlan::FILMS, HomePlan::SERIES], Some(HomePlan::FILMS) => &[HomePlan::FILMS], Some(_) => &[HomePlan::SERIES] }
}

/// By their names, and those that only series have after the others.
fn genres(r#type: &str) -> Vec<&'static str> {
    let mut genres = AlikeGenres::LISTED.to_vec();
    genres.sort_unstable();
    if r#type == HomePlan::SERIES {
        let mut more = AlikeGenres::LISTED_FOR_SERIES;
        more.sort_unstable();
        genres.extend(more);
    }
    genres
}

/// Inside a sentence.
fn small(name: &str) -> String { if name == "Reality TV" { "reality TV".into() } else { name.in_sentence() } }

/// Throws the same on the same day, so that Home doesn't change each time it opens. What it makes of a throw is what Swift does with it, so both apps
/// have the same on the same day.
#[derive(Clone, Copy)]
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: &str) -> Dice { Dice(0xcbf2_9ce4_8422_2325).and(seed) }

    /// As if the seed went on with this.
    pub fn and(self, seed: &str) -> Dice { Dice(seed.bytes().fold(self.0, |state, byte| (state ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))) }

    /// Another one each time.
    pub fn by_chance() -> Dice {
        use std::hash::{BuildHasher, Hasher};
        Dice(std::hash::RandomState::new().build_hasher().finish())
    }

    pub fn throw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// Swift's `next(upperBound:)`
    fn below(&mut self, limit: u64) -> u64 {
        let mut product = u128::from(self.throw()) * u128::from(limit);
        if (product as u64) < limit {
            let least = limit.wrapping_neg() % limit;
            while (product as u64) < least { product = u128::from(self.throw()) * u128::from(limit) }
        }
        (product >> 64) as u64
    }

    /// From 0 to this, but not this: Swift's `Double.random(in:using:)`
    pub fn number(&mut self, limit: f64) -> f64 {
        loop {
            let number = limit * ((self.throw() & ((1 << 53) - 1)) as f64 * (f64::EPSILON / 2.0));
            if number < limit { return number }
        }
    }

    /// Swift's `randomElement(using:)`
    pub fn pick<T: Copy>(&mut self, all: &[T]) -> Option<T> { if all.is_empty() { None } else { all.get(self.below(all.len() as u64) as usize).copied() } }

    /// Swift's `shuffled(using:)`
    pub fn shuffle<T>(&mut self, list: &mut [T]) {
        for place in 0..list.len().saturating_sub(1) { list.swap(place, place + self.below((list.len() - place) as u64) as usize) }
    }
}
