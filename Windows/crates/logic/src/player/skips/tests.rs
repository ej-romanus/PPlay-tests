use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use pplay_base::AppLanguage;
use pplay_base::dates::Date;
use pplay_base::exec::run_until;

use super::*;
use crate::anime::Site;
use crate::core::Url;
use crate::player::next::UpNext;
use crate::player::{Chapter, Resume, SkipChoice};
use crate::shell::TitleRef;

fn chapters(all: &[(&str, f64)], length: f64) -> Vec<Chapter> { Chapter::all(all, length) }
fn sure(kind: SkipKind, start: f64, end: f64) -> SkipPart { SkipPart { is_sure: true, ..SkipPart::new(kind, start, end) } }
fn kinds(parts: &[SkipPart]) -> Vec<SkipKind> { parts.iter().map(|part| part.kind).collect() }
fn starts(parts: &[SkipPart]) -> Vec<f64> { parts.iter().map(|part| part.start).collect() }

#[test]
fn chapters_end_where_the_next_one_starts() {
    let chapters = chapters(&[("Arrival", 0.0), ("Chapter 02", 60.0), ("The Reply", 200.0), ("Lost", 900.0)], 600.0);
    let chapter = |title: &str, start, end| Chapter { title: title.to_owned(), start, end };
    assert_eq!(chapters, [chapter("Arrival", 0.0, 60.0), chapter("", 60.0, 200.0), chapter("The Reply", 200.0, 600.0)]);
    assert_eq!(Chapter::at(&chapters, 199.0).map(|chapter| chapter.start), Some(60.0));
    assert_eq!(Chapter::at(&chapters, 200.0).map(|chapter| chapter.title.as_str()), Some("The Reply"));
    assert!(Chapter::at(&[], 5.0).is_none());
}

#[test]
fn numbers_are_no_names() {
    for title in ["Chapter 4", "4", "Kapitel 12", "00:12:31.100", "", "  ", "Chapitre 3"] {
        assert_eq!(chapters(&[(title, 0.0)], 10.0)[0].title, "", "{title}");
    }
}

#[test]
fn names_of_parts() {
    let check = |names: &[&str], kind| for name in names { assert_eq!(SkipNames::kind(name), kind, "{name}") };
    check(&["Opening", "OP", "OP1", "Intro", "Main Titles", "Vorspann", "Générique", "オープニング", "Opening Credits", "Опенинг", "Sigla"], Some(SkipKind::Opening));
    check(&["Credits", "End Credits", "ED", "Ending", "Abspann", "Générique de fin", "エンディング", "Outro", "Sigla finale"], Some(SkipKind::Credits));
    check(&["Recap", "Previously on Lost", "Was bisher geschah", "前回のあらすじ"], Some(SkipKind::Recap));
    let scenes = ["Post-credits scene", "Cold open", "Operation", "Credits Scene", "Opening night", "Introspection", "Education", "The Reply", "", "No intro"];
    check(&scenes, None);
}

#[test]
fn plain_credits_at_the_start_are_an_opening() {
    let chapters = chapters(&[("Scene", 0.0), ("Credits", 60.0), ("Scene", 150.0), ("Credits", 1300.0)], 1400.0);
    let parts = SkipNames::parts(&chapters);
    assert_eq!(kinds(&parts), [SkipKind::Opening, SkipKind::Credits]);
    assert!(parts.iter().all(|part| part.is_sure));
}

#[test]
fn ninety_seconds_on_a_disc_of_anime() {
    let chapters = chapters(&[("", 0.0), ("", 120.0), ("", 210.0), ("", 1290.0), ("", 1380.0)], 1440.0);
    assert_eq!(kinds(&SkipNames::unnamed(&chapters, 1440.0, &[])), [SkipKind::Opening, SkipKind::Credits]);
    assert_eq!(kinds(&SkipNames::unnamed(&chapters, 1440.0, &[sure(SkipKind::Opening, 0.0, 90.0)])), [SkipKind::Credits]);
}

// What the lists say together.

fn opening(start: f64, end: f64, source: &'static str, weight: f64) -> SkipPart { SkipPart { source, weight, ..SkipPart::new(SkipKind::Opening, start, end) } }
fn sureness(parts: &[SkipPart]) -> Vec<bool> { parts.iter().map(|part| part.is_sure).collect() }

#[test]
fn two_that_agree_are_sure() {
    let parts = SkipVote::settled(&[opening(60.0, 150.0, "A", 1.0), opening(62.0, 149.0, "B", 1.0)], false);
    assert_eq!(sureness(&parts), [true]);
    // Rather a little early.
    assert_eq!(parts[0].end, 149.0);
}

#[test]
fn one_alone_is_sure_only_at_the_end() {
    assert_eq!(sureness(&SkipVote::settled(&[opening(60.0, 150.0, "A", 1.0)], false)), [false]);
    assert_eq!(sureness(&SkipVote::settled(&[opening(60.0, 150.0, "A", 1.0)], true)), [true]);
    assert_eq!(sureness(&SkipVote::settled(&[opening(60.0, 150.0, "A", 0.5)], true)), [false]);
}

#[test]
fn two_that_differ_only_give_buttons() {
    assert_eq!(sureness(&SkipVote::settled(&[opening(60.0, 150.0, "A", 1.0), opening(400.0, 490.0, "B", 1.0)], true)), [false, false]);
}

#[test]
fn a_weak_guess_next_to_a_good_one_is_left_out() {
    let parts = SkipVote::settled(&[opening(60.0, 150.0, "A", 1.0), opening(400.0, 490.0, "B", 0.4)], true);
    assert_eq!((starts(&parts), sureness(&parts)), (vec![60.0], vec![true]));
}

#[test]
fn a_list_counts_once() {
    assert_eq!(sureness(&SkipVote::settled(&[opening(60.0, 150.0, "A", 1.0), opening(61.0, 151.0, "A", 1.0)], false)), [false]);
}

#[test]
fn moves_to_the_chapters_of_this_copy() {
    let chapters = chapters(&[("", 0.0), ("", 95.0), ("", 185.0), ("", 900.0)], 1400.0);
    assert_eq!(starts(&SkipVote::fitted(&[opening(60.0, 150.0, "A", 1.0)], &chapters)), [95.0]);
    assert_eq!(starts(&SkipVote::fitted(&[opening(60.0, 150.0, "A", 1.0)], &[])), [60.0]);
}

#[test]
fn the_films_own_chapters_come_first() {
    let chapters = chapters(&[("Scene", 0.0), ("Opening", 90.0), ("Scene", 180.0)], 1400.0);
    let credits = SkipPart { source: "A", ..SkipPart::new(SkipKind::Credits, 1300.0, 1400.0) };
    let parts = SkipVote::all(&[opening(10.0, 100.0, "A", 1.0), credits], &chapters, 1400.0, false);
    assert_eq!(kinds(&parts), [SkipKind::Opening, SkipKind::Credits]);
    assert_eq!(parts[0].start, 90.0);
}

// The lists.

fn number(kind: &str, id: &str, video: Option<&str>) -> Option<VideoNumber> { VideoNumber::of(&TitleRef::new(kind, id, "A name"), video) }
fn episode() -> VideoNumber { number("series", "tt0903747", Some("tt0903747:1:2")).unwrap() }
fn read(list: SkipList, json: &str, length: f64) -> SkipAnswer { list.read(serde_json::from_str(json).ok().as_ref(), &episode(), length) }

#[test]
fn numbers() {
    let episode = episode();
    assert_eq!((episode.number.as_str(), episode.season, episode.episode, episode.is_series), ("tt0903747", Some(1), Some(2), true));
    let anime = number("series", "kitsu:7442", Some("kitsu:7442:5")).unwrap();
    assert_eq!((anime.site, anime.number.as_str(), anime.season, anime.episode), (Site::Kitsu, "7442", None, Some(5)));
    let film = number("movie", "tmdb:1396", None).unwrap();
    assert_eq!((film.site, film.is_series), (Site::Tmdb, false));
    assert!(number("movie", "home:the-film", Some("home:the-film")).is_none());
    // The add-on's own title with IMDb's episodes.
    assert_eq!(number("series", "home:7", Some("tt0903747:3:4")).and_then(|number| number.season), Some(3));
}

/// Nothing about the viewer or the source goes to them.
#[test]
fn only_numbers_and_the_length_are_sent() {
    let sent = |video: &VideoNumber, length| SkipList::addresses(video, length).into_iter().map(|(_, address)| address.to_string()).collect::<Vec<_>>();
    assert_eq!(sent(&episode(), 3000.0), [
        "https://api.theintrodb.org/v4/media?duration_ms=3000000&episode=2&imdb_id=tt0903747&season=1",
        "https://api.introdb.app/segments?episode=2&imdb_id=tt0903747&season=1",
        "https://api.skipdb.tv/api/segments?duration=3000&episode=2&imdb_id=tt0903747&season=1",
        "https://introhater.com/api/v1/segments/tt0903747:1:2",
    ]);
    assert_eq!(sent(&number("movie", "tt1254207", Some("tt1254207")).unwrap(), 0.0), [
        "https://api.theintrodb.org/v4/media?imdb_id=tt1254207", "https://api.introdb.app/segments?imdb_id=tt1254207&is_movie=true",
        "https://api.skipdb.tv/api/segments?imdb_id=tt1254207",
    ]);
}

#[test]
fn the_intro_db() {
    let json = r#"{"intro":[{"start_ms":null,"end_ms":62000,"confidence":0.9},{"start_ms":900000,"end_ms":960000,"confidence":0.2}],"credits":[{"start_ms":2900000,"end_ms":null}],"recap":[]}"#;
    let parts = read(SkipList::TheIntroDB, json, 3000.0).parts;
    assert_eq!(kinds(&parts), [SkipKind::Opening, SkipKind::Credits]);
    assert_eq!(starts(&parts), [0.0, 2900.0]);
    assert_eq!(parts.iter().map(|part| part.end).collect::<Vec<_>>(), [62.0, 3000.0]);
}

#[test]
fn intro_db() {
    let json = r#"{"intro":{"start_sec":61.5,"end_sec":150,"confidence":1},"recap":null,"outro":{"start_ms":2950000,"end_ms":3002000}}"#;
    let parts = read(SkipList::IntroDB, json, 3000.0).parts;
    assert_eq!((starts(&parts), parts[1].end), (vec![61.5, 2950.0], 3000.0));
}

#[test]
fn skip_db() {
    let json = r#"{"segments":{"intro":{"start_ms":60000,"end_ms":150000,"match":"out-of-range"},"no_intro":false}}"#;
    assert_eq!(read(SkipList::SkipDB, json, 3000.0).parts.iter().map(|part| part.weight).collect::<Vec<_>>(), [0.4]);
    assert!(read(SkipList::SkipDB, r#"{"segments":{"no_intro":true}}"#, 3000.0).has_no_opening);
    assert!(read(SkipList::IntroDB, r#"{"intro":{"start_ms":0,"end_ms":0}}"#, 3000.0).has_no_opening);
}

#[test]
fn intro_hater() {
    let parts = read(SkipList::IntroHater, r#"
        [{"videoId":"tt0903747:1:2","start":60,"end":140,"label":"Intro"},
         {"videoId":"tt0903747:1:3","start":10,"end":90,"label":"Intro"},
         {"videoId":"tt0903747:1:2","start":116,"end":206,"label":"Intro"},
         {"videoId":"tt0903747:1:2","start":70,"end":150,"label":"Intro","seriesSkip":true},
         {"videoId":"tt0903747:1:2","start":70,"end":150,"label":"Intro","reportCount":2}]"#, 3000.0).parts;
    assert_eq!((starts(&parts), parts[0].weight), (vec![60.0], 0.5));
}

#[test]
fn ani_skip() {
    let parts = read(SkipList::AniSkip, r#"
        {"found":true,"results":[{"interval":{"startTime":90.5,"endTime":180.5},"skipType":"op","episodeLength":1440},
         {"interval":{"startTime":1300,"endTime":1390},"skipType":"mixed-ed","episodeLength":1500}]}"#, 1441.0).parts;
    assert_eq!(parts.iter().map(|part| (part.weight, part.is_mixed)).collect::<Vec<_>>(), [(1.0, false), (0.4, true)]);
}

#[test]
fn times_that_cant_be_right_are_left_out() {
    for json in [r#"{"intro":{"start_sec":60,"end_sec":61}}"#, r#"{"intro":{"start_sec":60,"end_sec":500}}"#, r#"{"intro":{"start_sec":150,"end_sec":60}}"#,
        r#"{"intro":{"start_sec":2950,"end_sec":3100}}"#, r#"{"error":"Not found"}"#] {
        assert!(read(SkipList::IntroDB, json, 3000.0).parts.is_empty(), "{json}");
    }
    assert!(read(SkipList::IntroHater, "not json", 3000.0).parts.is_empty());
}

fn finder(answer: impl Fn(&Url) -> Option<&'static str> + 'static) -> SkipFinder {
    SkipFinder {
        ask: Rc::new(move |address| { let said = answer(&address).map(|said| said.as_bytes().to_vec()); Box::pin(async move { said }) }),
        patience: Duration::from_secs(60),
    }
}

fn last(finder: SkipFinder, video: VideoNumber, length: f64) -> Vec<SkipPart> {
    run_until(async move {
        let (mut parts, mut last) = (finder.parts(video, length), Vec::new());
        while let Some(found) = parts.next().await { last = found }
        last
    })
}

#[test]
fn finds_as_they_answer() {
    let finder = finder(|address| match address.host_str()? {
        "api.theintrodb.org" => Some(r#"{"intro":[{"start_ms":60000,"end_ms":150000}]}"#),
        "api.introdb.app" => Some(r#"{"intro":{"start_sec":61,"end_sec":151}}"#),
        _ => None,
    });
    assert_eq!(sureness(&last(finder, episode(), 3000.0)), [true]);
}

#[test]
fn anime_goes_by_its_own_numbers() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let sees = asked.clone();
    let finder = finder(move |address| {
        sees.borrow_mut().push(address.to_string());
        if address.path().ends_with("/api/v2/ids") { return Some(r#"{"myanimelist":11061,"imdb":"tt2098220","thetvdb-season":1}"#) }
        (address.host_str() == Some("api.aniskip.com"))
            .then_some(r#"{"results":[{"interval":{"startTime":100,"endTime":190},"skipType":"op","episodeLength":1440}]}"#)
    });
    assert_eq!(starts(&last(finder, number("series", "kitsu:6448", Some("kitsu:6448:5")).unwrap(), 1440.0)), [100.0]);
    assert!(asked.borrow().iter().any(|address| address.contains("skip-times/11061/5")));
}

#[test]
fn what_the_lists_said_is_kept() {
    let folder = std::env::temp_dir().join(format!("PPlay Skips {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let time = Arc::new(AtomicI64::new(1_800_000_000));
    let memory = || { let time = time.clone(); SkipMemory::with(folder.clone(), 3000, move || Date::from_1970(time.load(Ordering::Relaxed) as f64)) };
    let asked = Rc::new(Cell::new(0));
    let ask = |memory: &SkipMemory, address: &str, says: Option<&'static str>| {
        let (memory, address, asked) = (memory.clone(), Url::parse(address).unwrap(), asked.clone());
        run_until(async move {
            let found = memory.ask(address, async |_| { asked.set(asked.get() + 1); says.map(|says| says.as_bytes().to_vec()) }).await;
            found.map(|found| String::from_utf8(found).unwrap())
        })
    };
    let plain = "https://lists.example/media?episode=2&imdb_id=tt1";
    let (kept, one, two) = (memory(), Some("one".to_owned()), Some("two".to_owned()));
    assert_eq!(ask(&kept, plain, None), None);
    assert_eq!(ask(&kept, plain, Some("one")), one);
    assert_eq!(ask(&kept, plain, None), one);
    assert_eq!(asked.get(), 2);
    // Another copy asks for itself, and without a connection what is known has to do.
    assert_eq!(ask(&kept, "https://lists.example/media?duration_ms=3000&episode=2&imdb_id=tt1", None), one);
    assert_eq!(asked.get(), 3);
    assert_eq!(ask(&kept, "https://lists.example/media?episode=3&imdb_id=tt1", None), None);
    time.fetch_add(15 * 24 * 60 * 60, Ordering::Relaxed);
    assert_eq!(ask(&kept, plain, Some("two")), two);
    assert_eq!(ask(&kept, plain, None), two);
    // It is on the device for the next start of the app too.
    assert_eq!(ask(&memory(), plain, None), two);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn only_agreed_credits_to_the_end_end_a_film() {
    let credits = |end, is_agreed| SkipPart { is_agreed, ..sure(SkipKind::Credits, 2350.0, end) };
    assert_eq!(UpNext::credits(2700.0, &[credits(2696.0, true)]), Some(2350.0));
    assert_eq!(UpNext::credits(2700.0, &[credits(2696.0, false)]), None);
    // Something of the story comes after them.
    assert_eq!(UpNext::credits(2700.0, &[credits(2600.0, true)]), None);
    assert_eq!(UpNext::credits(2700.0, &[credits(2660.0, true), sure(SkipKind::Preview, 2662.0, 2698.0)]), Some(2350.0));
}

// The button.

fn start() -> SkipPart { sure(SkipKind::Opening, 60.0, 150.0) }

fn skipper_of(choice: SkipChoice, parts: Vec<SkipPart>, is_series: bool) -> Skipper {
    let skipper = Skipper::new(move |_| choice);
    skipper.knows(parts, 1500.0, is_series);
    skipper
}
fn skipper(choice: SkipChoice, parts: Vec<SkipPart>) -> Skipper { skipper_of(choice, parts, true) }

#[test]
fn the_button_is_there_while_the_part_lasts() {
    let skipper = skipper(SkipChoice::Button, vec![start()]);
    assert!(skipper.moved(59.0, true).is_none() && skipper.offer.get().is_none());
    assert!(skipper.moved(60.0, true).is_none() && skipper.offer.get() == Some(SkipOffer::Skip(start())) && skipper.stands_alone.get());
    skipper.moved(140.0, true);
    assert!(skipper.stands_alone.get());
    skipper.moved(149.0, true);
    assert!(skipper.offer.get().is_none());
    skipper.moved(70.0, true);
    assert_eq!(skipper.take(), Some(150.0));
    assert_eq!(skipper.offer.get(), Some(SkipOffer::Back(start())), "A single list may be wrong");
    // It lands a little before the end, which isn't a reason to offer the rest.
    skipper.moved(146.0, true);
    assert_eq!(skipper.offer.get(), Some(SkipOffer::Back(start())));
    assert_eq!(skipper.take(), Some(70.0));
    skipper.moved(70.0, true);
    assert_eq!(skipper.take(), Some(150.0));
    skipper.moved(157.0, true);
    assert!(skipper.offer.get().is_none());
}

#[test]
fn what_two_lists_say_needs_no_way_back() {
    let agreed = SkipPart { is_agreed: true, ..start() };
    let skipper = skipper(SkipChoice::Button, vec![agreed.clone()]);
    skipper.moved(70.0, true);
    assert!(skipper.take() == Some(150.0) && skipper.offer.get().is_none());
    skipper.moved(146.0, true);
    assert!(skipper.offer.get().is_none());
    skipper.moved(70.0, true);
    assert_eq!(skipper.offer.get(), Some(SkipOffer::Skip(agreed)));
}

#[test]
fn the_short_button_goes_by_itself() {
    let skipper = skipper(SkipChoice::Brief, vec![start()]);
    skipper.moved(61.0, true);
    assert!(skipper.stands_alone.get());
    skipper.moved(65.0, true);
    assert!(!skipper.stands_alone.get());
    // With the controls it is still there.
    assert_eq!(skipper.offer.get(), Some(SkipOffer::Skip(start())));
}

#[test]
fn skips_at_once_but_only_once() {
    let skipper = skipper(SkipChoice::AtOnce, vec![start()]);
    // Paused, or a finger on the timeline.
    assert_eq!(skipper.moved(60.0, false), None);
    assert_eq!(skipper.moved(60.5, true), Some(150.0));
    assert_eq!(skipper.offer.get(), Some(SkipOffer::Back(start())));
    assert!(skipper.moved(151.0, true).is_none() && skipper.offer.get() == Some(SkipOffer::Back(start())));
    assert_eq!(skipper.take(), Some(60.0));
    assert_eq!(skipper.moved(60.0, true), None);
    assert_eq!(skipper.offer.get(), Some(SkipOffer::Skip(start())));
}

#[test]
fn the_way_back_goes_after_a_moment() {
    let skipper = skipper(SkipChoice::AtOnce, vec![start()]);
    skipper.moved(60.0, true);
    skipper.moved(157.0, true);
    assert!(skipper.offer.get().is_none());
}

#[test]
fn an_opening_right_after_a_recap_goes_too() {
    let recap = sure(SkipKind::Recap, 0.0, 60.0);
    let at_once = skipper(SkipChoice::AtOnce, vec![recap.clone(), start()]);
    assert_eq!(at_once.moved(1.0, true), Some(150.0));
    assert!(at_once.offer.get() == Some(SkipOffer::Back(recap.clone())) && at_once.take() == Some(0.0));
    // One button for both, too.
    let by_hand = skipper(SkipChoice::Button, vec![recap, start()]);
    by_hand.moved(1.0, true);
    assert!(by_hand.takes_opening.get() && by_hand.take() == Some(150.0));
    // With a scene between them there are two steps.
    let apart = skipper(SkipChoice::AtOnce, vec![sure(SkipKind::Recap, 0.0, 40.0), start()]);
    assert_eq!(apart.moved(1.0, true), Some(40.0));
    assert_eq!(apart.moved(60.2, true), Some(150.0));
}

#[test]
fn leaves_alone_what_it_is_told_to() {
    let skipper = skipper(SkipChoice::Never, vec![start()]);
    assert!(skipper.moved(70.0, true).is_none() && skipper.offer.get().is_none());
}

#[test]
fn only_asks_when_it_is_not_sure() {
    assert_eq!(skipper(SkipChoice::AtOnce, vec![SkipPart { is_sure: false, ..start() }]).moved(70.0, true), None);
    assert_eq!(skipper_of(SkipChoice::AtOnce, vec![start()], false).moved(70.0, true), None);
    // An opening can't be that late.
    assert_eq!(skipper(SkipChoice::AtOnce, vec![sure(SkipKind::Opening, 1000.0, 1090.0)]).moved(1010.0, true), None);
}

#[test]
fn credits_at_the_end_lead_nowhere() {
    let last = skipper(SkipChoice::Button, vec![sure(SkipKind::Credits, 1400.0, 1500.0)]);
    assert!(last.moved(1420.0, true).is_none() && last.offer.get().is_none());
    assert_eq!(skipper(SkipChoice::AtOnce, vec![sure(SkipKind::Credits, 1380.0, 1450.0)]).moved(1385.0, true), Some(1450.0));
}

#[test]
fn resumes_a_little_earlier() {
    assert_eq!([Resume::earlier(300.0, 5), Resume::earlier(3.0, 5), Resume::earlier(300.0, 0)], [295.0, 0.0, 300.0]);
}

#[test]
fn parts_have_names() {
    AppLanguage::set("en-GB");
    assert_eq!(SkipKind::Opening.skip(), "Skip intro");
}
