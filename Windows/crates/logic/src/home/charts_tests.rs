//! What is most popular in the viewer's country today.

use crate::platform::Later;
use super::{Chart, ChartEntry, ChartSpan, Charts, HomeKind};
use pplay_base::Date;
use pplay_base::exec::run_until;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

fn edge(rank: i64, id: Option<String>) -> String {
    let number = id.map_or("null".into(), |id| format!("\"{id}\""));
    let about = format!(r#"{{"title":"Film {rank}","originalReleaseYear":2026,"externalIds":{{"imdbId":{number}}}}}"#);
    format!(r#"{{"streamingChartInfo":{{"rank":{rank},"trend":"UP"}},"node":{{"id":"tm1","content":{about}}}}}"#)
}

/// - `first`: the number of the first film. The series are 100 further on.
fn answer(first: i64, count: i64, gap: Option<i64>) -> Vec<u8> {
    let list = |first: i64| (1..=count).map(|rank| edge(rank, (gap != Some(rank)).then(|| format!("tt{}", first + rank - 1)))).collect::<Vec<_>>().join(",");
    format!(r#"{{"data":{{"films":{{"edges":[{}]}},"series":{{"edges":[{}]}}}}}}"#, list(first), list(first + 100)).into_bytes()
}

fn usual() -> Vec<u8> { answer(1, 10, None) }

/// Answers one after the other, and counts.
struct Site { answers: RefCell<Vec<(u16, Vec<u8>)>>, asked: Cell<usize> }

struct Place { file: PathBuf, clock: Rc<Cell<Date>> }

impl Place {
    fn new(name: &str) -> Place {
        let folder = std::env::temp_dir().join(format!("pplay-charts-{name}-{}-{}", std::process::id(), Date::now().since_1970()));
        std::fs::create_dir_all(&folder).unwrap();
        Place { file: folder.join("Charts.json"), clock: Rc::new(Cell::new(Date::from_1970(1_800_000_000.0))) }
    }

    fn charts(&self, answers: Vec<(u16, Vec<u8>)>, country: Option<&'static str>) -> (&'static Charts, Rc<Site>) {
        let site = Rc::new(Site { answers: RefCell::new(answers), asked: Cell::new(0) });
        let (asked, clock) = (site.clone(), self.clock.clone());
        let post = Rc::new(move |_, _| -> Later<Option<(u16, Vec<u8>)>> {
            asked.asked.set(asked.asked.get() + 1);
            let next = Some(asked.answers.borrow_mut()).filter(|all| !all.is_empty()).map(|mut all| all.remove(0));
            Box::pin(async { next })
        });
        let charts = Charts::with(self.file.clone(), ChartSpan::Day, 10, move || country.map(str::to_owned), post,
            Rc::new(move || clock.get()), Duration::from_secs(4));
        (Box::leak(Box::new(charts)), site)
    }

    fn later(&self, time: f64) { self.clock.set(self.clock.get() + time) }
}

fn first(charts: &Charts) -> Option<String> { charts.top(HomeKind::Films)?.first().map(|entry| entry.id.clone()) }

#[test]
fn reads_both_lists_with_their_numbers() {
    let (films, series) = Charts::read(&answer(1, 10, Some(4)), 10).unwrap();
    assert_eq!(films.iter().map(|entry| entry.rank).collect::<Vec<_>>(), [1, 2, 3, 5, 6, 7, 8, 9, 10]);
    assert_eq!(films[0], ChartEntry { rank: 1, id: "tt1".into(), name: "Film 1".into(), year: Some(2026) });
    assert_eq!(series[0].id, "tt101");
}

#[test]
fn half_a_list_is_none() {
    assert!(Charts::read(&answer(1, 5, None), 10).is_none());
    assert!(Charts::read(br#"{"errors":[{"message":"Unknown country"}]}"#, 10).is_none());
    assert!(Charts::read(b"<html>", 10).is_none());
}

#[test]
fn only_the_country_is_sent() {
    let sent: serde_json::Value = serde_json::from_slice(&Charts::question("GB", ChartSpan::Day, 10)).unwrap();
    let mut keys: Vec<&String> = sent.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["query", "variables"]);
    assert_eq!(sent["variables"], serde_json::json!({"country": "GB"}));
}

#[test]
fn the_week_has_more_titles() {
    let words = String::from_utf8(Charts::question("GB", ChartSpan::Week, 40)).unwrap();
    assert!(words.contains("first: 40") && words.contains("WEEKLY_POPULARITY_SAME_CONTENT_TYPE"));
    assert_eq!(Charts::read(&answer(1, 40, None), 40).unwrap().0.len(), 40);
    assert_eq!(Charts::read(&answer(1, 40, None), 10).unwrap().0.len(), 10);
}

#[test]
fn a_title_has_its_number_among_its_own_kind() {
    let (charts, _) = Place::new("kind").charts(vec![(200, usual())], Some("GB"));
    assert!(charts.is_waiting());
    run_until(charts.look(false));
    assert!(!charts.is_waiting());
    assert_eq!(charts.rank("tt3", "movie"), Some(3));
    assert_eq!(charts.rank("tt3", "series"), None);
    assert_eq!(charts.rank("tt103", "series"), Some(3));
    assert_eq!(charts.rank("tt50", "movie"), None);
}

#[test]
fn asks_again_after_a_few_hours_and_keeps_what_it_has() {
    let place = Place::new("again");
    let (charts, site) = place.charts(vec![(200, usual()), (200, answer(20, 10, None)), (500, Vec::new())], Some("GB"));
    run_until(charts.look(false));
    run_until(charts.look(false));
    assert_eq!(site.asked.get(), 1);
    for _ in 0..2 {
        place.later(Charts::IS_FRESH + 1.0);
        run_until(charts.look(false));
        assert_eq!(first(charts).as_deref(), Some("tt20"));
    }
    // The site has trouble, so it isn't asked again right away.
    run_until(charts.look(true));
    assert_eq!(site.asked.get(), 3);
}

#[test]
fn an_old_chart_says_nothing_about_today() {
    let place = Place::new("old");
    let (charts, _) = place.charts(vec![(200, usual())], Some("GB"));
    run_until(charts.look(false));
    let other = |country: &'static str| place.charts(Vec::new(), Some(country)).0.chart().map(|chart: std::sync::Arc<Chart>| chart.films.len());
    assert_eq!(other("GB"), Some(10));
    assert_eq!(other("FR"), None);
    place.later(Charts::LASTS + 1.0);
    assert_eq!(other("GB"), None);
    run_until(charts.look(false));
    assert!(charts.chart().is_none() && !charts.is_waiting());
}

#[test]
fn without_a_country_nothing_is_asked() {
    let (charts, site) = Place::new("nowhere").charts(vec![(200, usual())], None);
    assert!(!charts.is_waiting());
    run_until(charts.look(false));
    assert_eq!(site.asked.get(), 0);
    assert!(charts.chart().is_none());
}
