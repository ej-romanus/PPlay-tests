use crate::core::KeptTitle;
use crate::downloads::*;
use crate::home::HomeKind;
use crate::shell::{FilmAbout, TitleRef};
use pplay_base::AppLanguage;
use rustc_hash::FxHashSet;

const GIGABYTE: f64 = (1_i64 << 30) as f64;

fn episode(detail: &str) -> Option<EpisodeName> { EpisodeName::of(Some(detail)) }

fn named(detail: &str, id: &str, video: Option<&str>) -> Download {
    AppLanguage::set("en");
    let title = TitleRef { video: video.map(str::to_owned), ..TitleRef::new(if episode(detail).is_some() { "series" } else { "movie" }, id, "Kestrel Station") };
    let about = FilmAbout { title: title.name.clone(), detail: Some(detail.into()), ..FilmAbout::default() };
    Download { state: DownloadState::Done, ..Download::new(title, about, DownloadOrigin::default()) }
}

fn download(detail: &str) -> Download { named(detail, "kestrel", None) }
fn with_video(detail: &str, video: &str) -> Download { named(detail, "kestrel", Some(video)) }
fn in_state(detail: &str, state: DownloadState, bytes: i64, size: Option<i64>) -> Download { Download { state, bytes, size, ..download(detail) } }
fn films(ids: &[&str]) -> FxHashSet<String> { ids.iter().map(|id| (*id).to_owned()).collect() }

fn going(id: &str, video: &str, progress: f64) -> KeptTitle {
    KeptTitle { id: id.into(), r#type: "movie".into(), video: Some(video.into()), progress, left: Some(1260.0), ..KeptTitle::default() }
}

#[test]
fn an_episode_is_read_from_its_detail() {
    AppLanguage::set("en");
    assert_eq!(episode("S1 E4, Line of Sight").unwrap().line(), "4. Line of Sight");
    assert_eq!(episode("S2 E10").unwrap().line(), "Episode 10");
    assert_eq!(episode("S1 E1, One, Two").unwrap().name, Some("One, Two".into()));
    let anime = episode("S2 E1 (25), Hidden Stock").unwrap();
    assert_eq!((anime.episode, anime.overall, anime.name.as_deref()), (1, Some(25), Some("Hidden Stock")));
    assert_eq!(episode("S2 E1 (25)").unwrap().line(), "Episode 1");
    for other in [None, Some("2026"), Some(""), Some("S1"), Some("S99999999999999999999 E1")] { assert_eq!(EpisodeName::of(other), None) }
}

#[test]
fn episodes_of_one_series_stand_together_in_their_order() {
    let all = [download("S1 E3"), named("2026", "floors", None), download("S1 E2"), named("S2 E1", "moth", None), download("S1 E10")];
    let groups = DownloadGroup::all(&all);
    assert_eq!(groups.iter().map(|group| group.items.len()).collect::<Vec<_>>(), [3, 1, 1]);
    assert_eq!(groups[0].items.iter().map(|one| one.episode().unwrap().episode).collect::<Vec<_>>(), [2, 3, 10]);
    assert_eq!(groups.iter().map(|group| &group.id).collect::<FxHashSet<_>>().len(), 3);
}

#[test]
fn a_series_goes_on_where_the_viewer_was() {
    let group = DownloadGroup { id: "a".into(), items: vec![with_video("S1 E2", "2"), with_video("S1 E3", "3")] };
    for (last, next) in [(Some("3"), "3"), (Some("9"), "2"), (None, "2")] { assert_eq!(group.next(last).unwrap().title.video.as_deref(), Some(next)) }
}

#[test]
fn which_episodes_there_are() {
    AppLanguage::set("en");
    for (details, words) in [
        (&[Some("S1 E2")][..], "Episode 2"), (&[Some("S1 E2"), Some("S1 E3")], "Episodes 2 and 3"), (&[Some("S1 E1"), Some("S1 E3"), Some("S1 E4")], "Episodes 1, 3 and 4"),
        (&[Some("S2 E1"), Some("S2 E2"), Some("S2 E3")], "Season 2, episodes 1 to 3"), (&[Some("S1 E1"), Some("S2 E2")], "2 episodes"), (&[Some("S1 E1"), None], "2 episodes"),
        (&[Some("S1 E1"), Some("S1 E3"), Some("S1 E5"), Some("S1 E7"), Some("S1 E9")], "5 episodes"),
    ] {
        assert_eq!(DownloadWords::episodes(&details.iter().map(|detail| EpisodeName::of(*detail)).collect::<Vec<_>>()), words);
    }
}

#[test]
fn sizes() {
    AppLanguage::set("en");
    for (bytes, words) in [((11.5 * GIGABYTE) as i64, "11.5 GB"), (84 << 30, "84 GB"), (640 << 20, "640 MB"), (1, "1 MB"), (0, "0 MB")] { assert_eq!(DownloadWords::size(bytes), words) }
    let film = Download { bytes: (3.1 * GIGABYTE) as i64, ..download("2026") };
    assert_eq!(DownloadGroup { id: "a".into(), items: vec![film] }.note(), "2026, 3.1 GB");
}

#[test]
fn how_far_a_download_is() {
    let size = (2.3 * GIGABYTE) as i64;
    let bytes = (size as f64 * 0.625) as i64;
    let words = |state, size, speed| DownloadWords::state(&Download { speed, ..in_state("S1 E4", state, bytes, size) }, None, false);
    assert_eq!(words(DownloadState::Running, Some(size), None), "62% of 2.3 GB");
    assert_eq!(words(DownloadState::Running, Some(size), Some((size - bytes) as f64 / 230.0)), "62% of 2.3 GB, 4 min left");
    assert_eq!(words(DownloadState::Running, Some(size), Some(1.0)), "62% of 2.3 GB");
    assert_eq!(words(DownloadState::Running, None, None), "1.4 GB so far");
    assert_eq!(words(DownloadState::Paused, Some(size), None), "Paused at 62% of 2.3 GB");
    assert_eq!(words(DownloadState::Failed("The link is gone.".into()), Some(size), None), "The link is gone.");
}

#[test]
fn what_holds_a_download_up() {
    let (begun, fresh) = (in_state("2026", DownloadState::Running, 34, Some(100)), in_state("2026", DownloadState::Waiting, 0, None));
    assert_eq!(DownloadWords::state(&begun, Some(Hold::Wifi), false), "Waiting for Wi-Fi, 34% of 1 MB");
    assert_eq!(DownloadWords::state(&fresh, Some(Hold::Connection), true), "Waiting for a connection");
    assert_eq!(DownloadWords::state(&fresh, None, true), "Next in line");
    assert_eq!(DownloadWords::state(&fresh, None, false), "Waiting");
    assert_eq!(DownloadWords::action(Some(&begun), false, Some(Hold::Wifi)), "Waiting for Wi-Fi");
    assert_eq!(DownloadWords::finding(1, false), "Finding a source for one episode");
    assert_eq!(DownloadWords::finding(3, true), "3 episodes are waiting for a connection");
    let full = Download { lacks_room: Some(true), ..in_state("2026", DownloadState::Failed("No room.".into()), 0, None) };
    assert!(DownloadWords::state(&full, None, false).ends_with("it goes on by itself."));
}

#[test]
fn how_much_of_it_was_seen() {
    let (film, episode) = (named("2026", "floors", Some("floors")), with_video("S1 E2", "2"));
    assert_eq!(film.seen(&films(&[]), &[]), DownloadSeen::Fresh);
    assert_eq!(film.seen(&films(&["floors"]), &[]), DownloadSeen::Watched);
    let begun = film.seen(&films(&[]), &[going("floors", "floors", 0.42)]);
    assert_eq!((begun.words().as_deref(), begun.left().as_deref()), (Some("42% watched"), Some("21 min left")));
    assert_eq!(episode.seen(&films(&[]), &[going("kestrel", "3", 0.4)]), DownloadSeen::Fresh, "that is another episode");
    assert_eq!(episode.seen(&films(&["kestrel"]), &[]), DownloadSeen::Fresh, "a series counts as watched before each episode is");
}

#[test]
fn what_the_button_says() {
    let running = |bytes, size| in_state("2026", DownloadState::Running, bytes, size);
    assert_eq!(DownloadWords::action(None, false, None), "Download");
    assert_eq!(DownloadWords::action(None, true, None), "Finding a source");
    assert_eq!(DownloadWords::action(Some(&running(62, Some(100))), false, None), "Downloading 62%");
    assert_eq!(DownloadWords::action(Some(&running(100, Some(100))), false, None), "Downloading 99%");
    assert_eq!(DownloadWords::action(Some(&running(62, None)), false, None), "Downloading");
    assert_eq!(DownloadWords::action(Some(&download("2026")), true, None), "Downloaded");
}

#[test]
fn play_finds_what_is_here() {
    let (film, episode) = (named("2026", "floors", Some("floors")), with_video("S1 E2", "2"));
    let items = [Download { state: DownloadState::Running, ..with_video("S1 E3", "3") }, episode.clone(), film.clone()];
    let title = |r#type, id, video: Option<&str>| TitleRef { video: video.map(str::to_owned), ..TitleRef::new(r#type, id, "") };
    assert_eq!(items.finished(&title("movie", "floors", None)).map(|one| one.id), Some(film.id));
    assert_eq!(items.finished(&title("series", "kestrel", Some("2"))).map(|one| one.id), Some(episode.id));
    assert!(items.finished(&title("series", "kestrel", Some("3"))).is_none() && items.finished(&title("series", "kestrel", None)).is_none());
    let among = [title("series", "kestrel", Some("2")), title("series", "kestrel", Some("3")), title("movie", "floors", None)];
    assert_eq!(items.finished_among(&among), films(&["kestrel", "floors"]));
    assert!(items.finished_among(&among[1..2]).is_empty());
}

#[test]
fn the_bar_never_goes_over_its_end() {
    assert!((DownloadRoom::new(10, 40, Some(100)).others - 0.5).abs() < 0.001);
    // The system can offer more than is free, by clearing what it doesn't need.
    assert!(DownloadRoom::new(50, 80, Some(100)).others < 0.001);
    assert_eq!(DownloadRoom::new(0, 0, None).own, 0.0);
}

// The page

#[test]
fn a_series_on_the_page_says_where_the_viewer_is() {
    let items: Vec<Download> = [("S1 E1", "1"), ("S1 E2, Airlock", "2")].map(|(detail, video)| Download { bytes: 1 << 30, ..with_video(detail, video) }).into();
    let (group, nobody) = (DownloadGroup { id: "a".into(), items }, films(&[]));
    let words = |going: &[KeptTitle]| GroupWords { group: &group, films: &nobody, going }.notes();
    assert_eq!(words(&[]), ["Episodes 1 and 2, 2 GB"]);
    assert_eq!(words(&[going("kestrel", "2", 0.4)]), ["Episodes 1 and 2, 2 GB", "Next: 2. Airlock, 21 min left"]);
    let group_words = GroupWords { group: &group, films: &nobody, going: &[] };
    assert_eq!(group_words.episode_note(&group.items[1]), "1 GB");
    assert_eq!(group_words.remove_all().0, "Remove 2 episodes of Kestrel Station?");
    let two = DownloadGroup { id: "b".into(), items: vec![download("S1 E1"), download("S2 E1 (13)")] };
    assert_eq!(GroupWords { group: &two, films: &nobody, going: &[] }.episode_note(&two.items[1]), "Season 2, 13 overall, 0 MB");
}

#[test]
fn what_was_watched_is_named_before_it_goes() {
    let all: Vec<Download> = (1..=5).map(|number| named("2026", &number.to_string(), None)).collect();
    let asks = |count: usize| {
        let ids: Vec<String> = (1..=count).map(|number| number.to_string()).collect();
        RemoveWatched::of(&all, &ids.into_iter().collect()).map(|one| (one.question(), one.message()))
    };
    assert_eq!(asks(0), None);
    assert_eq!(asks(1).unwrap(), ("Remove Kestrel Station?".into(), "What you watched stays in your account.".into()));
    assert_eq!(asks(4).unwrap().1.matches("Kestrel Station").count(), 4);
    let (question, message) = asks(5).unwrap();
    assert!(question == "Remove 5 downloads?" && message.contains("\nand 2 more\n\n") && message.matches("Kestrel Station").count() == 3, "{message}");
}

#[test]
fn what_can_be_done_with_all_of_them() {
    let of = |states: &[DownloadState], hold| {
        let items: Vec<Download> = states.iter().map(|state| in_state("2026", state.clone(), 0, None)).collect();
        WayButton::all(&items.iter().collect::<Vec<_>>(), hold)
    };
    let (running, paused, failed) = (DownloadState::Running, DownloadState::Paused, DownloadState::Failed(String::new()));
    assert_eq!(of(std::slice::from_ref(&running), None), []);
    assert_eq!(of(&[running.clone(), paused.clone()], Some(Hold::Wifi)), [WayButton::UseMobile, WayButton::PauseAll]);
    assert_eq!(of(&[paused.clone(), failed.clone()], None), [WayButton::ResumeAll]);
    assert_eq!(of(&[failed.clone(), failed], None), [WayButton::RetryAll]);
    assert_eq!(HowWords::spares(7 << 30), [5 << 30, 7 << 30, 10 << 30, 20 << 30]);
    let all = [download("S1 E1"), named("2026", "floors", None)];
    assert!(ReadyRow::groups(&all, None).len() == 2 && ReadyRow::groups(&all, Some(HomeKind::Films))[0].items[0].title.id == "floors");
}
