//! What is most popular in the viewer's country.

use super::HomeKind;
use crate::core::{Poster, Url};
use crate::people::Wikidata;
use crate::pictures::usual;
use crate::platform::Later;
use pplay_base::net::{self, Ask, Cache};
use pplay_base::{AppLanguage, Date, Signal, blocking, channel, dates, exec, places, shared, spawn};
use pplay_base::exec::Sender;
use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ChartEntry {
    pub rank: i64,
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Chart {
    /// Such as "GB".
    pub country: String,
    pub asked: Date,
    pub films: Arc<Vec<ChartEntry>>,
    pub series: Arc<Vec<ChartEntry>>,
}

/// Sends a question and gives the status and what came, or nothing when nothing came.
pub type Post = Rc<dyn Fn(Url, Vec<u8>) -> Later<Option<(u16, Vec<u8>)>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartSpan { Day, Week }

impl ChartSpan { fn raw(self) -> &'static str { match self { ChartSpan::Day => "DAILY", ChartSpan::Week => "WEEKLY" } } }

/// What is most popular in the viewer's country today, over all streaming services. The add-ons' popular lists are something else:
/// they are in an order of their own, are the same everywhere, and can leave out the week's biggest film.
///
/// It is JustWatch's daily chart, which counts what people there choose to watch, put on their list or mark as seen, as no service tells
/// how much each title is watched. Their address has no public description, so it can stop answering. Then Home shows the add-on's list
/// under its own name and without numbers.
pub struct Charts {
    chart: Signal<Option<Arc<Chart>>>,
    /// Nothing is known yet, and it may come in a moment.
    is_waiting: Signal<bool>,

    file: PathBuf,
    span: ChartSpan,
    count: usize,
    country: Box<dyn Fn() -> Option<String>>,
    post: Post,
    now: Rc<dyn Fn() -> Date>,
    patience: Duration,
    /// Who waits for the answer, while there is a question out.
    asking: RefCell<Option<Vec<Sender<()>>>>,
    rests_until: Cell<Option<Date>>,
}

// The ten of today.
shared!(Charts);

const HOUR: f64 = 60.0 * 60.0;

impl Charts {
    fn new() -> Charts { Charts::live("Charts.json", ChartSpan::Day, 10) }

    /// More titles, and those of the whole week. They are only asked for by whoever shows them.
    pub fn week() -> &'static Charts {
        thread_local! { static WEEK: &'static Charts = Box::leak(Box::new(Charts::live("Charts of the week.json", ChartSpan::Week, 40))); }
        WEEK.with(|week| *week)
    }

    fn live(name: &str, span: ChartSpan, count: usize) -> Charts {
        let country = || Some(AppLanguage::region()).filter(|region| !region.is_empty()).map(str::to_owned);
        let post = Rc::new(|address, question| -> Later<Option<(u16, Vec<u8>)>> { Box::pin(post(address, question)) });
        Charts::with(folder().join(name), span, count, country, post, Rc::new(Date::now), Duration::from_secs(4))
    }

    pub const ADDRESS: &'static str = "https://apis.justwatch.com/graphql";
    /// It is new once a day, at a time that nobody promises. After two days it says nothing about today.
    pub const IS_FRESH: f64 = 3.0 * HOUR;
    pub const LASTS: f64 = 48.0 * HOUR;
    /// So many have to be there.
    pub const LEAST: usize = 8;

    pub fn with(
        file: PathBuf, span: ChartSpan, count: usize, country: impl Fn() -> Option<String> + 'static, post: Post, now: Rc<dyn Fn() -> Date>, patience: Duration,
    ) -> Charts {
        let saved = std::fs::read(&file).ok().and_then(|data| serde_json::from_slice::<Chart>(&data).ok());
        let place = country();
        let known = saved.filter(|chart| Some(&chart.country) == place.as_ref() && age(chart, now()) < Charts::LASTS);
        Charts {
            is_waiting: Signal::new(known.is_none() && place.is_some()), chart: Signal::new(known.map(Arc::new)), file, span, count, country: Box::new(country),
            post,
            now, patience, asking: RefCell::default(), rests_until: Cell::new(None),
        }
    }

    pub fn chart(&self) -> Option<Arc<Chart>> { self.chart.get() }
    pub fn is_waiting(&self) -> bool { self.is_waiting.get() }

    /// `None` as long as there is no chart.
    pub fn top(&self, kind: HomeKind) -> Option<Arc<Vec<ChartEntry>>> {
        self.chart.with(|chart| chart.as_ref().map(|chart| if kind == HomeKind::Films { chart.films.clone() } else { chart.series.clone() }))
            .filter(|all| !all.is_empty())
    }

    pub fn rank(&self, id: &str, r#type: &str) -> Option<i64> {
        self.top(HomeKind::from_raw(r#type)?)?.iter().find(|entry| entry.id == id).map(|entry| entry.rank)
    }

    /// The country's name in the viewer's language.
    pub fn place(&self) -> Option<&'static str> { self.chart.with(|chart| chart.as_ref().and_then(|chart| dates::region_name(&chart.country))) }

    /// Asks for the newest chart if this one isn't new any more.
    /// - `again`: the viewer wants everything new.
    pub async fn look(&'static self, again: bool) {
        let Some(country) = (self.country)() else {
            self.chart.set(None);
            return self.is_waiting.set(false);
        };
        let now = (self.now)();
        if self.chart.peek_with(|chart| chart.as_ref().is_some_and(|chart| chart.country != country || age(chart, now) > Charts::LASTS)) {
            self.chart.set(None)
        }
        let least = if again { 60.0 } else { Charts::IS_FRESH };
        if self.chart.peek_with(|chart| chart.as_ref().is_some_and(|chart| age(chart, now) < least)) { return }
        let (sender, mut done) = channel();
        if let Some(asking) = self.asking.borrow_mut().as_mut() { asking.push(sender) } else {
            if self.rests_until.get().is_some_and(|until| until - now > 0.0) { return self.is_waiting.set(false) }
            drop(sender);
            return self.start(country).await;
        }
        done.next().await;
    }

    /// It goes on when whoever asked has left.
    async fn start(&'static self, country: String) {
        let (sender, mut done) = channel();
        *self.asking.borrow_mut() = Some(vec![sender]);
        // Home doesn't keep a place free for it for long.
        let waiting = spawn(async {
            exec::sleep(self.patience).await;
            self.is_waiting.set(false);
        });
        spawn(async move {
            self.ask(country).await;
            waiting.cancel();
            self.is_waiting.set(false);
            for one in self.asking.take().into_iter().flatten() { one.send(()) }
        });
        done.next().await;
    }

    async fn ask(&self, country: String) {
        let Ok(address) = Url::parse(Charts::ADDRESS) else { return };
        let Some((status, answer)) = (self.post)(address, Charts::question(&country, self.span, self.count)).await else { return };
        let count = self.count;
        let found = if status == 200 { blocking(move || Charts::read(&answer, count)).await } else { None };
        let Some((films, series)) = found else { return self.rests_until.set(Some((self.now)() + 15.0 * 60.0)) };
        let chart = Arc::new(Chart { country, asked: (self.now)(), films: Arc::new(films), series: Arc::new(series) });
        self.chart.set(Some(chart.clone()));
        let file = self.file.clone();
        // It is asked for again if it isn't there.
        blocking(move || if let Ok(json) = serde_json::to_vec(&*chart) { let _ = places::write_lightly(&file, &json); }).await;
    }

    // What is sent and what comes back

    /// Nothing but the country goes there.
    pub fn question(country: &str, span: ChartSpan, count: usize) -> Vec<u8> {
        let list = |name: &str, r#type: &str| {
            format!(
                "{name}: streamingCharts(country: $country, first: {count}, filter: {{objectType: {type}, category: {}_POPULARITY_SAME_CONTENT_TYPE}}) \
                 {{ edges {{ streamingChartInfo {{ rank }} node {{ content(country: $country, language: \"en\") \
                 {{ title originalReleaseYear externalIds {{ imdbId }} }} }} }} }}",
                span.raw()
            )
        };
        let query = format!("query Charts($country: Country!) {{ {} {} }}", list("films", "MOVIE"), list("series", "SHOW"));
        serde_json::json!({ "query": query, "variables": { "country": country } }).to_string().into_bytes()
    }

    /// The films and the series. A list with too few titles comes back empty, and `None` if both would. A title without a number from IMDb can't be
    /// opened, and leaves a gap.
    pub fn read(answer: &[u8], count: usize) -> Option<(Vec<ChartEntry>, Vec<ChartEntry>)> {
        let data = serde_json::from_slice::<Answer>(answer).ok()?.data?;
        let (films, series) = (entries(data.films, count), entries(data.series, count));
        if films.is_empty() && series.is_empty() { None } else { Some((films, series)) }
    }
}

/// Without end for one from the future, after the clock was put back.
fn age(chart: &Chart, now: Date) -> f64 {
    let age = now - chart.asked;
    if age < 0.0 { f64::INFINITY } else { age }
}

fn folder() -> PathBuf {
    #[cfg(debug_assertions)]
    if crate::core::Demo::is_on() { return crate::core::Demo::folder() }
    places::cache()
}

/// `PublicList.post`
async fn post(address: Url, question: Vec<u8>) -> Option<(u16, Vec<u8>)> {
    let ask = Ask::post(address).header("Content-Type", "application/json").body(question).timeout(Duration::from_secs(10)).cache(Cache::Ignore);
    net::fetch(ask).await.ok().map(|found| (found.status, found.body.into()))
}

fn entries(list: Option<List>, count: usize) -> Vec<ChartEntry> {
    let mut seen: FxHashSet<String> = FxHashSet::default();
    let mut all: Vec<ChartEntry> = list.and_then(|list| list.edges).unwrap_or_default().into_iter().filter_map(|edge| {
        let rank = edge.chart_info?.rank.filter(|rank| (1..=count as i64).contains(rank))?;
        let about = edge.node?.content?;
        let (name, id) = (about.title?, about.external_ids?.imdb_id?);
        if !Wikidata::is_title(&id) || !seen.insert(id.clone()) { return None }
        Some(ChartEntry { rank, id, name, year: about.original_release_year })
    }).collect();
    if all.len() < Charts::LEAST { return Vec::new() }
    all.sort_by_key(|entry| entry.rank);
    all
}

#[derive(Deserialize)]
struct Answer { data: Option<AnswerLists> }
#[derive(Deserialize)]
struct AnswerLists { films: Option<List>, series: Option<List> }
#[derive(Deserialize)]
struct List { edges: Option<Vec<Edge>> }
#[derive(Deserialize)]
struct Edge { #[serde(rename = "streamingChartInfo")] chart_info: Option<Info>, node: Option<Node> }
#[derive(Deserialize)]
struct Info { rank: Option<i64> }
#[derive(Deserialize)]
struct Node { content: Option<Content> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Content { title: Option<String>, original_release_year: Option<i64>, external_ids: Option<Ids> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ids { imdb_id: Option<String> }

impl Poster {
    pub fn of_chart(entry: &ChartEntry, kind: HomeKind) -> Poster {
        Poster {
            id: entry.id.clone(), r#type: kind.raw().into(), name: entry.name.clone(), poster: usual("poster", &entry.id),
            release: entry.year.map(|year| year.to_string()), ..Poster::default()
        }
    }
}
