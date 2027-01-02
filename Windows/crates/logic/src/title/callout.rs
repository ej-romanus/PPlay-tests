//! The one thing that speaks most for a title.

use super::{AlikeLibrary, AlikeTitle};
use crate::core::Episode;
use crate::platform::Later;
use crate::shell::TitleRef;
use pplay_base::{Date, Signal, clock, kept_enum, tr};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

kept_enum!(pub enum Prize { Oscar = "Oscar", Emmy = "Emmy" });

/// The one thing that speaks most for a title, as a line over its artwork.
#[derive(Clone, Debug, PartialEq)]
pub enum Callout {
    /// Among the ten that most people watch.
    Popular(i64, bool),
    /// "Comes out on March 14"
    Coming(String),
    Season(i64),
    Won(Prize, i64),
    Nominated,
    Rated,
    New,
}

/// What is known of a title for its callout.
#[derive(Clone, Copy, Default)]
pub struct CalloutTitle<'a> {
    /// When a film comes out that nobody can have yet. Whoever wants to see it needs that first.
    pub coming: Option<&'a str>,
    /// Its place in the charts.
    pub rank: Option<i64>,
    pub is_series: bool,
    pub episodes: &'a [Episode],
    /// With its prizes and IMDb's rating, as far as that is known.
    pub about: Option<&'a AlikeTitle>,
    pub rating: Option<f64>,
    /// It came out a short while ago.
    pub is_new: bool,
}

const HIGH_RATING: f64 = 8.5;
const SEASON_DAYS: f64 = 30.0;

impl Callout {
    pub fn best(title: CalloutTitle, now: Date) -> Option<Callout> {
        if let Some(coming) = title.coming { return Some(Callout::Coming(coming.to_owned())) }
        if let Some(rank) = title.rank { return Some(Callout::Popular(rank, title.is_series)) }
        if let Some(season) = Callout::new_season(title.episodes, now) { return Some(Callout::Season(season)) }
        if let Some(about) = title.about {
            for prize in Prize::ALL { if let Some(count) = about.count_of(prize.raw(), "Won ") { return Some(Callout::Won(*prize, count)) } }
            if about.count_of(Prize::Oscar.raw(), "Nominated for ").is_some() { return Some(Callout::Nominated) }
        }
        if title.rating.or(title.about.and_then(|about| about.rating)).is_some_and(|rating| rating >= HIGH_RATING) { return Some(Callout::Rated) }
        title.is_new.then_some(Callout::New)
    }

    /// The newest one, once its first episode came out. Of the first season everything is new.
    fn new_season(episodes: &[Episode], now: Date) -> Option<i64> {
        let season = |episode: &Episode| episode.season.unwrap_or(0);
        let firsts = episodes.iter().filter(|episode| episode.episode == Some(1) && !episode.upcoming && season(episode) > 1);
        // The first of two that are alike.
        let first = firsts.reduce(|best, one| if season(one) > season(best) { one } else { best })?;
        let age = now - first.released?;
        (0.0..=SEASON_DAYS * 24.0 * 60.0 * 60.0).contains(&age).then(|| season(first))
    }

    pub fn words(&self) -> String {
        match self {
            Callout::Popular(rank, true) => tr!("Number %@ in popular series", rank),
            Callout::Popular(rank, false) => tr!("Number %@ in popular films", rank),
            Callout::Coming(when) => when.clone(),
            Callout::Season(number) => tr!("Season %@ is out now", number),
            Callout::Won(Prize::Oscar, count) => tr!("Won %lld Oscars", count = *count),
            Callout::Won(Prize::Emmy, count) => tr!("Won %lld Emmys", count = *count),
            Callout::Nominated => tr!("Nominated for an Oscar"),
            Callout::Rated => tr!("Highly rated"),
            Callout::New => tr!("New"; "title"),
        }
    }

    /// The name of its picture among the icons. `None` for the one that has words on its tile.
    pub fn icon(&self) -> Option<&'static str> {
        match self {
            Callout::Popular(..) => None,
            Callout::Coming(_) => Some("calendar"),
            Callout::Season(_) => Some("tv"),
            Callout::Won(..) | Callout::Nominated => Some("trophy"),
            Callout::Rated => Some("star"),
            Callout::New => Some("bell"),
        }
    }
}

impl AlikeTitle {
    /// 6 for "Oscar" in "Won 6 Oscars. 177 wins", or in "Won 6 Oscars and 1 Emmy". Only the first sentence says it of single prizes.
    pub fn count_of(&self, prize: &str, after: &str) -> Option<i64> {
        let sentence = self.awards.as_deref().filter(|awards| awards.starts_with(after))?.split('.').next()?;
        let words: Vec<&str> = sentence.split(' ').collect();
        let place = words.iter().position(|word| word.starts_with(prize))?;
        // "1 Primetime Emmy"
        words[..place].iter().rev().find_map(|word| word.parse().ok())
    }
}

/// Finds out more about a title. It gives back what it got where nobody knows more.
pub type FindAbout = Rc<dyn Fn(AlikeTitle) -> Later<AlikeTitle>>;

/// What is known for that line about the titles that were looked at.
pub struct CalloutFacts {
    shown: Signal<FxHashMap<String, Arc<AlikeTitle>>>,
    late: RefCell<FxHashMap<String, Arc<AlikeTitle>>>,
    find: FindAbout,
}

pplay_base::shared!(CalloutFacts);

impl CalloutFacts {
    /// After this long the words over the artwork have settled, and one line more would move them. It is there the next time.
    pub const PATIENCE: Duration = Duration::from_secs(1);

    fn new() -> CalloutFacts { CalloutFacts::with(Rc::new(|title| Box::pin(async move { AlikeLibrary::shared().about(&title).await }))) }
    pub fn with(find: FindAbout) -> CalloutFacts { CalloutFacts { shown: Signal::default(), late: RefCell::default(), find } }

    pub fn shown(&self, id: &str) -> Option<Arc<AlikeTitle>> { self.shown.with(|shown| shown.get(id).cloned()) }

    fn show(&self, id: &str, about: Arc<AlikeTitle>) { self.shown.update(|shown| { shown.insert(id.to_owned(), about); }) }

    /// - `is_early`: its page still waits for the other words too.
    pub async fn ask(&self, title: &TitleRef, is_early: impl Fn() -> bool) { self.ask_within(title, CalloutFacts::PATIENCE, is_early).await }

    pub async fn ask_within(&self, title: &TitleRef, patience: Duration, is_early: impl Fn() -> bool) {
        if self.shown.peek_with(|shown| shown.contains_key(&title.id)) || title.r#type != "movie" && title.r#type != "series" { return }
        let late = self.late.borrow_mut().remove(&title.id);
        if let Some(known) = late { return self.show(&title.id, known) }
        let began = clock::now();
        let found = (self.find)(AlikeTitle { id: title.id.clone(), r#type: title.r#type.clone(), name: title.name.clone(), ..AlikeTitle::default() }).await;
        // Without a connection nothing is known, and it is worth another try.
        if found.awards.is_none() && found.rating.is_none() && found.day.is_none() { return }
        let found = Arc::new(found);
        if is_early() || clock::now() - began < patience { self.show(&title.id, found) }
            else { self.late.borrow_mut().insert(title.id.clone(), found); }
    }
}
