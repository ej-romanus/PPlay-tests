use super::server::{Server, send};
use crate::core::tests::world::Folder;
use crate::core::{Episode, Url};
use crate::downloads::*;
use crate::shell::{FilmAbout, TitleRef};
use crate::title::{Season, SeasonOffer};
use crate::torrents::Magnet;
use pplay_base::exec::{millis, run_until};
use pplay_base::seal::Seal;
use pplay_base::{AppLanguage, Date, Settings};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

const FILM: [u8; 300_000] = [7; 300_000];

/// Answers every address by its last part. The first part of those of add-ons is the add-on's name.
static SERVER: LazyLock<Server> = LazyLock::new(|| Server::new(|asked, to| {
    let base = format!("http://{}", asked.header("host").unwrap_or_default());
    let (path, _) = asked.path.split_once('?').unwrap_or((&asked.path, ""));
    let stream = |link: &str, name: &str, file: &str| json!({"url": format!("{base}/{link}"), "name": name, "title": "1080p WEB",
        "behaviorHints": {"filename": file, "videoSize": 300_000, "proxyHeaders": {"request": {"Referer": "here"}}}});
    let mut say = |streams: Value| send(to, "200 OK", "application/json", "", json!({"streams": streams}).to_string().as_bytes());
    match path.rsplit('/').next().unwrap_or_default() {
        "film.mp4" => send(to, if asked.header("referer") == Some("here") { "200 OK" } else { "403 Forbidden" }, "video/mp4", "", &FILM),
        // An add-on whose first link ran out.
        "tt9.json" => {
            let (name, file) = if path.starts_with("/same/") { ("A", "Film.1080p.mkv") } else { ("B", "Other.1080p.mp4") };
            say(json!([
                {"url": format!("{base}/gone.mkv"), "name": "A", "title": "1080p", "behaviorHints": {"filename": "Film.1080p.mkv", "videoSize": 300_000}},
                {"url": format!("{base}/list.m3u8"), "name": "C", "title": "720p"}, stream("film.mp4?new", name, file)]));
        }
        // It has the second episode, and says that it has no third.
        "tt9:1:2.json" => say(json!([stream("film.mp4?second", "A", "Series.S01E02.1080p.mp4")])),
        "tt9:1:3.json" => say(json!([])),
        // A service that hasn't fetched the film yet.
        "clip.mp4" => send(to, "200 OK", "video/mp4", "", &[1; 300_000]),
        "busy.mkv" => send(to, "503 Service Unavailable", "text/plain", "", b""),
        "page" => send(to, "200 OK", "text/html", "", b"<html>"),
        "never.mkv" => std::thread::sleep(Duration::from_secs(60)),
        _ => send(to, "404 Not Found", "text/plain", "", b""),
    }
}));

fn link(file: &str) -> Url { Url::parse(&format!("{}/{file}", SERVER.base())).unwrap() }

fn item(file: &str) -> Download {
    let origin = DownloadOrigin { source: "1".into(), url: Some(link(file)), headers: [("Referer".to_owned(), "here".to_owned())].into(), ..DownloadOrigin::default() };
    Download::new(TitleRef::new("movie", file, file), FilmAbout { title: file.into(), ..FilmAbout::default() }, origin)
}

fn in_state(file: &str, state: DownloadState) -> Download { Download { state, ..item(file) } }
fn failed() -> DownloadState { DownloadState::Failed(String::new()) }

fn torrent(name: &str, magnet: &str) -> Download {
    let mut one = item(name);
    (one.origin.url, one.origin.magnet) = (None, Some(Magnet::read(magnet).unwrap()));
    one
}

fn with_room(folder: &Path, room: impl Fn() -> i64 + Send + Sync + 'static) -> &'static Downloads {
    let downloads = Downloads::with(DownloadsWith { room: Arc::new(move |_| room()), seal: Box::new(|| Ok(Seal::new(None))), ..DownloadsWith::new(folder.to_owned()) });
    downloads.asks_the_system.set(false);
    downloads
}

fn begin() -> Folder {
    AppLanguage::set("en");
    Settings::alone();
    Settings::set("DownloadsOnlyWiFi", false);
    let folder = Folder::new();
    std::fs::create_dir_all(&folder.0).unwrap();
    folder
}

fn write(folder: &Folder, items: &[Download]) { std::fs::write(folder.0.join("List.json"), serde_json::to_vec(items).unwrap()).unwrap() }
fn again(folder: &Folder) -> &'static Downloads { with_room(&folder.0, || 100_000_000_000) }
/// Starts with these on the list, as after a restart.
fn downloads(folder: &Folder, items: &[Download]) -> &'static Downloads { write(folder, items); again(folder) }

async fn until(is_true: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !is_true() {
        assert!(Instant::now() < end, "it never came");
        millis(10).await;
    }
}

fn states(downloads: &Downloads) -> Vec<DownloadState> { downloads.items().iter().map(|one| one.state.clone()).collect() }
fn at(downloads: &Downloads, place: usize) -> Download { downloads.items()[place].clone() }
fn refused(status: u16) -> DownloadState { DownloadState::Failed(DownloadProblem::Refused(status).to_string()) }

#[test]
fn a_link_comes_in_with_its_headers_and_is_there_after_a_restart() {
    let folder = begin();
    let store = downloads(&folder, &[item("film.mp4")]);
    let told = Rc::new(RefCell::new(vec![]));
    let heard = told.clone();
    store.set_on_done(move |download| { heard.borrow_mut().push(download.id); Box::pin(async {}) });
    run_until(async move {
        store.wake();
        until(|| states(store) == [DownloadState::Done] && !told.borrow().is_empty()).await;
        let done = at(store, 0);
        assert_eq!((done.bytes, done.share()), (300_000, Some(1.0)));
        let film = store.item(&done).unwrap().url.to_file_path().unwrap();
        assert!(film.extension().unwrap() == "mp4" && std::fs::read(&film).unwrap() == FILM);
        store.flush();

        let later = again(&folder);
        assert_eq!((*later.items()).as_slice(), std::slice::from_ref(&done));
        assert_eq!(later.used(), 300_000);
        later.remove(done.id);
        assert!(later.items().is_empty());
        until(|| !film.exists()).await;
    })
}

#[test]
fn a_page_and_a_dead_link_say_so() {
    let folder = begin();
    let store = downloads(&folder, &[item("page"), item("gone.mkv")]);
    run_until(async move {
        let _folder = folder;
        store.wake();
        until(|| store.items().iter().all(|one| !one.is_moving())).await;
        assert_eq!(states(store), [DownloadState::Failed(DownloadProblem::NotAFile.to_string()), refused(404)]);
        assert!(store.item(&at(store, 0)).is_none());
    })
}

#[test]
fn only_two_run_and_pausing_makes_room() {
    let folder = begin();
    let store = downloads(&folder, &[item("film.mp4"), item("never.mkv"), item("never.mkv")]);
    run_until(async move {
        let _folder = folder;
        store.wake();
        until(|| states(store)[1..] == [DownloadState::Running, DownloadState::Running]).await;
        assert_eq!(states(store)[0], DownloadState::Waiting);
        store.pause(at(store, 2).id);
        assert_eq!(states(store)[2], DownloadState::Paused);
        until(|| states(store)[0] == DownloadState::Done).await;
        store.resume(at(store, 2).id);
        until(|| states(store)[2] == DownloadState::Running).await;
        store.remove_all();
        assert!(store.items().is_empty());
    })
}

#[test]
fn a_season_is_offered_in_parts() {
    AppLanguage::set("en");
    let episode = |number: i64| Episode { id: number.to_string(), season: Some(2), episode: Some(number), ..Episode::default() };
    let watched = |number| Episode { watched: true, ..episode(number) };
    let offers = |episodes: &[Episode], next: &str, here: &[&str]| -> FxHashMap<String, String> {
        SeasonOffer::all(&Season { number: Some(2), episodes: episodes.to_vec() }, Some(next), |one| here.contains(&one.id.as_str())).into_iter()
            .map(|offer| (offer.name, offer.episodes.into_iter().map(|one| one.id).collect::<Vec<_>>().join(" "))).collect()
    };
    let found = |all: &[(&str, &str)]| -> FxHashMap<String, String> { all.iter().map(|(name, ids)| ((*name).to_owned(), (*ids).to_owned())).collect() };
    let mut all = vec![watched(1), watched(2)];
    all.extend((3..=8).map(episode));
    all.push(Episode { upcoming: true, ..episode(9) });
    assert_eq!(offers(&all, "4", &[]), found(&[("The next 3", "4 5 6"), ("The 6 you haven’t watched", "3 4 5 6 7 8"), ("8 episodes", "1 2 3 4 5 6 7 8")]));
    assert!(!offers(&all, "4", &["5", "6"]).contains_key("The next 3"), "only three are left");
    assert_eq!(offers(&all, "in another season", &["3"])["The next 3"], "4 5 6");
    assert_eq!(offers(&[episode(1), episode(2)], "1", &[]), found(&[("All 2 episodes", "1 2")]));
    assert!(offers(&[episode(1), episode(2)], "1", &["1", "2"]).is_empty());
    assert_eq!(offers(&[watched(1), episode(2)], "2", &[]), found(&[("The one you haven’t watched", "2"), ("All 2 episodes", "1 2")]));
    assert!(GetterProblem::missed(&["S1 E2".into(), "S1 E5".into()], "Kestrel Station").text.ends_with("for S1 E2 and S1 E5 of Kestrel Station."));
}

#[test]
fn a_torrent_nobody_has_says_so() {
    let folder = begin();
    let store = downloads(&folder, &[torrent("t", "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c")]);
    run_until(async move {
        let _folder = folder;
        store.wake();
        until(|| !at(store, 0).is_moving()).await;
        assert!(matches!(at(store, 0).state, DownloadState::Failed(why) if why.starts_with("Nobody who shares this")));
    })
}

#[test]
fn endings_and_subtitles_are_chosen() {
    assert_eq!(Download::ending(&[None, Some("Film.2020.MKV")], Some("video/mp4")), "mkv");
    assert_eq!(Download::ending(&[Some("Unknown"), Some("watch")], Some("video/mp4")), "mp4");
    assert_eq!(Download::ending(&[], None), "mkv");
    let offer = |(number, language): (i32, &str)| OfferedSubtitles { url: link(&number.to_string()), title: String::new(), language: language.into() };
    let more = [(1, "eng"), (2, "eng"), (3, "eng"), (4, "eng"), (5, "fre"), (6, "nl"), (9, "ger")].map(offer).to_vec();
    let wanted = Download::wanted_in(&["nl-NL"], &[offer((9, "ger"))], more);
    assert_eq!(wanted.iter().map(|one| one.url.path()).collect::<Vec<_>>(), ["/9", "/1", "/2", "/3", "/6"]);
}

/// As the core tells it about a source of an add-on with this name.
fn saved(addon: &str) -> String {
    json!({"stream": {"url": link("gone.mkv"), "name": "A", "description": "1080p", "behaviorHints": {"filename": "Film.1080p.mkv", "videoSize": 300_000}},
           "streamRequest": {"base": link(&format!("{addon}/key=a%2Fb/manifest.json")), "path": {"resource": "stream", "type": "movie", "id": "tt9", "extra": []}},
           "metaRequest": null, "subtitlesPath": null}).to_string()
}

fn asks(saved: &str) -> Option<String> { FreshSource::new(saved).map(|source| source.address.as_str().replace(&SERVER.base(), "")) }

#[test]
fn an_addon_is_asked_where_it_was() {
    assert_eq!(asks(&saved("addon")).unwrap(), "/addon/key=a%2Fb/stream/movie/tt9.json");
    assert_eq!(asks(&saved("addon").replace("tt9", "kitsu:1:2/3")).unwrap(), "/addon/key=a%2Fb/stream/movie/kitsu:1:2%2F3.json");
    assert!(asks("").is_none() && asks("{}").is_none());
}

#[test]
fn a_link_that_ran_out_is_replaced() {
    let folder = begin();
    let mut old = item("gone.mkv");
    old.origin.saved = saved("same");
    let store = downloads(&folder, std::slice::from_ref(&old));
    run_until(async move {
        let _folder = folder;
        store.wake();
        until(|| at(store, 0).state == DownloadState::Done).await;
        let now = at(store, 0);
        assert_eq!((now.origin.url.unwrap().query(), now.origin.saved, now.is_renewing), (Some("new"), old.origin.saved, None));
    })
}

#[test]
fn another_source_is_only_taken_where_nobody_picked_one() {
    let folder = begin();
    let (mut mine, mut found) = (item("gone.mkv"), item("gone.mkv"));
    (mine.origin.saved, mine.origin.is_picked) = (saved("other"), Some(true));
    (found.origin.saved, found.origin.is_picked, found.origin.addon) = (saved("other"), Some(false), Some("Cloud".into()));
    let store = downloads(&folder, &[mine, found]);
    run_until(async move {
        let _folder = folder;
        store.wake();
        until(|| store.items().iter().all(|one| !one.is_moving())).await;
        assert_eq!(states(store), [refused(404), DownloadState::Done]);
        assert!(at(store, 0).again.is_none(), "time doesn't help a dead link");
        let now = at(store, 1);
        assert!(now.about.source.unwrap().ends_with("from Cloud"));
        let saved: Value = serde_json::from_str(&now.origin.saved).unwrap();
        assert!(saved["stream"]["name"] == "B" && saved["streamRequest"].is_object(), "the core plays what was fetched");
    })
}

fn first_episode() -> Download {
    let mut first = item("film.mp4");
    first.title = TitleRef { video: Some("tt9:1:1".into()), ..TitleRef::new("series", "tt9", "Kestrel Station") };
    first.about = FilmAbout { title: "Kestrel Station".into(), detail: Some("S1 E1, Arrival".into()), ..FilmAbout::default() };
    first.origin.saved = saved("addon").replace(r#""id":"tt9""#, r#""id":"tt9:1:1""#).replace(r#""type":"movie""#, r#""type":"series""#);
    first.origin.addon = Some("Cloud".into());
    first.origin.subtitles_from = Some(vec![link("key/subtitles/series/tt9%3A1%3A1.json")]);
    first
}

fn episode(number: i64, title: &str) -> Episode {
    Episode { id: format!("tt9:1:{number}"), title: title.into(), season: Some(1), episode: Some(number), ..Episode::default() }
}

#[test]
fn the_next_episode_is_asked_of_the_same_addon() {
    AppLanguage::set("en");
    let second = episode(2, "Airlock");
    let next = first_episode().next(&second).unwrap();
    assert_eq!((next.title.video.as_deref(), next.about.detail.as_deref(), &next.state), (Some("tt9:1:2"), Some("S1 E2, Airlock"), &DownloadState::Waiting));
    assert_eq!(asks(&next.origin.saved).unwrap(), "/addon/key=a%2Fb/stream/series/tt9:1:2.json");
    assert_eq!(next.origin.asks_subtitles, [link("key/subtitles/series/tt9%3A1%3A2.json")]);
    assert!(next.origin.url.is_none() && next.origin.is_picked == Some(false) && next.origin.addon.as_deref() == Some("Cloud"));
    let mut shared = first_episode();
    shared.origin.magnet = Some(Magnet::read("dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c").unwrap());
    assert!(shared.next(&second).is_none() && item("film.mp4").next(&second).is_none());
}

#[test]
fn the_next_episodes_come_and_the_watched_ones_go() {
    let folder = begin();
    let store = downloads(&folder, &[first_episode()]);
    run_until(async move {
        let _folder = folder;
        let episodes = [episode(2, ""), episode(3, "")];
        store.wake();
        until(|| states(store) == [DownloadState::Done] && store.free.peek() > 0).await;
        let first = at(store, 0).id;
        store.learn(&["Japan".into()], &["Animation".into()], &first_episode().title);
        // Only for who wants it.
        store.watches(first, &episodes);
        store.watched(first);
        assert_eq!(store.items().len(), 1);

        store.set_keeps_ahead(true);
        store.watches(first, &episodes);
        assert_eq!(store.items().len(), 3);
        let is_japanese = |one: &Download| one.countries == Some(vec!["Japan".into()]) && one.genres == Some(vec!["Animation".into()]);
        assert!(store.items().iter().all(is_japanese), "they start in the original, too");
        store.watches(first, &episodes);
        assert_eq!(store.items().len(), 3, "they are on their way already");
        // The add-on has no third one, which nobody has to hear.
        until(|| states(store) == [DownloadState::Done, DownloadState::Done]).await;
        let second = at(store, 0);
        assert_eq!((second.title.video.as_deref(), second.bytes, second.origin.url.unwrap().query()), (Some("tt9:1:2"), 300_000, Some("second")));
        store.watched(first);
        assert_eq!(store.items().iter().map(|one| one.title.video.clone()).collect::<Vec<_>>(), [Some("tt9:1:2".to_owned())]);
    })
}

#[test]
fn what_was_watched_can_go_in_one_go() {
    let folder = begin();
    let here = |file: &str| Download { file: Some(file.into()), ..in_state(file, DownloadState::Done) };
    let (kept, episode) = (["seen.mkv", "account.mkv", "new.mkv"].map(here), Download { state: DownloadState::Done, file: Some("episode.mkv".into()), ..first_episode() });
    let [seen, account, new] = kept;
    let store = downloads(&folder, &[seen.clone(), account.clone(), new, episode.clone(), in_state("account2.mkv", DownloadState::Paused)]);
    store.watched(seen.id);
    // A series counts as watched for the account long before each of its episodes is.
    let films: FxHashSet<String> = ["account.mkv", "account2.mkv", &episode.title.id].map(str::to_owned).into_iter().collect();
    let watched = || store.items().watched(&films).iter().map(|one| one.id).collect::<Vec<_>>();
    assert_eq!(watched(), [seen.id, account.id]);
    store.watched(episode.id);
    assert_eq!(watched(), [seen.id, account.id, episode.id]);
}

#[test]
fn what_passes_is_tried_again() {
    let folder = begin();
    let store = downloads(&folder, &[item("busy.mkv")]);
    run_until(async move {
        store.wake();
        until(|| !at(store, 0).is_moving()).await;
        assert_eq!(at(store, 0).state, refused(503));
        assert!(at(store, 0).again.unwrap() - Date::now() > 30.0);
        store.flush();

        // Opened again after that time.
        let later = Download { again: Some(Date::now() + -5.0), ..in_state("film.mp4", at(store, 0).state) };
        let opened = downloads(&folder, &[later]);
        opened.wake();
        until(|| at(opened, 0).state == DownloadState::Done).await;
        assert!(at(opened, 0).again.is_none());
    })
}

#[test]
fn a_clip_that_says_not_yet_is_no_film() {
    let folder = begin();
    let (mut clip, mut film) = (item("clip.mp4"), item("film.mp4"));
    (clip.origin.promised, clip.size, film.origin.promised) = (Some(4 << 30), Some(4 << 30), Some(300_000));
    let name = clip.id.to_string();
    let store = downloads(&folder, &[clip, film]);
    run_until(async move {
        store.wake();
        until(|| store.items().iter().all(|one| !one.is_moving())).await;
        assert_eq!(states(store), [DownloadState::Failed(DownloadProblem::NotReady.to_string()), DownloadState::Done], "a short film that was promised as one");
        let clip = at(store, 0);
        assert!(clip.again.is_some(), "the service will have it later");
        assert_eq!((clip.bytes, clip.size), (0, Some(4 << 30)), "the clip's size isn't shown");
        let is_here = || std::fs::read_dir(&folder.0).unwrap().flatten().any(|file| file.file_name().to_string_lossy().starts_with(&name));
        until(|| !is_here()).await;
    })
}

#[test]
fn those_stopped_for_room_go_on_once_there_is_some() {
    let folder = begin();
    write(&folder, &[Download { size: Some(9 << 30), ..item("film.mp4") }, Download { size: Some(2 << 30), ..item("film.mp4") }]);
    let room = Arc::new(AtomicI64::new(4 << 30));
    let has = room.clone();
    let store = with_room(&folder.0, move || has.load(Ordering::Relaxed));
    run_until(async move {
        let _folder = folder;
        store.measure_and_go_on().await;
        store.wake();
        until(|| store.items().iter().all(|one| one.lacks_room == Some(true))).await;
        assert!(store.items().iter().all(|one| one.state.is_failed() && one.again.is_none()));
        // Enough for one, with the 5 GB that stay free and a little more.
        room.store(9 << 30, Ordering::Relaxed);
        store.measure_and_go_on().await;
        until(|| at(store, 1).state == DownloadState::Done).await;
        assert!(at(store, 0).lacks_room == Some(true) && at(store, 1).lacks_room.is_none());
        room.store(40 << 30, Ordering::Relaxed);
        store.measure_and_go_on().await;
        until(|| at(store, 0).state == DownloadState::Done).await;
    })
}

#[test]
fn what_holds_them_up_is_said() {
    let folder = begin();
    let store = downloads(&folder, &[item("never.mkv")]);
    run_until(async move {
        let _folder = folder;
        store.set_only_wifi(true);
        store.wake();
        until(|| at(store, 0).state == DownloadState::Running).await;
        assert_eq!(store.hold.peek(), None, "nobody knows yet");
        store.connect(true, true);
        assert_eq!(store.hold.peek(), Some(Hold::Wifi));
        store.use_mobile_once();
        assert!(store.hold.peek().is_none() && store.only_wifi(), "the setting stays");
        store.connect(false, false);
        assert_eq!(store.hold.peek(), Some(Hold::Connection));
        store.connect(true, true);
        store.remove_all();
        assert!(!store.uses_mobile_once.peek(), "only for what was on its way");
    })
}

#[test]
fn they_stand_in_the_order_in_which_they_start() {
    let folder = begin();
    let waiting: Vec<Download> = (1..=4).map(|number| item(&format!("w{number}"))).collect();
    let running = ["r2", "r1"].map(|name| in_state(name, DownloadState::Running));
    // The newest is the first in the list, and the last to start.
    let mut all = vec![in_state("paused", DownloadState::Paused)];
    all.extend(waiting.iter().rev().cloned());
    all.push(in_state("failed", failed()));
    all.extend(running);
    all.push(in_state("done", DownloadState::Done));
    let names = |items: &[Download]| items.on_their_way().iter().map(|one| one.title.id.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(names(&all), "r1 r2 failed w1 w2 w3 w4 paused");

    let store = downloads(&folder, &waiting.iter().rev().cloned().collect::<Vec<_>>());
    assert!(store.waits_behind(waiting[2].id) && !store.waits_behind(waiting[0].id));
    store.put_first(waiting[2].id);
    assert_eq!(names(&store.items()), "w3 w1 w2 w4");
}

#[test]
fn all_that_failed_are_tried_again() {
    let folder = begin();
    let store = downloads(&folder, &[in_state("a", failed()), in_state("b", DownloadState::Paused), in_state("c", failed())]);
    store.retry_all();
    assert!(store.items().iter().all(|one| !one.state.is_failed()) && at(store, 1).state == DownloadState::Paused);
}

#[test]
fn the_mark_outside_changes_rarely() {
    let (mut one, mut signs) = (Download { size: Some(300), ..in_state("a", DownloadState::Running) }, vec![]);
    for bytes in 0..=300 {
        one.bytes = bytes;
        let sign = DownloadSign::new(std::slice::from_ref(&one), &[]);
        if signs.last() != Some(&sign) { signs.push(sign) }
    }
    assert_eq!(signs.len(), 11);
    let mut lost = in_state("b", failed());
    let both = [one, lost.clone()];
    assert_eq!(DownloadSign::new(&both, &[]), DownloadSign::Failed(1));
    assert_eq!(DownloadSign::new(&both, &[lost.id.to_string()]), DownloadSign::Moving { count: 1, tenths: 10 });
    lost.again = Some(Date::now());
    assert_eq!(DownloadSign::new(&[lost], &[]), DownloadSign::None, "PPlay tries that again itself");
}

/// Bursts of several seconds, 12 MB a second on average.
#[test]
fn the_time_left_stays_calm() {
    AppLanguage::set("en");
    let (mut pace, mut download, mut bytes, mut now) = (DownloadPace::default(), in_state("a", DownloadState::Running), 0, Instant::now());
    let mut said: Vec<String> = vec![];
    download.size = Some(12_000_000 * 3600);
    for second in 0..600 {
        bytes += if second % 6 < 2 { 30_000_000 } else { 3_000_000 };
        now += Duration::from_secs(1);
        download.bytes = bytes;
        download.speed = pace.speed(bytes, now);
        download.minutes_left = pace.minutes(download.missing());
        let all = DownloadWords::state(&download, None, false);
        let words = all.split_once(", ").map_or("", |(_, words)| words);
        if second < 7 { assert!(words.is_empty()) }
        if second > 30 && said.last().map(String::as_str) != Some(words) { said.push(words.into()) }
    }
    // From an hour to 50 minutes, in steps of five.
    assert!(said.len() <= 4, "{said:?}");
    for _ in 0..20 { now += Duration::from_secs(1); download.speed = pace.speed(bytes, now) }
    assert!(download.speed.is_none(), "nothing comes any more");
}

/// Writes the list as another version of PPlay would have, and starts with it.
fn changed(folder: &Folder, items: &[Download], change: impl FnOnce(&mut Vec<Value>)) -> &'static Downloads {
    let mut stored: Vec<Value> = items.iter().map(|one| serde_json::to_value(one).unwrap()).collect();
    change(&mut stored);
    std::fs::write(folder.0.join("List.json"), serde_json::to_vec(&stored).unwrap()).unwrap();
    again(folder)
}

#[test]
fn the_list_survives_an_update_that_adds_to_it() {
    let folder = begin();
    let mut kept = in_state("a.mkv", DownloadState::Done);
    kept.file = Some("a.mkv".into());
    kept.subtitles = vec![KeptSubtitles { file: "a.srt".into(), title: "English".into(), language: "en".into() }];
    let store = changed(&folder, &[kept.clone(), in_state("b.mkv", DownloadState::Paused)], |stored| for one in stored {
        one.as_object_mut().unwrap().remove("place");
        one["origin"].as_object_mut().unwrap().remove("asksSubtitles");
    });
    assert!(store.items().len() == 2 && at(store, 0) == kept);
}

#[test]
fn a_damaged_one_costs_only_itself() {
    let folder = begin();
    let kept = [in_state("a.mkv", DownloadState::Done), in_state("b.mkv", DownloadState::Paused), in_state("c.mkv", DownloadState::Done)];
    let store = changed(&folder, &kept, |stored| (stored[0]["state"], stored[1]["id"]) = (json!({"onTheMoon": {}}), "nonsense".into()));
    assert_eq!(store.items().iter().map(|one| one.id).collect::<Vec<_>>(), [kept[0].id, kept[2].id]);
    assert_eq!(states(store)[1], DownloadState::Done);
    // What couldn't be read isn't written over.
    store.keep(5.0, kept[2].id);
    store.flush();
    assert!(folder.0.join("List-unread.json").exists());
}

#[test]
fn a_list_that_is_no_list_is_kept_aside() {
    let folder = begin();
    std::fs::write(folder.0.join("List.json"), r#"[{"id""#).unwrap();
    assert!(again(&folder).items().is_empty());
    assert_eq!(std::fs::read(folder.0.join("List-unread.json")).unwrap(), br#"[{"id""#);
}

/// What the list says in the open is enough to play what is complete, and has no links in it.
#[test]
fn links_are_sealed() {
    let folder = begin();
    let done = Download { file: Some("a.mkv".into()), ..in_state("MYSECRETKEY/a.mkv", DownloadState::Done) };
    write(&folder, &[done.clone()]);
    let sealed = |key: &'static [u8]| Downloads::with(DownloadsWith { seal: Box::new(move || Ok(Seal::new(Some(key)))), ..DownloadsWith::new(folder.0.clone()) });
    let store = sealed(b"one key");
    store.keep(5.0, done.id);
    store.flush();
    let text = String::from_utf8(std::fs::read(folder.0.join("List.json")).unwrap()).unwrap();
    assert!(!text.contains("http://") && text.contains("sealed"), "{text}");
    assert_eq!(at(sealed(b"one key"), 0).origin.url, done.origin.url);
    let lost = at(sealed(b"another key"), 0);
    assert!(lost.is_playable() && lost.file == done.file && lost.origin.url.is_none());
}

// After PPlay was left

const SOME: &str = "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[test]
fn the_system_hears_how_far_torrents_are() {
    AppLanguage::set("en");
    let mut one = Download { state: DownloadState::Running, bytes: 1 << 30, size: Some(4 << 30), speed: Some(5_000_000.0), ..torrent("one", SOME) };
    let mut two = Download { size: Some(2 << 30), ..torrent("two", SOME) };
    let old = Download { state: DownloadState::Done, bytes: 9 << 30, size: Some(9 << 30), ..torrent("old", SOME) };
    let batch: FxHashSet<DownloadId> = [one.id, two.id].into_iter().collect();
    let progress = AwayProgress::new(&[one.clone(), two.clone(), old.clone()], &batch).unwrap();
    assert_eq!((progress.title.as_str(), progress.bytes, progress.size), ("2 downloads", 1 << 30, Some(6 << 30)));
    assert!(progress.detail.ends_with("/s"));
    // One that is complete still counts, or the bar would jump back.
    (one.state, one.bytes, one.speed) = (DownloadState::Done, 4 << 30, None);
    let later = AwayProgress::new(&[one.clone(), two.clone(), old], &batch).unwrap();
    assert_eq!((later.title.as_str(), later.bytes, later.size), ("two", 4 << 30, Some(6 << 30)));
    two.size = None;
    assert_eq!(AwayProgress::new(&[one.clone(), two.clone()], &batch).unwrap().size, None);
    two.state = DownloadState::Paused;
    assert!(AwayProgress::new(&[one, two], &batch).is_none());
}

#[test]
fn torrents_wait_when_their_time_is_over() {
    let folder = begin();
    let store = downloads(&folder, &[torrent("one", SOME), item("never.mkv")]);
    run_until(async move {
        let _folder = folder;
        store.leave_torrents(false);
        assert_eq!(states(store), [DownloadState::Waiting, DownloadState::Waiting]);
        store.leave_torrents(true);
        assert_eq!(states(store), [DownloadState::Paused, DownloadState::Waiting]);
        store.settled().await;
    })
}
