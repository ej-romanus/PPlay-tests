//! Subtitles from the internet.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use pplay_base::exec::{millis, run_until};

use super::*;
use crate::core::Url;
use crate::player::skips::VideoNumber;
use crate::shell::TitleRef;

fn number(id: &str, kind: &str, video: Option<&str>) -> VideoNumber { VideoNumber::of(&TitleRef::new(kind, id, "A"), video).unwrap() }

fn one(name: &str, group: Option<&str>) -> OnlineSubtitle {
    let url = Url::parse(&format!("https://subs.example/{}", name.len())).unwrap();
    OnlineSubtitle { url, language: "eng".to_owned(), name: name.to_owned(), group: group.map(str::to_owned) }
}

#[test]
fn asks_by_the_number_on_imdb() {
    let address = |id, kind, video| OnlineSubtitle::address(&number(id, kind, video)).map(String::from);
    assert_eq!(address("tt0816692", "movie", None).unwrap(), "https://opensubtitles-v3.strem.io/subtitles/movie/tt0816692.json");
    assert_eq!(address("tt0903747", "series", Some("tt0903747:1:2")).unwrap(), "https://opensubtitles-v3.strem.io/subtitles/series/tt0903747%3A1%3A2.json");
    assert_eq!(address("tt0903747", "series", None), None, "which episode isn't known");
    assert_eq!(address("kitsu:7442", "series", Some("kitsu:7442:5")), None);
}

#[test]
fn reads_what_the_site_says() {
    let answer = r#"
        {"subtitles":[{"id":"1","url":"https://subs5.strem.io/en/download/file/1","lang":"eng","m":"i","g":"1","subtitleFileName":"A.2014.720p.BluRay.x264-DAA-HI.srt",
        "releaseGroup":"DAA","fpsMilli":23976,"season":0},{"id":"2","url":"https://subs5.strem.io/en/download/file/1","lang":"eng"},{"url":"file:///etc/hosts","lang":"eng"},
        {"url":7},"no",{"url":"https://subs5.strem.io/en/download/file/3","lang":"pob","movieReleaseName":"A 2014"},{"url":"https://subs5.strem.io/en/download/file/4"}]}"#;
    let list = OnlineSubtitle::read(answer.as_bytes()).unwrap();
    let told: Vec<(&str, &str)> = list.iter().map(|one| (one.name.as_str(), one.language.as_str())).collect();
    assert_eq!(told, [("A.2014.720p.BluRay.x264-DAA-HI", "eng"), ("A 2014", "pob"), ("", "")], "each file once, and nothing from this device");
    assert!(list[0].group.as_deref() == Some("DAA") && list[0].is_for_deaf());
    assert_eq!(list[0].for_player().label().kind, TrackKind::Deaf);
    assert_eq!(OnlineSubtitle::read(b"<html>"), None);
    assert_eq!(OnlineSubtitle::read(br#"{"subtitles":[]}"#), Some(Vec::new()));
}

/// Or a player would take all of a film's lines for its signs, or for the director's words.
#[test]
fn a_films_name_says_nothing_about_its_subtitles() {
    for name in ["Signs.2002.1080p.BluRay.x264-A", "Alien.Directors.Cut.1979.BluRay", "Hi.Mom.1970.DVDRip"] {
        assert_eq!(one(name, None).for_player().label().kind, TrackKind::Dialogue, "{name}");
    }
}

#[test]
fn knows_which_copy_it_was_made_for() {
    for (file, name, group, fits) in [
        ("Film.2014.1080p.BluRay.x264-DAA.mkv", "Film.2014.1080p.BluRay.x264-DAA", None, SubtitleMatch::Same),
        ("Film.2014.1080p.BluRay.x264-DAA.mkv", "film 2014 1080p bluray x264 daa", None, SubtitleMatch::Same),
        ("Film.2014.2160p.BluRay.REMUX-DAA.mkv", "Film.2014.720p.BluRay.x264-DAA-HI", Some("DAA"), SubtitleMatch::Same),
        ("Film.2014.2160p.UHD.BluRay.REMUX-FGT.mkv", "Film.2014.720p.BluRay.x264-DAA", None, SubtitleMatch::Alike),
        ("Film.2014.1080p.WEB-DL.H264-NTb.mkv", "Film.2014.1080p.WEBRip.x264-ION10", None, SubtitleMatch::Alike),
        ("Film.2014.1080p.WEB-DL.H264-NTb.mkv", "Film.2014.720p.BluRay.x264-DAA", None, SubtitleMatch::Other),
        ("Film.2014.Extended.1080p.BluRay.x264-DAA.mkv", "Film.2014.1080p.BluRay.x264-DAA", None, SubtitleMatch::Other),
        ("Film.2014.1080p.BluRay.x264-DAA.mkv", "Film.2014.Theatrical.Cut.1080p.BluRay.x264-AB", None, SubtitleMatch::Alike),
        ("film.mp4", "Film.2014.720p.BluRay.x264-DAA", None, SubtitleMatch::Unknown),
        ("", "Film.2014.720p.BluRay.x264-DAA", None, SubtitleMatch::Unknown),
        ("Film.2014.1080p.BluRay.x264-DAA.mkv", "", None, SubtitleMatch::Unknown),
    ] {
        assert_eq!(ReleaseName::new(file).fits(&one(name, group)), fits, "{file} and {name}");
    }
}

#[test]
fn guesses_what_a_file_is() {
    for (file, name, place) in [("Big.Buck.Bunny.2008.1080p.mkv", "Big Buck Bunny", None),
        ("Breaking.Bad.S01E02.720p.BluRay.mkv", "Breaking Bad", Some((1, 2))),
        ("1917.2019.2160p.mkv", "1917", None), ("Sintel (2010) [1080p].mp4", "Sintel", None), ("[Group] Some Show - s2 e10.mkv", "Some Show", Some((2, 10))),
        ("holiday.mov", "holiday", None), ("", "", None)] {
        let guess = ReleaseName::guess(file);
        assert_eq!((guess.name.as_str(), guess.season.zip(guess.episode)), (name, place), "{file}");
    }
    assert_eq!((ReleaseName::guess("1917.2019.2160p.mkv").year, ReleaseName::guess("Dune.1080p.mkv").year), (Some(2019), None));
}

/// Answers without a network, and keeps what it was asked.
#[derive(Default)]
struct Internet { asked: RefCell<Vec<String>>, answers: RefCell<Vec<(&'static str, u16, String)>> }

fn internet(answers: Vec<(&'static str, u16, String)>) -> Rc<Internet> { Rc::new(Internet { asked: RefCell::default(), answers: RefCell::new(answers) }) }

fn list(names: &[&str]) -> String {
    let lines: Vec<String> =
        names.iter().enumerate().map(|(place, name)| format!(r#"{{"url":"https://subs.example/{place}","lang":"eng","subtitleFileName":"{name}.srt"}}"#)).collect();
    format!(r#"{{"subtitles":[{}]}}"#, lines.join(","))
}

fn search(internet: &Rc<Internet>, id: Option<&str>, kind: &str) -> Rc<SubtitleSearch> {
    let site = internet.clone();
    SubtitleSearch::with(id.map(|id| number(id, kind, Some(id))), Rc::new(move |address| {
        site.asked.borrow_mut().push(address.to_string());
        let found = site.answers.borrow().iter().find(|(part, ..)| address.as_str().contains(part))
            .map(|(_, status, answer)| (*status, answer.clone().into_bytes()));
        Box::pin(async move { found })
    }))
}

async fn settle(search: &SubtitleSearch) { for _ in 0..1000 { if search.state.get() == SearchState::Seeking { millis(10).await } } }
fn names(search: &SubtitleSearch) -> Vec<String> { search.found.get().into_iter().map(|one| one.subtitle.name).collect() }

#[test]
fn the_best_for_this_copy_comes_first() {
    run_until(async {
        let all = ["A.2014.HDTV.x264-LOL", "A.2014.WEBRip.x264-ONE", "A", "A.2014.1080p.WEB-DL.x264-TWO", "A.2014.720p.WEB-DL-THREE"];
        let site = internet(vec![("movie/tt1.json", 200, list(&all))]);
        let search = search(&site, Some("tt1"), "movie");
        search.look("A.2014.2160p.WEB-DL.H265-TWO.mkv");
        assert_eq!(search.state.get(), SearchState::Seeking);
        settle(&search).await;
        assert_eq!(search.state.get(), SearchState::Done);
        assert_eq!(names(&search), [all[3], all[1], all[4], all[2], all[0]]);
        search.look("A.2014.2160p.WEB-DL.H265-TWO.mkv");
        settle(&search).await;
        assert_eq!(site.asked.borrow().len(), 1, "it only asks once");
        assert!(site.asked.borrow().iter().all(|address| !address.contains("TWO")), "nobody hears what the file is called");
    });
}

#[test]
fn tries_again_without_an_answer() {
    run_until(async {
        let site = internet(Vec::new());
        let search = search(&site, Some("tt1"), "movie");
        search.look("");
        settle(&search).await;
        assert_eq!(search.state.get(), SearchState::Failed);
        site.answers.borrow_mut().push(("tt1", 404, String::new()));
        search.look("");
        settle(&search).await;
        assert!(search.state.get() == SearchState::Done && search.found.get().is_empty());
    });
}

/// OpenSubtitles doesn't know the numbers of the sites for anime.
#[test]
fn anime_is_looked_up_on_imdb() {
    run_until(async {
        let site = internet(vec![
            ("source=kitsu&id=7", 200, r#"{"myanimelist":70,"imdb":"tt5","thetvdb-season":2}"#.to_owned()),
            ("imdb?id=tt5", 200, r#"[{"myanimelist":70,"kitsu":7,"imdb":"tt5","media":"TV","thetvdb-season":2}]"#.to_owned()),
            ("series/tt5%3A2%3A3.json", 200, list(&["A.S02E03"])),
        ]);
        let search = search(&site, Some("kitsu:7:3"), "series");
        search.look("");
        settle(&search).await;
        assert_eq!(names(&search), ["A.S02E03"]);
    });
}

#[test]
fn another_title_can_be_named() {
    run_until(async {
        let site = internet(vec![
            ("series/tt2%3A1%3A4.json", 200, list(&["B.S01E04"])), ("series/tt2%3A1%3A6.json", 200, list(&["B.S01E06"])), ("movie/tt1.json", 200, list(&["A"])),
        ]);
        let search = search(&site, Some("tt1"), "movie");
        let other = || search.other.get().unwrap();
        search.look("");
        settle(&search).await;
        search.pick(&TitleRef::new("series", "tt2", "B"), Some(1), Some(4), "");
        settle(&search).await;
        assert!(other().name == "B" && names(&search) == ["B.S01E04"]);
        search.step_after(0, 1, "", Duration::from_millis(100));
        search.step_after(0, 1, "", Duration::from_millis(100));
        assert!(search.found.get().is_empty() && search.state.get() == SearchState::Seeking);
        settle(&search).await;
        assert!(other().number.episode == Some(6) && names(&search) == ["B.S01E06"]);
        assert!(site.asked.borrow().iter().all(|address| !address.contains("%3A5")), "nobody asked for the episode in between");
        search.step_after(1, 0, "", Duration::from_millis(1));
        assert_eq!((other().number.season, other().number.episode), (Some(2), Some(1)));
        search.forget_other("");
        settle(&search).await;
        assert!(search.other.get().is_none() && names(&search) == ["A"]);
    });
}

#[test]
fn a_file_that_nobody_knows_asks_nothing() {
    let site = internet(Vec::new());
    let search = search(&site, None, "movie");
    search.look("Holiday.mp4");
    assert!(!search.knows_film() && search.state.get() == SearchState::Waiting);
    assert!(site.asked.borrow().is_empty());
}

#[test]
fn the_likeliest_few_go_to_the_player() {
    let found = |number: i32, language: &str, name: &str, fits| {
        let url = Url::parse(&format!("https://subs.example/{number}")).unwrap();
        FoundSubtitle { subtitle: OnlineSubtitle { url, language: language.to_owned(), name: name.to_owned(), group: None }, fits }
    };
    let all = [found(1, "eng", "A", SubtitleMatch::Unknown), found(2, "dut", "A", SubtitleMatch::Same), found(3, "eng", "A SDH", SubtitleMatch::Same),
        found(4, "eng", "A", SubtitleMatch::Alike), found(5, "eng", "A", SubtitleMatch::Same), found(6, "eng", "A", SubtitleMatch::Other)];
    let best = |for_deaf, address| SubtitleSearch::best(&all, "en", None, for_deaf, address).iter().map(|one| one.url.path().to_owned()).collect::<Vec<_>>();
    assert_eq!(best(false, None), ["/5", "/4", "/1"]);
    assert_eq!(best(true, None), ["/3", "/5", "/4"]);
    assert_eq!(best(false, Some("https://subs.example/6")), ["/6", "/5", "/4"]);
}
