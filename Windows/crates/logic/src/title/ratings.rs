//! What sites think of films and series.

use crate::anime::{Fetch, Now};
use crate::core::Url;
use crate::people::Wikidata;
use crate::platform::{KeptFile, Later};
use crate::shell::TitleRef;
use pplay_base::dates::Date;
use pplay_base::exec::Sender;
use pplay_base::{blocking, channel, kept_enum, spawn};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// What a site thinks of a film or series, written as people know it from there.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Rating { pub site: RatingSite, pub value: String }

kept_enum!(
    /// In the order they are shown.
    pub enum RatingSite { Imdb = "imdb", Metacritic = "metacritic", RottenTomatoes = "rottenTomatoes", Letterboxd = "letterboxd" }
);

impl RatingSite {
    pub fn name(self) -> &'static str {
        match self {
            RatingSite::Imdb => "IMDb",
            RatingSite::Metacritic => "Metacritic",
            RatingSite::RottenTomatoes => "Rotten Tomatoes",
            RatingSite::Letterboxd => "Letterboxd",
        }
    }

    /// What MDBList calls them. The audiences' ratings have names of their own.
    fn source(self) -> &'static str {
        match self {
            RatingSite::Imdb => "imdb",
            RatingSite::Metacritic => "metacritic",
            RatingSite::RottenTomatoes => "tomatoes",
            RatingSite::Letterboxd => "letterboxd",
        }
    }
}

/// What a list of ratings is asked for.
pub trait Ratings {
    /// "82"
    fn metacritic(&self) -> Option<&str>;
    /// Those without a place beside the year.
    fn below(&self) -> impl Iterator<Item = &Rating>;
}

impl Ratings for [Rating] {
    fn metacritic(&self) -> Option<&str> { self.iter().find(|rating| rating.site == RatingSite::Metacritic).map(|rating| rating.value.as_str()) }
    fn below(&self) -> impl Iterator<Item = &Rating> { self.iter().filter(|rating| !matches!(rating.site, RatingSite::Imdb | RatingSite::Metacritic)) }
}

impl Rating {
    /// The site's own mark among the pictures. IMDb's is drawn, because it is lettering.
    pub fn mark(&self) -> Option<&'static str> {
        match self.site {
            RatingSite::Imdb => None,
            RatingSite::Metacritic => Some("mark-metacritic"),
            RatingSite::RottenTomatoes => {
                // Below 60% the site's tomato is a green splash.
                let digits = self.value.bytes().take_while(u8::is_ascii_digit).count();
                Some(if self.value[..digits].parse::<i64>().unwrap_or(0) < 60 { "mark-tomato-rotten" } else { "mark-tomato-fresh" })
            }
            RatingSite::Letterboxd => Some("mark-letterboxd"),
        }
    }

    /// The one that comes with a title's details. Add-ons write "8.4", "8.4/10" or nothing.
    pub fn imdb(text: Option<&str>) -> Option<Rating> {
        let value = written(text?.split('/').find(|part| !part.is_empty())?)?;
        (value > 0.0 && value <= 10.0).then(|| Rating { site: RatingSite::Imdb, value: short(value) })
    }

    /// The other sites' ratings out of an answer from MDBList, or `None` when it isn't an answer about a title.
    pub fn read(answer: &[u8]) -> Option<Vec<Rating>> {
        let title: Value = serde_json::from_slice(answer).ok()?;
        let entries = title.get("ratings")?.as_array()?;
        Some([RatingSite::Metacritic, RatingSite::RottenTomatoes, RatingSite::Letterboxd].into_iter().filter_map(|site| {
            let entry = entries.iter().find(|entry| entry["source"].as_str().is_some_and(|source| source.to_lowercase() == site.source()))?;
            Rating::text(site, number(&entry["value"]), number(&entry["score"]), number(&entry["votes"])).map(|value| Rating { site, value })
        }).collect())
    }

    /// `value` counts as the site does, `score` always to 100. Without votes, 0 means that there is no rating.
    fn text(site: RatingSite, value: Option<f64>, score: Option<f64>, votes: Option<f64>) -> Option<String> {
        let is_rated = votes.unwrap_or(0.0) > 0.0;
        let usable = |number: Option<f64>, top: f64| number.filter(|number| (*number > 0.0 || is_rated) && (0.0..=top).contains(number));
        match site {
            RatingSite::Imdb => usable(value, 10.0).map(short),
            RatingSite::Metacritic => usable(value, 100.0).or(usable(score, 100.0)).map(|score| format!("{}", score.round())),
            RatingSite::RottenTomatoes => usable(value, 100.0).or(usable(score, 100.0)).map(|score| format!("{}%", score.round())),
            RatingSite::Letterboxd => usable(value, 5.0).or(usable(score, 100.0).map(|score| score / 20.0)).map(short),
        }
    }
}

/// Numbers sometimes come as text, or as "N/A".
fn number(value: &Value) -> Option<f64> { value.as_f64().or_else(|| written(value.as_str()?)) }

fn written(text: &str) -> Option<f64> { text.trim().parse::<f64>().ok().filter(|number| number.is_finite()) }

fn short(value: f64) -> String { format!("{value:.1}") }

/// Metacritic's score of a title by its IMDb id, from somewhere that needs no key.
pub type OpenScore = Rc<dyn Fn(String) -> Later<Option<Rating>>>;

/// What MDBList says to a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAnswer { Works, Refused, Unreachable }

/// Asks MDBList for the ratings that don't come with a title, with the viewer's own key. Without one it asks MDBList nothing, and
/// an open list only for Metacritic's.
///
/// Whatever goes wrong only leaves ratings out. Neither the key nor an address with it is ever logged or kept.
#[derive(Clone)]
pub struct RatingsLibrary(Rc<Inner>);

type All = FxHashMap<String, Kept>;

#[derive(Serialize, Deserialize, Clone)]
struct Kept { ratings: Vec<Rating>, asked: Date }

struct Inner {
    file: Rc<KeptFile<All>>,
    key: Rc<dyn Fn() -> Option<String>>,
    fetch: Fetch,
    open_score: OpenScore,
    now: Now,
    kept: RefCell<Option<Arc<All>>>,
    /// Who waits for which title.
    asking: RefCell<FxHashMap<String, Vec<Sender<Option<Vec<Rating>>>>>>,
    refused: RefCell<Option<(String, Date)>>,
    /// Counts how often everything was forgotten, so that a late answer isn't kept after all.
    round: Cell<u32>,
}

impl RatingsLibrary {
    pub const LASTS: f64 = 7.0 * 24.0 * 60.0 * 60.0;
    /// For a title that has none yet.
    pub const EMPTY_LASTS: f64 = 24.0 * 60.0 * 60.0;
    /// After the key was refused or has no requests left.
    pub const REST: f64 = 15.0 * 60.0;

    pub fn with(file: PathBuf, key: Rc<dyn Fn() -> Option<String>>, fetch: Fetch, open_score: OpenScore, now: Now) -> RatingsLibrary {
        RatingsLibrary(Rc::new(Inner {
            file: KeptFile::new(file),
            key,
            fetch,
            open_score,
            now,
            kept: RefCell::default(),
            asking: RefCell::default(),
            refused: RefCell::default(),
            round: Cell::new(0),
        }))
    }

    /// Everything but IMDb's, which comes with the title.
    pub async fn ratings(&self, title: &TitleRef) -> Vec<Rating> {
        let mut ratings = self.listed(title).await;
        if ratings.metacritic().is_none() && kind(title).is_some() && let Some(score) = (self.0.open_score)(title.id.clone()).await { ratings.insert(0, score) }
        ratings
    }

    /// What MDBList has.
    async fn listed(&self, title: &TitleRef) -> Vec<Rating> {
        let (inner, id) = (&self.0, &title.id);
        let (Some(kind), Some(key)) = (kind(title), (inner.key)()) else { return Vec::new() };
        let now = (inner.now)();
        if let Some(known) = inner.saved().await.get(id)
            && now - known.asked < (if known.ratings.is_empty() { RatingsLibrary::EMPTY_LASTS } else { RatingsLibrary::LASTS })
        {
            return known.ratings.clone();
        }
        let is_asked = inner.asking.borrow().contains_key(id);
        if !is_asked && inner.refused.borrow().as_ref().is_some_and(|(refused, until)| *refused == key && now < *until) { return Vec::new() }
        let Some(address) = address(&format!("imdb/{kind}/{id}"), &key) else { return Vec::new() };
        let (sender, mut answers) = channel();
        inner.asking.borrow_mut().entry(id.clone()).or_default().push(sender);
        if !is_asked {
            let (inner, id, round) = (inner.clone(), id.clone(), inner.round.get());
            spawn(async move {
                let ratings = inner.ask(address, key).await;
                if round != inner.round.get() { return }
                if let Some(ratings) = &ratings { inner.keep(ratings.clone(), &id).await }
                for one in inner.asking.borrow_mut().remove(&id).into_iter().flatten() { one.send(ratings.clone()) }
            });
        }
        answers.next().await.flatten().unwrap_or_default()
    }

    /// For when the key is taken away.
    pub fn forget(&self) {
        let inner = &self.0;
        inner.round.set(inner.round.get() + 1);
        *inner.kept.borrow_mut() = Some(Arc::default());
        // Whoever waits hears that nothing comes.
        inner.asking.borrow_mut().clear();
        *inner.refused.borrow_mut() = None;
        inner.file.remove();
    }

    /// Asks once whether a key is good, without naming a title.
    pub async fn check(&self, key: &str) -> KeyAnswer {
        let Some(address) = address("user", key) else { return KeyAnswer::Unreachable };
        match (self.0.fetch)(address).await.map(|answer| answer.0) {
            // Good, but used up for today.
            Some(200..300 | 429) => KeyAnswer::Works,
            Some(401 | 403) => KeyAnswer::Refused,
            _ => KeyAnswer::Unreachable,
        }
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) { self.0.file.flush().await }
}

impl Inner {
    async fn ask(&self, address: Url, key: String) -> Option<Vec<Rating>> {
        let (status, answer) = (self.fetch)(address).await?;
        match status {
            200..300 => return blocking(move || Rating::read(&answer)).await,
            401 | 403 | 429 => *self.refused.borrow_mut() = Some((key, (self.now)() + RatingsLibrary::REST)),
            _ => {}
        }
        None
    }

    async fn saved(&self) -> Arc<All> {
        if let Some(kept) = &*self.kept.borrow() { return kept.clone() }
        let mut stored = self.file.read().await.unwrap_or_default();
        let now = (self.now)();
        stored.retain(|_, kept| now - kept.asked < RatingsLibrary::LASTS);
        self.kept.borrow_mut().get_or_insert(Arc::new(stored)).clone()
    }

    async fn keep(&self, ratings: Vec<Rating>, id: &str) {
        drop(self.saved().await);
        let mut kept = self.kept.borrow_mut();
        let Some(kept) = kept.as_mut() else { return };
        Arc::make_mut(kept).insert(id.to_owned(), Kept { ratings, asked: (self.now)() });
        self.file.write(kept.clone());
    }
}

/// Only IMDb's own ids are sent. An add-on's can say more about the viewer.
fn kind(title: &TitleRef) -> Option<&'static str> {
    if !Wikidata::is_title(&title.id) { return None }
    match title.r#type.as_str() { "movie" => Some("movie"), "series" => Some("show"), _ => None }
}

fn address(path: &str, key: &str) -> Option<Url> {
    if key.is_empty() {
        return None;
    }
    let key: String = key
        .bytes()
        .map(|byte| if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") })
        .collect();
    Url::parse(&format!("https://api.mdblist.com/{path}?apikey={key}")).ok()
}
