mod chooser_tests;
mod facts_tests;
mod frame_tests;
mod page_tests;
mod sheet_tests;
pub mod source_help;
mod stray_tests;

use super::*;
use crate::anime::Fetch;
use crate::core::{Details, Episode, Source, Url};
use crate::player::{Codec, Height, SoundFormat};
use crate::shell::TitleRef;
use pplay_base::exec::{millis, run_until, soon};
use pplay_base::{AppLanguage, Date, Settings, channel, spawn};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

fn file(name: &str) -> PathBuf { std::env::temp_dir().join(format!("pplay-{name}-{}-{}", std::process::id(), Date::now().since_1970())).join("kept.json") }

// Ratings

fn rating(site: RatingSite, value: &str) -> Rating { Rating { site, value: value.into() } }

fn read(ratings: &str) -> Option<Vec<String>> {
    Some(Rating::read(format!("{{\"ratings\": {ratings}}}").as_bytes())?.iter().map(|rating| format!("{} {}", rating.site.name(), rating.value)).collect())
}

/// Shaped as open-source clients of MDBList read it. A number can be whole, a fraction, a text or missing.
#[test]
fn reads_an_answer_in_the_sites_own_way() {
    let answer = br#"
        {"title": "Example", "type": "movie", "score": 87, "score_average": 85, "ids": {"imdb": "tt1234567", "tmdb": 42},
         "ratings": [
          {"source": "imdb", "value": 8.7, "score": 87, "votes": 2100000, "url": 67},
          {"source": "letterboxd", "value": 4.23, "score": 85, "votes": 900000, "url": "/film/example/"},
          {"source": "metacriticuser", "value": 8.9, "score": 89, "votes": 1200, "url": null},
          {"source": "metacritic", "value": 84, "score": 84, "votes": 41, "url": "example"},
          {"source": "tomatoes", "value": 94, "score": 94, "votes": 310, "url": "/m/example"},
          {"source": "popcorn", "value": 71, "score": 71, "votes": 25000, "url": "/m/example"},
          {"source": "trakt", "value": null, "score": null, "votes": null, "url": null}]}"#;
    assert_eq!(
        Rating::read(answer).unwrap(),
        [rating(RatingSite::Metacritic, "84"), rating(RatingSite::RottenTomatoes, "94%"), rating(RatingSite::Letterboxd, "4.2")]
    );
}

#[test]
fn reads_numbers_that_are_text_and_scores_without_a_value() {
    let found = read(
        r#"[{"source": "Metacritic", "value": "61"}, {"source": "tomatoes", "value": "N/A", "score": 58},
            {"source": "letterboxd", "value": null, "score": 70}]"#,
    );
    assert_eq!(found.unwrap(), ["Metacritic 61", "Rotten Tomatoes 58%", "Letterboxd 3.5"]);
}

#[test]
fn leaves_out_what_is_not_a_rating() {
    let found = read(
        r#"[{"source": "metacritic", "value": 0, "votes": null}, {"source": "tomatoes", "value": 0, "votes": 12},
            {"source": "letterboxd", "value": 900}, 7, null]"#,
    );
    assert_eq!(found.unwrap(), ["Rotten Tomatoes 0%"]);
    assert_eq!(read("[]"), Some(Vec::new()));
    for odd in ["", "[]", "null", "<html>", r#"{"error": "Invalid API key!"}"#, r#"{"ratings": "none"}"#] { assert_eq!(Rating::read(odd.as_bytes()), None) }
}

#[test]
fn every_site_has_its_mark() {
    for (value, mark) in [("60%", "mark-tomato-fresh"), ("100%", "mark-tomato-fresh"), ("59%", "mark-tomato-rotten")] {
        assert_eq!(rating(RatingSite::RottenTomatoes, value).mark(), Some(mark))
    }
    assert_eq!(rating(RatingSite::Imdb, "8.4").mark(), None);
    let both = [rating(RatingSite::Metacritic, "84"), rating(RatingSite::Letterboxd, "4.2")];
    assert_eq!(both.below().map(Rating::mark).collect::<Vec<_>>(), [Some("mark-letterboxd")]);
}

#[test]
fn reads_what_comes_with_a_title() {
    let value = |text: &str| Rating::imdb(Some(text)).map(|rating| rating.value);
    assert_eq!((value("8.4").as_deref(), value("8").as_deref()), (Some("8.4"), Some("8.0")));
    assert!(matches!(value("7.25/10").as_deref(), Some("7.2" | "7.3")));
    for odd in ["", "N/A", "0", "84"] { assert_eq!(value(odd), None) }
    assert_eq!(Rating::imdb(None), None);
}

/// Stands in for MDBList.
struct Site { asked: RefCell<Vec<String>>, status: Cell<u16>, key: RefCell<Option<String>>, now: Cell<Date>, file: PathBuf }

impl Site {
    fn new() -> Rc<Site> {
        Rc::new(Site {
            asked: RefCell::default(),
            status: Cell::new(200),
            key: RefCell::new(Some("a key+".into())),
            now: Cell::new(Date::from_1970(1_800_000_000.0)),
            file: file("ratings"),
        })
    }

    fn library(self: &Rc<Site>) -> RatingsLibrary { self.with(|_| None) }

    fn with(self: &Rc<Site>, open: fn(&str) -> Option<Rating>) -> RatingsLibrary {
        let (key, asked, now) = (self.clone(), self.clone(), self.clone());
        let fetch: Fetch = Rc::new(move |address: Url| {
            let site = asked.clone();
            Box::pin(async move {
                millis(20).await;
                site.asked.borrow_mut().push(address.to_string());
                Some((site.status.get(), br#"{"ratings": [{"source": "metacritic", "value": 84}]}"#.to_vec()))
            })
        });
        RatingsLibrary::with(
            self.file.clone(),
            Rc::new(move || key.key.borrow().clone()),
            fetch,
            Rc::new(move |id| Box::pin(async move { open(&id) })),
            Rc::new(move || now.now.get()),
        )
    }

    fn count(&self) -> usize { self.asked.borrow().len() }
}

impl Drop for Site { fn drop(&mut self) { if let Some(folder) = self.file.parent() { let _ = std::fs::remove_dir_all(folder); } } }

fn title(id: &str) -> TitleRef { TitleRef::new("movie", id, "Example") }
fn ratings(library: &RatingsLibrary, title: TitleRef) -> Vec<Rating> { let library = library.clone(); run_until(async move { library.ratings(&title).await }) }
fn found() -> Vec<Rating> { vec![rating(RatingSite::Metacritic, "84")] }

#[test]
fn asks_once_for_a_title() {
    let site = Site::new();
    let library = site.library();
    // Two pages at the same time.
    let (sender, mut other) = channel();
    let second = library.clone();
    spawn(async move { sender.send(second.ratings(&title("tt0111161")).await) });
    assert_eq!(ratings(&library, title("tt0111161")), found());
    assert_eq!(run_until(async move { other.next().await }), Some(found()));
    assert_eq!(ratings(&library, title("tt0111161")), found());
    assert_eq!(*site.asked.borrow(), ["https://api.mdblist.com/imdb/movie/tt0111161?apikey=a%20key%2B"]);
    ratings(&library, TitleRef::new("series", "tt0903747", "Example"));
    assert_eq!(site.asked.borrow().last().unwrap(), "https://api.mdblist.com/imdb/show/tt0903747?apikey=a%20key%2B");
}

#[test]
fn asks_nothing_without_a_key_or_for_other_ids() {
    let site = Site::new();
    let library = site.library();
    for id in ["kitsu:12", "tt", "tt12/../user", "tt12?x", "xtt123", "tt١٢٣", ""] { assert!(ratings(&library, title(id)).is_empty()) }
    assert!(ratings(&library, TitleRef::new("channel", "tt123", "Example")).is_empty());
    *site.key.borrow_mut() = None;
    assert!(ratings(&library, title("tt0111161")).is_empty());
    assert_eq!(site.count(), 0);
}

#[test]
fn the_open_list_fills_in_for_metacritic_only() {
    let site = Site::new();
    let open = site.with(|id| (id == "tt0111161").then(|| rating(RatingSite::Metacritic, "82")));
    assert_eq!(ratings(&open, title("tt0111161")), found()); // MDBList knows it
    *site.key.borrow_mut() = None;
    assert_eq!(ratings(&open, title("tt0111161")), [rating(RatingSite::Metacritic, "82")]);
    assert!(ratings(&open, title("tt2")).is_empty());
    assert!(ratings(&open, TitleRef::new("channel", "tt0111161", "Example")).is_empty());
    assert_eq!(site.count(), 1);
}

#[test]
fn keeps_answers_for_a_week_without_the_key() {
    let site = Site::new();
    let day = 24.0 * 3600.0;
    let first = site.library();
    ratings(&first, title("tt0111161"));
    run_until(async move { first.flush().await });
    assert!(!std::fs::read_to_string(&site.file).unwrap().contains("a key"));
    site.now.set(site.now.get() + 6.0 * day);
    assert_eq!(ratings(&site.library(), title("tt0111161")), found());
    assert_eq!(site.count(), 1);
    site.now.set(site.now.get() + 2.0 * day);
    assert_eq!(ratings(&site.library(), title("tt0111161")), found());
    assert_eq!(site.count(), 2);
}

#[test]
fn rests_after_a_refusal_until_the_key_changes() {
    for status in [401, 403, 429] {
        let site = Site::new();
        let library = site.library();
        site.status.set(status);
        assert!(ratings(&library, title("tt0111161")).is_empty());
        site.status.set(200);
        assert!(ratings(&library, title("tt2")).is_empty());
        assert_eq!(site.count(), 1);
        *site.key.borrow_mut() = Some("another".into());
        assert_eq!(ratings(&library, title("tt2")), found());
    }
}

#[test]
fn tries_again_after_a_failure() {
    let site = Site::new();
    let library = site.library();
    site.status.set(500);
    assert!(ratings(&library, title("tt0111161")).is_empty());
    site.status.set(200);
    assert_eq!(ratings(&library, title("tt0111161")), found());
}

#[test]
fn forgets_everything() {
    let site = Site::new();
    let library = site.library();
    ratings(&library, title("tt0111161"));
    library.forget();
    let all = library.clone();
    run_until(async move { all.flush().await });
    assert!(!site.file.exists());
    // One that is on its way while everything is forgotten isn't kept after all.
    let late = library.clone();
    soon(move || { spawn(async move { millis(5).await; late.forget() }); });
    ratings(&library, title("tt2"));
    run_until(async move { millis(40).await; library.flush().await });
    assert!(!site.file.exists());
}

#[test]
fn checks_a_key_without_naming_a_title() {
    let site = Site::new();
    let library = site.library();
    let check = || { let library = library.clone(); run_until(async move { library.check("new").await }) };
    assert_eq!(check(), KeyAnswer::Works);
    assert_eq!(*site.asked.borrow(), ["https://api.mdblist.com/user?apikey=new"]);
    site.status.set(403);
    assert_eq!(check(), KeyAnswer::Refused);
    site.status.set(503);
    assert_eq!(check(), KeyAnswer::Unreachable);
}

// Open scores

#[test]
fn reads_the_newest_score_out_of_a_hundred() {
    let read = |scores: &[&str]| -> Option<Vec<String>> {
        let rows: Vec<String> = scores.iter().map(|score| format!(r#"{{"score": {{"type": "literal", "value": "{score}"}}}}"#)).collect();
        let answer = format!(r#"{{"head": {{"vars": ["score"]}}, "results": {{"bindings": [{}]}}}}"#, rows.join(", "));
        Some(OpenScores::read(answer.as_bytes())?.into_iter().map(|rating| rating.value).collect())
    };
    assert_eq!(read(&["82/100", "80/100"]).unwrap(), ["82"]);
    assert_eq!(read(&["8.1/10", "", "0/100", "101/100", "82", "61 / 100"]).unwrap(), ["61"]);
    assert_eq!(read(&[]), Some(Vec::new()));
    for odd in ["", "null", "[]", "<html>", r#"{"results": 1}"#] { assert_eq!(OpenScores::read(odd.as_bytes()), None) }
}

#[test]
fn asks_by_imdb_id_alone_and_only_once() {
    let asked: Rc<RefCell<Vec<Url>>> = Rc::default();
    let (noted, file) = (asked.clone(), file("open"));
    let fetch: Fetch = Rc::new(move |address| {
        noted.borrow_mut().push(address);
        Box::pin(async { Some((200, br#"{"results": {"bindings": [{"score": {"value": "82/100"}}]}}"#.to_vec())) })
    });
    let scores: &'static OpenScores = Box::leak(Box::new(OpenScores::with(file.clone(), fetch, Rc::new(Date::now))));
    let score = |id: &'static str| run_until(scores.metacritic(id)).map(|rating| rating.value);
    for odd in ["", "tt", "kitsu:12", "tt1\"} #", "tt1:2:3"] { assert_eq!(score(odd), None) }
    assert_eq!(score("tt0111161").as_deref(), Some("82"));
    assert_eq!(score("tt0111161").as_deref(), Some("82"));
    let asked = asked.borrow();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].host_str(), Some("query.wikidata.org"));
    assert!(asked[0].query_pairs().any(|(_, value)| value.contains("wdt:P345 \"tt0111161\"")));
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

// The file of a source

#[test]
fn sound_is_kept_under_its_name() {
    let kept = |codec: Codec| serde_json::to_string(&SoundFormat { codec: Some(codec), height: None, speakers: 2 }).unwrap();
    assert!(kept(Codec::Flac).contains(r#""codec":"flac""#));
    for codec in Codec::ALL { assert_eq!(serde_json::from_str::<SoundFormat>(&kept(*codec)).unwrap().codec, Some(*codec)) }
}

#[test]
fn keeps_the_newest_files_on_the_device() {
    Settings::alone();
    let file = OpenedFile {
        width: 1920,
        height: 1080,
        range: "SDR".into(),
        codec: "HEVC".into(),
        sound: Some(SoundFormat { codec: Some(Codec::Flac), height: Some(Height::Atmos), speakers: 2 }),
    };
    let one = Source { id: "a".into(), file: Some("[Group] Dust Choir - 05.mkv".into()), size: Some(900), ..Source::default() };
    file.keep_at(&OpenedFile::key_of(&one), Date::from_1970(1.0));
    assert_eq!(OpenedFile::known().get(&one).as_ref(), Some(&file));
    // The add-on says something else about the same file the next day.
    let later = Source { id: "b".into(), description: Some("👤 12".into()), ..one.clone() };
    assert_eq!(OpenedFile::known().get(&later).as_ref(), Some(&file));
    // "05.mkv" could be anyone's.
    let short = |id: &str| OpenedFile::key_of(&Source { id: id.into(), file: Some("05.mkv".into()), ..Source::default() });
    assert_ne!(short("a"), short("b"));
    for number in 0..OpenedFile::MOST { file.keep_at(&number.to_string(), Date::from_1970(number as f64 + 2.0)) }
    assert_eq!(OpenedFile::known().get(&one), None);
    assert_eq!(OpenedFile::known().len(), OpenedFile::MOST);
}

// What plays next

fn any_episode(season: Option<i64>, number: Option<i64>) -> Episode {
    Episode { id: format!("{}:{}", season.unwrap_or(-1), number.unwrap_or(-1)), title: "Night Shift".into(), season, episode: number, ..Episode::default() }
}

fn episode(season: i64, number: i64) -> Episode { any_episode(Some(season), Some(number)) }
fn seen(season: i64, number: i64) -> Episode { Episode { watched: true, ..episode(season, number) } }
fn upcoming(season: i64, number: i64) -> Episode { Episode { upcoming: true, ..episode(season, number) } }

fn series(videos: &[Episode], last: Option<&str>, progress: f64) -> Details {
    Details { name: "Kestrel Station".into(), last_video: last.map(str::to_owned), progress, videos: videos.to_vec(), ..Details::default() }
}

fn next(videos: &[Episode], last: Option<&str>, progress: f64) -> Option<NextUp> { NextUp::of(&series(videos, last, progress)) }
fn next_id(videos: &[Episode], last: Option<&str>, progress: f64) -> Option<String> { next(videos, last, progress).map(|next| next.id) }

/// What Play starts, whether that is once more, and where the page opens.
fn opened(videos: &[Episode], last: Option<&str>, progress: f64) -> [String; 3] {
    let details = series(videos, last, progress);
    let next = NextUp::of(&details).unwrap();
    [next.id.clone(), if next.is_again { "again" } else { "new" }.into(), next.opens_at(&details).into()]
}

#[test]
fn films_need_none() {
    assert_eq!(next(&[], None, 0.0), None);
    assert_eq!(next(&[], Some("tt1"), 0.4), None);
    let film = next(&[any_episode(None, None)], Some("-1:-1"), 0.4).unwrap();
    assert!(film.id == "-1:-1" && film.label().is_none() && film.short().is_none() && film.is_continued);
}

#[test]
fn it_has_words() {
    Settings::alone();
    AppLanguage::set("en");
    let first = next(&[episode(1, 2)], None, 0.0).unwrap();
    assert!(first.label().as_deref() == Some("S1 E2, Night Shift") && first.short().as_deref() == Some("S1 E2") && !first.is_continued);
}

#[test]
fn continues_the_unfinished_one() {
    let all = [seen(1, 1), episode(1, 2), episode(1, 3)];
    let found = next(&all, Some("1:2"), 0.5).unwrap();
    assert!(found.id == "1:2" && found.is_continued);
    assert_eq!(next_id(&all, Some("1:2"), 0.95).as_deref(), Some("1:3"));
    // The core moved on to it, but it wasn't started.
    let moved = next(&all, Some("1:2"), 0.0).unwrap();
    assert!(moved.id == "1:2" && !moved.is_continued);
}

#[test]
fn then_the_first_unwatched_after_it() {
    let all = [episode(0, 1), episode(2, 1), episode(1, 3), seen(1, 2), episode(1, 1)];
    assert_eq!(next_id(&all, Some("1:2"), 0.0).as_deref(), Some("1:3"));
    let again = next(&all, Some("1:2"), 0.8).unwrap();
    assert!(again.id == "1:2" && again.is_continued);
    assert_eq!(next_id(&all, None, 0.0).as_deref(), Some("1:1"));
    assert_eq!(next_id(&[episode(1, 1), seen(1, 2), seen(1, 3)], Some("1:3"), 0.0).as_deref(), Some("1:1"));
}

#[test]
fn specials_never_come_by_themselves() {
    let all = [episode(0, 1), episode(0, 2), episode(1, 1)];
    assert_eq!(next_id(&all, None, 0.0).as_deref(), Some("1:1"));
    assert_eq!(next_id(&all, Some("0:1"), 0.4).as_deref(), Some("0:1"));
    assert_eq!(next_id(&all, Some("0:1"), 1.0).as_deref(), Some("1:1"));
    assert_eq!(next_id(&all[..2], None, 0.0).as_deref(), Some("0:1"));
}

#[test]
fn not_what_is_still_to_come() {
    let all = [seen(1, 1), seen(1, 2), upcoming(1, 3)];
    assert_eq!(next_id(&all, Some("1:2"), 1.0).as_deref(), Some("1:1"));
    assert_eq!(next_id(&all, Some("1:3"), 0.0).as_deref(), Some("1:1"));
    assert_eq!(next_id(&all[2..], None, 0.0).as_deref(), Some("1:3"));
}

#[test]
fn a_finished_last_episode_starts_over() {
    assert_eq!(opened(&[seen(1, 1), episode(1, 2)], Some("1:2"), 0.97), ["1:1", "again", "1:1"]);
    assert_eq!(opened(&[episode(1, 1)], Some("1:1"), 0.97), ["1:1", "again", "1:1"]);
}

#[test]
fn whoever_is_up_to_date_is_where_it_goes_on() {
    let all: Vec<Episode> = (1..=2).flat_map(|season| (1..=3).map(move |number| seen(season, number))).collect();
    let coming = [upcoming(2, 4), upcoming(2, 5)];
    let both = [all.clone(), coming.to_vec()].concat();
    assert_eq!(opened(&both, Some("2:3"), 1.0), ["1:1", "again", "2:4"]);
    // The core has already moved on, or nobody knows where they were last.
    assert_eq!(opened(&both, Some("2:4"), 0.0), ["1:1", "again", "2:4"]);
    assert_eq!(opened(&both, None, 0.0), ["1:1", "again", "2:4"]);
    assert_eq!(opened(&all, Some("2:3"), 1.0), ["1:1", "again", "1:1"], "the series is over");
    // They began late, and the ones before are still unwatched.
    let late: Vec<Episode> = (1..=15).map(|number| episode(1, number)).chain((16..=19).map(|number| seen(1, number))).collect();
    assert_eq!(opened(&[late.clone(), vec![upcoming(1, 20)]].concat(), Some("1:19"), 1.0), ["1:1", "new", "1:20"]);
    assert_eq!(opened(&late, Some("1:19"), 1.0), ["1:1", "new", "1:1"]);
    assert_eq!(opened(&[late, vec![episode(1, 20), upcoming(1, 21)]].concat(), Some("1:19"), 1.0), ["1:20", "new", "1:20"]);
    // In the middle of one, or before the first one.
    assert_eq!(opened(&both, Some("1:2"), 0.4), ["1:2", "new", "1:2"]);
    assert_eq!(opened(&[seen(1, 1), episode(1, 2), upcoming(1, 3)], Some("1:1"), 1.0), ["1:2", "new", "1:2"]);
    assert_eq!(opened(&coming, None, 0.0), ["2:4", "new", "2:4"]);
    assert_eq!(opened(&[episode(0, 1)], Some("0:1"), 0.0), ["0:1", "new", "0:1"], "nothing of it was seen");
}

#[test]
fn what_follows() {
    let after = |id: &str, videos: &[Episode]| series(videos, None, 0.0).episode_after(id).map(|episode| episode.id);
    let all = [episode(0, 1), episode(2, 1), seen(1, 2), episode(1, 1), upcoming(2, 2)];
    assert_eq!(after("1:1", &all).as_deref(), Some("1:2")); // also one that was seen before
    assert_eq!(after("1:2", &all).as_deref(), Some("2:1"));
    for id in ["2:1", "0:1", "x"] { assert_eq!(after(id, &all), None) }
    assert_eq!(after("x", &["x", "y"].map(|id| Episode { id: id.into(), title: id.into(), ..Episode::default() })), None);
}

#[test]
fn many_follow_as_one_after_the_other() {
    let mut all = vec![episode(0, 1), episode(0, 2)];
    all.extend((1..=1100).rev().map(|number| Episode { watched: number < 20, ..episode(1, number) }));
    all.extend([episode(2, 1), any_episode(Some(2), None), episode(2, 3), upcoming(3, 1), episode(3, 2)]);
    let details = series(&all, None, 0.0);
    let after = |start: &str| details.episodes_after(start, 30).into_iter().map(|episode| episode.id).collect::<Vec<_>>();
    for start in ["1:1", "1:1080", "1:1099", "1:1100", "2:1", "2:3", "3:1", "0:1", "x"] {
        let (mut one, mut last) = (Vec::new(), start.to_owned());
        while one.len() < 30 && let Some(next) = details.episode_after(&last) { one.push(next.id.clone()); last = next.id; }
        assert_eq!(after(start), one, "after {start}");
    }
    let expected: Vec<String> = (1081..=1100).map(|number| format!("1:{number}")).chain(["2:1".into(), "2:3".into()]).collect();
    assert_eq!(after("1:1080"), expected, "one without a number ends it");
    assert_eq!(after("1:1").len(), 30);
}

#[test]
fn a_season_can_go_on_in_another_series() {
    let all = series(&[episode(1, 1), episode(1, 2), episode(0, 1)], None, 0.0);
    assert!(all.is_last("1:2") && !all.is_last("1:1") && !all.is_last("0:1"));
    assert!(!series(&[episode(1, 1), upcoming(1, 2)], None, 0.0).is_last("1:1"), "it goes on here");
    let out = |released: Option<f64>| Episode { released: released.map(|seconds| Date::now() + seconds), ..episode(1, 1) };
    assert_eq!(series(&[out(None)], None, 0.0).opening(), None, "it may only be announced");
    assert_eq!(series(&[out(Some(3600.0))], None, 0.0).opening(), None);
    assert_eq!(series(&[episode(1, 2), episode(0, 1), out(Some(-3600.0))], None, 0.0).opening().map(|episode| episode.id).as_deref(), Some("1:1"));
}

#[test]
fn spoilers_are_covered() {
    let one = Episode { overview: Some("Who did it".into()), ..episode(1, 2) };
    let covered = one.covered_if(true);
    assert!(covered.title.is_empty() && covered.overview.is_none() && covered.label() == "S1 E2");
    assert_eq!(*one.covered_if(false), one);
    assert_eq!(seen(1, 2).covered_if(true).title, "Night Shift");
}

#[test]
fn a_story_is_on_one_line_or_there_is_none() {
    let story = |overview: Option<&str>| Episode { overview: overview.map(str::to_owned), ..episode(1, 2) }.story();
    assert_eq!(story(None), None);
    assert_eq!(story(Some(" \n")), None);
    assert_eq!(story(Some("Who did it?\n\nThey  did.")).as_deref(), Some("Who did it? They did."));
}

// Titles like others

#[test]
fn genres_are_known_by_all_their_names() {
    assert_eq!(AlikeGenres::usual(&["Science Fiction", "drama", "Action & Adventure", "Sci-Fi/Fantasy", "Musical", "Drama", "Komödie", ""]),
               ["Sci-Fi", "Drama", "Action", "Adventure", "Fantasy", "Music", "Komödie"]);
}

#[test]
fn reads_what_an_addon_says() {
    let answer = br#"{"meta": {"id": "tt1", "type": "movie", "name": "Heat", "poster": "https://pictures.example/tt1.jpg", "releaseInfo": "1995",
        "released": "1995-12-15T00:00:00.000Z", "genres": ["Crime"], "director": ["M. Mann"], "writer": ["M. Mann", "B. Lee"],
        "cast": ["A. P."], "country": "France, United States", "imdbRating": "8.3", "description": "A film."}}"#;
    let all = AlikeTitle::read(answer).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].id.as_str(), all[0].name.as_str(), all[0].year()), ("tt1", "Heat", Some(1995)));
    assert_eq!(all[0].genres, ["Crime"]);
    assert_eq!(all[0].rating, Some(8.3));
    let some = AlikeTitle::read(br#"{"metas": [7, {"id": "x"}, {"id": "tt2", "type": "movie", "name": "Mob"}]}"#).unwrap();
    assert_eq!(some.iter().map(|title| title.id.as_str()).collect::<Vec<_>>(), ["tt2"]);
    for odd in ["", "null", "<html>"] { assert!(AlikeTitle::read(odd.as_bytes()).is_none()) }
}
