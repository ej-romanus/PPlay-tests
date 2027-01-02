//! Downloads from the add-on's page to the film in the player, with a real server, PPlay's own core and network, and nothing made up in between.

use super::server::{Server, drip, send, send_part};
use crate::core::tests::world::{Folder, turn};
use crate::core::{Core, CoreCommand, CoreNetwork, LoadState, Phase};
use crate::downloads::*;
use crate::shell::{FilmAbout, TitleRef};
use pplay_base::Settings;
use pplay_base::exec::{millis, run_until};
use pplay_base::seal::Seal;
use serde_json::json;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

static FILM: LazyLock<Vec<u8>> = LazyLock::new(|| (0..3_000_000_u32).map(|place| place.wrapping_mul(31).wrapping_add(place >> 8) as u8).collect());
const WORDS: &str = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";

#[derive(Default)]
struct State {
    /// Links with an earlier number don't work any more.
    number: usize,
    /// So many more requests for the film break off in the middle.
    breaks: usize,
    /// The link runs out when that happens.
    runs_out: bool,
    /// Bytes a second, or 0 for as fast as it goes.
    speed: usize,
    asked: Vec<String>,
    /// Where in the film each request began.
    starts: Vec<usize>,
}

type Shared = Arc<Mutex<State>>;

/// An add-on that the viewer set up with a key of theirs, and the service that it gives links to. Its links run out, its connections break, and it lets a film
/// go on from any place, as such services do.
fn service(state: Shared) -> Server {
    Server::new(move |asked, to| {
        let base = format!("http://{}", asked.header("host").unwrap_or_default());
        let number = { let mut state = state.lock().unwrap(); state.asked.push(asked.path.clone()); state.number };
        let path = asked.path.as_str();
        let found = match path {
            "/debrid=MYSECRETKEY/manifest.json" => Some(json!({"id": "example.cloud", "version": "1.0.0", "name": "Home Cloud", "types": ["movie"], "catalogs": [],
                                                               "resources": ["meta", "stream", "subtitles"]})),
            "/debrid=MYSECRETKEY/meta/movie/tt1.json" => Some(json!({"meta": {"id": "tt1", "type": "movie", "name": "Kestrel Station"}})),
            "/debrid=MYSECRETKEY/stream/movie/tt1.json" => Some(json!({"streams": [{
                "name": "Home Cloud 1080p", "description": "Kestrel.Station.2020.1080p.WEB-DL.H264", "url": format!("{base}/MYSECRETKEY/{number}/film.mkv"),
                "behaviorHints": {"filename": "Kestrel.Station.2020.1080p.WEB-DL.H264.mkv", "videoSize": FILM.len()}}]})),
            _ if path.starts_with("/debrid=MYSECRETKEY/subtitles/movie/tt1") =>
                Some(json!({"subtitles": [{"id": "1", "url": format!("{base}/MYSECRETKEY/words.srt"), "lang": "eng"}]})),
            _ => None,
        };
        if let Some(found) = found { return send(to, "200 OK", "application/json", "", found.to_string().as_bytes()) }
        if path == "/MYSECRETKEY/words.srt" { return send(to, "200 OK", "text/plain", "", WORDS.as_bytes()) }
        if path != format!("/MYSECRETKEY/{number}/film.mkv") {
            let status = if path.ends_with("/film.mkv") { "403 Forbidden" } else { "404 Not Found" };
            return send(to, status, "text/plain", "", b"");
        }
        let from = asked.from();
        let (breaks, speed) = {
            let mut state = state.lock().unwrap();
            state.starts.push(from);
            let breaks = state.breaks > 0;
            if breaks { state.breaks -= 1; if state.runs_out { state.number += 1 } }
            (breaks, state.speed)
        };
        let rest = &FILM[from..];
        let mut more = "Accept-Ranges: bytes\r\nETag: \"film\"\r\nLast-Modified: Wed, 01 Jan 2020 00:00:00 GMT\r\n".to_owned();
        if from > 0 { more += &format!("Content-Range: bytes {from}-{}/{}\r\n", FILM.len() - 1, FILM.len()) }
        let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
        if speed > 0 && !breaks {
            send_part(to, status, "video/x-matroska", &more, b"", rest.len());
            return drip(to, rest, speed);
        }
        send_part(to, status, "video/x-matroska", &more, if breaks { &rest[..rest.len() / 2] } else { rest }, rest.len());
        // What was sent has to be there before the connection breaks.
        if breaks { std::thread::sleep(Duration::from_millis(500)) }
    })
}

struct Place { folder: Folder, state: Shared, service: Server, core: &'static Core }

impl Place {
    fn downloads(&self) -> &'static Downloads {
        Settings::set("DownloadsOnlyWiFi", false);
        let unkept = std::rc::Rc::new(|url: pplay_base::net::Url| Box::pin(async move { if url.host_str() == Some("127.0.0.1") { words_at(url).await } else { None } }) as _);
        let with = DownloadsWith { unkept, room: Arc::new(|_| 100_000_000_000), seal: Box::new(|| Ok(Seal::new(Some(b"a key")))), ..DownloadsWith::new(self.folder.0.join("Downloads")) };
        let downloads = Downloads::with(with);
        downloads.asks_the_system.set(false);
        downloads
    }

    async fn until(&self, seconds: u64, is_true: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(seconds);
        while !is_true() {
            assert!(Instant::now() < end, "asked {:?}", self.state.lock().unwrap().asked);
            millis(20).await;
        }
    }

    async fn is_done(&self, store: &Downloads) { self.until(40, || store.items()[0].state == DownloadState::Done).await }

    /// As the button on a title's page does.
    async fn get(&self, store: &'static Downloads) {
        let getter: &'static DownloadGetter = Box::leak(Box::new(DownloadGetter::with(store, None)));
        let title = TitleRef { video: Some("tt1".into()), ..TitleRef::new("movie", "tt1", "Kestrel Station") };
        getter.get(title, FilmAbout { title: "Kestrel Station".into(), ..FilmAbout::default() }, None, self.core);
        self.until(30, || !getter.is_busy()).await;
        assert_eq!(getter.problem.peek(), None);
        assert_eq!(store.items().len(), 1);
    }

    fn expect_the_film(&self, store: &Downloads) {
        let done = store.items()[0].clone();
        let film = store.item(&done).unwrap().url.to_file_path().unwrap();
        assert!(done.bytes == FILM.len() as i64 && film.extension().unwrap() == "mkv" && std::fs::read(film).unwrap() == *FILM);
    }
}

fn with_service(test: impl AsyncFnOnce(Place) + 'static) {
    let _turn = turn();
    let (folder, state) = (Folder::new(), Shared::new(Mutex::new(State { number: 1, ..State::default() })));
    let (service, live) = (service(state.clone()), CoreNetwork::live());
    // Nothing in these tests asks anyone outside of this device.
    let network = CoreNetwork::new(move |request, answer| {
        let is_here = request.url.host_str() == Some("127.0.0.1") && request.url.port() != Some(11470);
        if is_here { live.send(request, answer) } else { answer(Ok((404, Vec::new()))) }
    }, || {});
    let core: &'static Core = Box::leak(Box::new(Core::with(folder.0.join("Core"), network, || Ok(None))));
    let result = catch_unwind(AssertUnwindSafe(|| run_until(async move {
        core.start();
        while core.phase.peek() == Phase::Starting { millis(5).await }
        core.settle().await;
        let place = Place { folder, state, service, core };
        let url = format!("{}/debrid=MYSECRETKEY/manifest.json", place.service.base()).parse().unwrap();
        core.send(CoreCommand::FindAddon { url });
        place.until(10, || core.addon_found.with(|found| found.as_ref().is_some_and(|found| found.state == LoadState::Ready))).await;
        core.send(CoreCommand::InstallAddon {});
        place.until(10, || core.addons.with(|addons| addons.iter().any(|addon| addon.name == "Home Cloud"))).await;
        test(place).await;
    })));
    run_until(core.stop());
    if let Err(fault) = result { resume_unwind(fault) }
}

#[test]
fn a_film_comes_in_from_the_addon_to_the_player() {
    with_service(async |place| {
        let store = place.downloads();
        place.get(store).await;
        assert!(store.items()[0].about.source.as_ref().unwrap().ends_with("from Home Cloud"));
        place.is_done(store).await;
        place.until(20, || store.items()[0].subtitles.len() == 1).await;
        place.expect_the_film(store);
        store.flush();

        // After a restart, and without a connection.
        place.service.stop();
        let again = place.downloads();
        place.expect_the_film(again);
        let film = again.item(&again.items()[0]).unwrap();
        assert_eq!(std::fs::read_to_string(film.subtitles[0].url.to_file_path().unwrap()).unwrap(), WORDS);
        // Nothing that the downloads keep has the viewer's key in it.
        for file in std::fs::read_dir(place.folder.0.join("Downloads")).unwrap().flatten() {
            let data = std::fs::read(file.path()).unwrap();
            assert!(!data.windows(11).any(|part| part == b"MYSECRETKEY"), "{:?}", file.file_name());
        }
    })
}

#[test]
fn a_broken_connection_goes_on_where_it_stopped() {
    with_service(async |place| {
        place.state.lock().unwrap().breaks = 1;
        let store = place.downloads();
        place.get(store).await;
        place.is_done(store).await;
        place.expect_the_film(store);
        let starts = place.state.lock().unwrap().starts.clone();
        assert!(starts.len() == 2 && starts[0] == 0 && starts[1] > 0, "{starts:?}");
    })
}

#[test]
fn a_link_that_runs_out_halfway_is_asked_for_again() {
    with_service(async |place| {
        { let mut state = place.state.lock().unwrap(); (state.breaks, state.runs_out) = (1, true) }
        let store = place.downloads();
        place.get(store).await;
        place.is_done(store).await;
        place.expect_the_film(store);
        assert!(store.items()[0].origin.url.as_ref().unwrap().path().contains("/2/"));
    })
}

#[test]
fn a_paused_one_goes_on_after_a_restart() {
    with_service(async |place| {
        place.state.lock().unwrap().speed = 600_000;
        let store = place.downloads();
        place.get(store).await;
        let id = store.items()[0].id;
        place.until(20, || store.items()[0].bytes > 700_000).await;
        store.pause(id);
        store.settled().await;
        store.flush();
        assert_eq!(store.items()[0].state, DownloadState::Paused);
        let had = store.items()[0].bytes;
        assert!(had > 0 && had < FILM.len() as i64);

        place.state.lock().unwrap().speed = 0;
        let again = place.downloads();
        assert!(again.items()[0].state == DownloadState::Paused && again.items()[0].bytes == had);
        again.resume(id);
        place.is_done(again).await;
        place.expect_the_film(again);
        assert!(*place.state.lock().unwrap().starts.last().unwrap() > 0, "it didn’t begin again");
    })
}
