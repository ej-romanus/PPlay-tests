//! Knows what the viewer likes, and what they have seen enough of.

use super::{Sign, Taste, TasteOrder, TasteTable};
use crate::core::{Core, KeptTitle, PastEntry, Poster, WatchedPast};
use crate::home::{Charts, HomeDay, HomeKind, Opinions, Thumb, Unwanted};
use crate::letterboxd::Letterboxd;
use crate::title::AlikeTitle;
use pplay_base::{Date, Settings, blocking, shared};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cell::RefCell;
use std::sync::Arc;

const DAY: f64 = 24.0 * 3600.0;

/// Knows what the viewer likes, from everything they did in PPlay and on Letterboxd. It is worked out on this device and stays there.
pub struct TasteKeeper { now: RefCell<Option<(Arc<Taste>, Arc<TasteOrder>)>> }

shared!(TasteKeeper);

impl TasteKeeper {
    fn new() -> TasteKeeper { TasteKeeper { now: RefCell::default() } }

    /// As it was last worked out.
    pub fn order(&self) -> Arc<TasteOrder> {
        self.now.borrow().as_ref().map_or_else(|| Arc::new(TasteOrder::of_nobody(TasteTable::shared())), |now| now.1.clone())
    }

    pub async fn now(&self, core: &Core) -> Arc<TasteOrder> {
        let past = core.past().await.map(|past| past.taste).unwrap_or_default();
        let (own, now) = (Opinions::shared(), Date::now());
        let mut loved = own.titles(Thumb::Love);
        loved.extend(Letterboxd::shared().loved().iter().take(Taste::MOST).cloned());
        let (liked, to_watch, unwanted) = (own.titles(Thumb::Like), core.to_watch.peek(), Unwanted::shared().titles());
        let before = self.now.borrow().clone();
        // Reading the table takes a moment the first time, and Home is moving by then.
        let next = blocking(move || {
            let mut signs: Vec<Sign> = Vec::with_capacity(loved.len() + liked.len() + past.len());
            signs.extend(loved.into_iter().map(|title| Sign { title, weight: 1.0 }));
            signs.extend(liked.into_iter().map(|title| Sign { title, weight: 0.6 }));
            signs.extend(past.iter().filter_map(|entry| {
                let is_done = entry.title.watched || entry.title.progress > 0.85;
                Some(Sign { weight: Taste::weight(entry.seconds, entry.episodes, &entry.title.r#type, is_done, entry.last, now)?, title: named(&entry.title) })
            }));
            signs.extend(to_watch.iter().take(20).map(|title| Sign { title: named(title), weight: 0.15 }));
            let unwanted = unwanted.iter().take(Taste::MOST).map(|title| Sign { title: AlikeTitle::of_poster(title), weight: 1.0 }).collect();
            let next = Taste::new(signs, unwanted);
            if let Some(before) = before.filter(|before| *before.0 == next) { return before }
            let order = Arc::new(TasteOrder::new(&next, TasteTable::shared()));
            (Arc::new(next), order)
        }).await;
        *self.now.borrow_mut() = Some(next.clone());
        next.1
    }
}

/// What the library knows is enough for the table to find it.
fn named(title: &KeptTitle) -> AlikeTitle {
    AlikeTitle { id: title.id.clone(), r#type: title.r#type.clone(), name: title.name.clone(), ..AlikeTitle::default() }
}

impl Taste {
    /// What it says about someone that they watched this. `None` for what they hardly began: they may have been tired.
    /// - `episodes`: how many are marked as watched. Some have seen a series elsewhere and only say so here, so no time is known.
    pub fn weight(seconds: f64, episodes: i64, r#type: &str, is_done: bool, last: Option<Date>, now: Date) -> Option<f64> {
        let (hours, ago) = (seconds / 3600.0, last.map(|last| (now - last).max(0.0)));
        let mut weight: f64;
        if r#type == "series" {
            let is_told = episodes > 1 || episodes == 1 && seconds == 0.0;
            weight = if hours >= 1.0 { (0.15 + hours / 15.0).min(0.7) } else { 0.0 };
            if is_told { weight = weight.max((0.3 + 0.02 * episodes as f64).min(0.6)) }
            if is_done { weight = weight.max(0.5) }
            if weight <= 0.0 { return None }
        } else if is_done {
            weight = 0.5
        } else {
            // What someone left in the middle long ago wasn't good enough to go on with.
            if hours < 0.4 || ago? >= 60.0 * DAY { return None }
            weight = if hours >= 0.7 { 0.3 } else { 0.2 }
        }
        // Tastes change, but slowly. For what was only marked, the account has the day it came out instead.
        if let Some(ago) = ago && seconds > 0.0 { weight *= 0.6 + 0.4 * (-ago / (365.0 * DAY)).exp() }
        Some(weight)
    }
}

/// What the viewer has come to the end of, the last one first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lately {
    /// In the last two months.
    pub titles: Vec<AlikeTitle>,
    /// The id of the first of them, if that was only days ago.
    pub just_now: Option<String>,
    /// Those before them.
    pub before: Vec<AlikeTitle>,
}

impl WatchedPast {
    /// - `watching`: the ids of what they are in the middle of, so that isn't finished.
    pub fn lately(&self, now: Date, watching: &FxHashSet<String>) -> Lately {
        let ago = |entry: &PastEntry| entry.last.map_or(f64::INFINITY, |last| now - last);
        let is_done = |entry: &&PastEntry| (entry.title.watched || entry.title.progress > 0.85) && entry.seconds > 0.0 && !watching.contains(&entry.title.id);
        let new: Vec<&PastEntry> = self.titles.iter().filter(is_done).filter(|entry| ago(entry) < 60.0 * DAY).take(5).collect();
        let before = self.titles.iter().filter(is_done).filter(|entry| !new.iter().any(|one| one.title.id == entry.title.id)).take(40);
        Lately {
            titles: new.iter().map(|entry| named(&entry.title)).collect(),
            just_now: new.first().filter(|entry| ago(entry) < 14.0 * DAY).map(|entry| entry.title.id.clone()),
            before: before.map(|entry| named(&entry.title)).collect(),
        }
    }
}

/// What "Top picks for you" showed for some days without being opened makes room for others for a while, a few of them each day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PicksRest { shown: FxHashMap<String, Shown> }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Shown {
    days: i64,
    /// As "2026-12-26".
    last: String,
    /// The last day before its rest.
    #[serde(skip_serializing_if = "Option::is_none")]
    rests: Option<String>,
}

impl Serialize for PicksRest {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Written<'a> { shown: &'a FxHashMap<String, Shown>, takes_turns: bool }
        Written { shown: &self.shown, takes_turns: true }.serialize(to)
    }
}

impl<'de> Deserialize<'de> for PicksRest {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<PicksRest, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Written { shown: FxHashMap<String, Shown>, takes_turns: Option<bool> }
        let Written { mut shown, takes_turns } = Written::deserialize(from)?;
        // In older versions they all rested from the fourth day on.
        if takes_turns.is_none() { for entry in shown.values_mut() { if entry.days >= PicksRest::DAYS { entry.rests = Some(entry.last.clone()) } } }
        Ok(PicksRest { shown })
    }
}

impl PicksRest {
    /// So many days in sight, and then so many away.
    pub const DAYS: i64 = 4;
    pub const REST: i64 = 21;
    /// So many begin their rest on a day. If all of the best went at once, the row would be another one, and a worse one.
    pub const LEAVING: usize = 3;

    /// - `ids`: in the order in which they stand in the row.
    pub fn note(&mut self, ids: &[impl AsRef<str>], day: &str) {
        for id in ids.iter().map(AsRef::as_ref) {
            if self.shown.get(id).is_some_and(|shown| shown.last == day) || self.is_resting(id, day) { continue }
            // After its rest it begins again.
            let before = self.shown.get(id).filter(|shown| shown.rests.is_none()).map_or(0, |shown| shown.days);
            self.shown.insert(id.to_owned(), Shown { days: before + 1, last: day.to_owned(), rests: None });
        }
        let room = PicksRest::LEAVING.saturating_sub(self.shown.values().filter(|shown| shown.rests.as_deref() == Some(day)).count());
        let mut tired: Vec<(&str, i64)> = ids.iter().map(AsRef::as_ref).filter_map(|id| {
            self.shown.get(id).filter(|shown| shown.days >= PicksRest::DAYS && shown.rests.is_none()).map(|shown| (id, shown.days))
        }).collect();
        // Those that come out even stay in the order of the row.
        tired.sort_by_key(|(_, days)| std::cmp::Reverse(*days));
        for (id, _) in tired.into_iter().take(room) { if let Some(shown) = self.shown.get_mut(id) { shown.rests = Some(day.to_owned()) } }
        if self.shown.len() > 600 { self.shown.retain(|_, shown| !is_over(&shown.last, day)) }
    }

    pub fn is_resting(&self, id: &str, day: &str) -> bool {
        self.shown.get(id).and_then(|shown| shown.rests.as_deref()).is_some_and(|from| from != day && !is_over(from, day))
    }

    // On this device

    pub const KEY: &'static str = "Picks shown";

    pub fn saved() -> PicksRest { Settings::json(PicksRest::KEY).unwrap_or_default() }

    /// The ones of today, as they came into sight.
    pub fn note_today(ids: &[impl AsRef<str>]) {
        let before = PicksRest::saved();
        let mut rest = before.clone();
        rest.note(ids, &HomeDay::now());
        if rest != before { Settings::set_json(PicksRest::KEY, &rest) }
    }
}

fn is_over(last: &str, day: &str) -> bool {
    let (Some(from), Some(to)) = (Date::from_iso(last), Date::from_iso(day)) else { return true };
    to - from > PicksRest::REST as f64 * DAY || to < from
}

impl Charts {
    /// Of this week, a film and a series in turn. Empty without a chart.
    pub async fn titles(&'static self) -> Vec<AlikeTitle> {
        self.look(false).await;
        let (films, series) = (self.top(HomeKind::Films).unwrap_or_default(), self.top(HomeKind::Series).unwrap_or_default());
        (0..films.len().max(series.len())).flat_map(|place| {
            [films.get(place).map(|entry| (entry, HomeKind::Films)), series.get(place).map(|entry| (entry, HomeKind::Series))]
        }).flatten().map(|(entry, kind)| AlikeTitle::of_poster(&Poster::of_chart(entry, kind))).collect()
    }
}
