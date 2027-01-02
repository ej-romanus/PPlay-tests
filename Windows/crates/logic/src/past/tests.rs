use super::*;
use crate::core::{KeptTitle, PastEntry, WatchedPast};
use crate::letterboxd::{LetterboxdDiary, LetterboxdFilm};
use pplay_base::seal::{Problem, Seal};
use pplay_base::{AppLanguage, Calendar, Date, exec};
use pplay_draw::size;
use rustc_hash::FxHashSet;
use std::sync::Arc;

fn calendar() -> Calendar { AppLanguage::set_viewer(&["en"], "GB", None); Calendar::new("UTC", 2) }

fn title(id: &str, r#type: &str, name: &str) -> KeptTitle { KeptTitle { id: id.into(), r#type: r#type.into(), name: name.into(), watched: true, ..KeptTitle::default() } }

// The words and months of the page with what someone has watched

fn entry_at(id: &str, last: Option<f64>) -> PastEntry { PastEntry { title: title(id, "movie", id), last: last.map(Date::from_1970), ..PastEntry::default() } }

fn figures(hours: f64, films: i64, series: i64) -> Vec<String> {
    calendar();
    PastWords::figures(&WatchedPast { seconds: hours * 3600.0, films, series, ..WatchedPast::default() }).iter().map(|one| format!("{} {}", one.number(), one.name)).collect()
}

#[test]
fn numbers_say_what_they_count() {
    assert_eq!(figures(212.4, 38, 9), ["212 hours", "38 films", "9 series"]);
    assert_eq!(figures(1.0, 1, 0), ["1 hour", "1 film"]);
    assert_eq!(figures(0.5, 0, 1), ["30 minutes", "1 series"]);
    // Marked as watched elsewhere, without ever playing.
    assert_eq!(figures(0.0, 2, 0), ["2 films"]);
}

#[test]
fn many_hours_are_days_too() {
    calendar();
    for (hours, words) in [(23.0, None), (48.0, Some("That is 2 days.")), (212.0, Some("That is 8 days and 20 hours.")), (25.0, Some("That is 1 day and 1 hour."))] {
        assert_eq!(PastWords::days(hours * 3600.0).as_deref(), words);
    }
}

#[test]
fn a_poster_says_how_long() {
    calendar();
    for (seconds, words) in [(10.0, None), (48.0 * 60.0, Some("48 min")), (95.0 * 60.0, Some("1 h 35 min")), (31.6 * 3600.0, Some("31 h"))] {
        assert_eq!(PastWords::time(seconds).as_deref(), words);
    }
}

fn ids(months: &[PastMonth]) -> Vec<&str> { months.iter().map(|month| month.id.as_str()).collect() }

#[test]
fn each_month_has_its_titles_in_their_order() {
    // The 5th of December and the 30th and 2nd of November 2026.
    let titles = [entry_at("a", Some(1_796_464_800.0)), entry_at("b", Some(1_796_032_800.0)), entry_at("c", Some(1_793_613_600.0)), entry_at("d", None)];
    let months = PastWords::months(&titles, &calendar());
    assert_eq!(ids(&months), ["2026-12", "2026-11", ""]);
    let inside: Vec<Vec<&str>> = months.iter().map(|month| month.titles.iter().map(|title| title.title.id.as_str()).collect()).collect();
    assert_eq!(inside, [vec!["a"], vec!["b", "c"], vec!["d"]]);
    assert!(months[2].name == "Some time ago" && months[0].name.contains("2026"));
}

#[test]
fn many_films_marked_at_once_are_no_month() {
    let marked = (0..4).map(|number| entry_at(&format!("m{number}"), Some(1_796_464_800.0 + f64::from(number))));
    let titles: Vec<PastEntry> = marked.chain([entry_at("b", Some(1_796_032_800.0)), entry_at("d", None)]).collect();
    let months = PastWords::months(&titles, &calendar());
    assert!(ids(&months) == ["2026-11", "", "by hand"] && months[2].titles.len() == 4);
    // Three may have been seen that day.
    assert_eq!(ids(&PastWords::months(&titles[1..], &calendar())), ["2026-12", "2026-11", ""]);
}

// The year

fn date(day: &str) -> Date {
    let parts: Vec<i64> = day.split('-').map(|part| part.parse().unwrap()).collect();
    calendar().date(parts[0], parts[1], parts[2], 12, 0, 0).unwrap()
}

fn entry(name: &str, day: &str, r#type: &str, hours: f64) -> PastEntry {
    PastEntry { title: title(&format!("tt-{name}"), r#type, name), seconds: hours * 3600.0, last: (!day.is_empty()).then(|| date(day)), episodes: 0 }
}

fn past(titles: &[PastEntry]) -> WatchedPast { WatchedPast { titles: titles.to_vec(), ..WatchedPast::default() } }

fn film(name: &str, year: Option<i64>, rating: Option<f64>, watched: &str) -> LetterboxdFilm {
    LetterboxdFilm { rating, watched_on: (!watched.is_empty()).then(|| watched.to_owned()), ..LetterboxdFilm::new(name, year) }
}

fn told_with(titles: &[PastEntry], films: Vec<LetterboxdFilm>, kept: Vec<YearTitle>) -> Option<Year> {
    Year::of(&past(titles), &LetterboxdDiary::new(films, None), 2026, kept, &calendar())
}

fn told(titles: &[PastEntry]) -> Option<Year> { told_with(titles, Vec::new(), Vec::new()) }

fn kept(titles: &[PastEntry], before: Vec<YearTitle>) -> Vec<YearTitle> {
    KeptYear { number: 2026, titles: before }.with(Year::titles_of(&past(titles), 2026, &calendar())).titles
}

/// The last ones first, as the core has them.
fn some() -> Vec<PastEntry> {
    vec![entry("A", "2027-01-02", "movie", 0.0), entry("B", "2026-12-24", "series", 40.0), entry("C", "2026-12-03", "movie", 2.0), entry("D", "2026-12-03", "movie", 3.0),
         entry("E", "2026-07-01", "movie", 0.0), entry("F", "2026-02-10", "movie", 1.0), entry("G", "2026-01-05", "series", 0.001), entry("H", "2025-12-31", "movie", 0.0),
         entry("I", "", "movie", 0.0)]
}

fn names<'a>(titles: impl IntoIterator<Item = &'a YearTitle>) -> String { titles.into_iter().map(|title| title.title.name.as_str()).collect() }
fn named<'a>(year: &'a Year, name: &str) -> &'a YearTitle { year.titles().iter().find(|title| title.title.name == name).unwrap() }

#[test]
fn a_title_belongs_to_the_year_of_its_last_time() {
    let year = told(&some()).unwrap();
    assert_eq!(names(year.titles()), "BCDEFG");
    assert!(year.films() == 4 && year.series() == 2 && !year.has_diary());
    assert!(Year::of(&past(&some()), &LetterboxdDiary::default(), 2025, Vec::new(), &calendar()).is_none());
}

#[test]
fn tells_only_what_is_known() {
    use YearPart::{Ends, Month, Most, Numbers, Start, Wall};
    let year = told(&some()).unwrap();
    let (month, titles) = year.fullest().unwrap();
    assert!(month == 12 && names(titles) == "BCD");
    assert_eq!(names(year.most()), "BDC");
    // The series was last watched before the first film, and may have begun at any time.
    let (first, last) = year.ends().unwrap();
    assert!(first.title.name == "F" && last.title.name == "B");
    assert_eq!(year.parts(), [Start, Numbers, Month, Most, Ends, Wall]);
    let scattered: Vec<PastEntry> = (1..=5).rev().map(|month| entry(&format!("S{month}"), &format!("2026-0{month}-01"), "series", 0.0)).collect();
    assert_eq!(told(&scattered).unwrap().parts(), [Start, Numbers, Wall]);
}

#[test]
fn the_diary_counts_too() {
    let films = vec![
        film("c", Some(2020), Some(4.0), "2026-12-03"), film("H", None, Some(4.5), "2026-06-06"), film("Z", None, Some(4.5), "2026-03-01"),
        film("Old", None, Some(5.0), "2024-03-01"), LetterboxdFilm { rated_on: Some("2026-03-01".into()), ..film("Rated", None, Some(5.0), "") },
        film("Odd", None, Some(5.0), "2026-13-01"),
    ];
    let year = told_with(&some(), films, Vec::new()).unwrap();
    assert_eq!(names(year.titles()), "BCDEHZFG");
    // One that PPlay knows from another year keeps its poster and its id.
    assert_eq!(named(&year, "H").title.id, "tt-H");
    assert!(year.has_diary() && year.films() == 6 && year.starred().unwrap().title.name == "H");
    assert_eq!(year.titles().iter().map(YearTitle::id).collect::<FxHashSet<_>>().len(), year.titles().len());
    assert!(year.parts().contains(&YearPart::Stars));
    assert_eq!(YearWords::sentence(YearPart::Stars, &year), "Your most stars, H, your rating is 4.5 out of 5, On Letterboxd");
    assert_eq!(YearWords::sentence(YearPart::Numbers, &year), "In 2026 you watched 6 films and 2 series, Films from your Letterboxd diary count too.");
    assert_eq!(YearWords::sentence(YearPart::Month, &year), "Your fullest month, December, 3 titles, B, C, D");
}

#[test]
fn two_films_with_one_name_are_two() {
    let films = vec![film("H", Some(1970), None, "2026-06-06"), film("H", Some(2020), None, "2026-06-07")];
    let year = told_with(&some(), films, Vec::new()).unwrap();
    assert_eq!(year.titles().iter().map(YearTitle::id).collect::<FxHashSet<_>>().len(), 8);
}

/// In January the account dates a title that is gone on with in the new year.
#[test]
fn stays_whole_in_january() {
    let (december, mut later) = (kept(&some(), Vec::new()), some());
    later[1] = entry("B", "2027-01-03", "series", 44.0);
    later[2] = entry("C", "2026-12-30", "movie", 4.0);
    later.remove(3);
    let year = told_with(&later, Vec::new(), kept(&later, december.clone())).unwrap();
    assert_eq!(names(year.titles()), "CBDEFG");
    assert!(named(&year, "B").day == "2026-12-24" && named(&year, "B").seconds == 40.0 * 3600.0);
    // What still belongs to the year is up to date.
    assert!(year.titles()[0].day == "2026-12-30" && year.titles()[0].seconds == 4.0 * 3600.0);
    assert_eq!(kept(&later, december).len(), 6);
    // Begun with in January, it keeps what still belongs to the year then.
    assert_eq!(names(&kept(&later, Vec::new())), "CEFG");
}

#[test]
fn a_kept_film_in_the_diary_is_one() {
    let mut later = some();
    later[2] = entry("C", "2027-01-03", "movie", 4.0);
    let year = told_with(&later, vec![film("c", None, Some(4.0), "2026-12-03")], kept(&some(), Vec::new())).unwrap();
    assert!(year.titles().len() == 6 && named(&year, "C").rating == Some(4.0));
}

#[test]
fn films_marked_by_the_handful_werent_watched_then() {
    let marked: Vec<PastEntry> = (0..80).map(|number| entry(&format!("M{number}"), "2026-12-05", "movie", 0.0)).collect();
    let watched: Vec<PastEntry> = (1..=12).rev().map(|month| entry(&format!("W{month}"), &format!("2026-{month}-02"), "movie", 2.0)).collect();
    let all = [watched.clone(), marked].concat();
    assert_eq!(told(&all).unwrap().films(), 12);
    // The diary knows better. It keeps its poster.
    let year = told_with(&all, vec![film("M3", None, None, "2026-06-06")], Vec::new()).unwrap();
    assert!(year.films() == 13 && named(&year, "M3").title.id == "tt-M3");
    // One was seen at the cinema that evening.
    assert_eq!(told(&[watched, vec![entry("One", "2026-12-05", "movie", 0.0)]].concat()).unwrap().films(), 13);
}

fn folder(name: &str) -> std::path::PathBuf { std::env::temp_dir().join(format!("pplay-year-{name}-{}", std::process::id())) }

#[test]
fn a_kept_year_is_sealed() {
    let folder = folder("sealed");
    let (mine, other) = (|| Ok(Seal::new(Some(&[1; 32]))), || Ok(Seal::new(Some(&[2; 32]))));
    let year = KeptYear { number: 2026, titles: kept(&some(), Vec::new()) };
    year.write("me", &folder, mine);
    assert_eq!(KeptYear::read(2026, "me", &folder, mine).as_ref(), Some(&year));
    assert!(KeptYear::read(2026, "me", &folder, other).unwrap().titles.is_empty());
    assert!(KeptYear::read(2026, "you", &folder, mine).unwrap().titles.is_empty());
    assert!(KeptYear::read(2026, "me", &folder, || Err(Problem { is_for_good: false, words: String::new() })).is_none());
    let file = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
    assert!(!std::fs::read(file).unwrap().windows(4).any(|part| part == b"tt-B"));
    KeptYear::remove_all(&folder);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(folder);
    // As the Swift app writes it.
    let one = KeptYear { number: 2026, titles: year.titles[..1].to_vec() };
    assert_eq!(serde_json::to_string(&one).unwrap(), r#"{"number":2026,"titles":[{"title":{"type":"series","id":"tt-B","name":"B"},"day":"2026-12-24","seconds":144000.0}]}"#);
}

#[test]
fn what_was_known_in_december_is_kept_for_january() {
    calendar();
    let folder = folder("years");
    exec::run_until(async move {
        let years = || Years::with(folder.clone(), Arc::new(|| Ok(Seal::new(Some(&[1; 32])))));
        let (mine, other) = (crate::core::Account::default(), crate::core::Account { email: Some("viewer@mail.example".into()), ..Default::default() });
        let (before, after) = (date("2026-12-28"), date("2027-01-05"));
        let first = years();
        first.look_at(Arc::new(past(&some())), &mine, before).await;
        assert!(first.year_of(&mine, before).unwrap().titles().len() == 6 && first.year_of(&other, before).is_none());
        assert!(first.year_of(&mine, date("2027-02-05")).is_none());
        let mut later = some();
        later[1] = entry("B", "2027-01-03", "series", 44.0);
        let next = years();
        next.look_at(Arc::new(past(&later)), &mine, after).await;
        assert!(next.year_of(&mine, after).unwrap().titles().iter().any(|title| title.title.name == "B"));
        assert_eq!(next.year(2026, Arc::new(past(&later)), &other, after).await.unwrap().titles().len(), 5);
        let _ = std::fs::remove_dir_all(folder);
    });
}

#[test]
fn is_there_around_new_year() {
    for (day, year) in [("2026-11-30", None), ("2026-12-01", Some(2026)), ("2027-01-31", Some(2026)), ("2027-02-01", None)] {
        assert_eq!(Year::to_show(date(day), &calendar()), year);
    }
}

#[test]
fn all_posters_fit() {
    for room in [size(350.0, 420.0), size(520.0, 700.0), size(480.0, 140.0)] {
        for count in [5, 9, 23, 60] {
            let wall = YearWall::new(count, room);
            let rows = count.div_ceil(wall.columns) as f64;
            assert!(wall.columns as f64 * (wall.poster.w + YearWall::GAP) - YearWall::GAP <= room.w);
            assert!(rows * (wall.poster.h + YearWall::GAP) - YearWall::GAP <= room.h + 0.5);
            assert!(wall.poster.w > 8.0);
        }
    }
}
