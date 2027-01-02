//! An account with a library and one add-on, all made up. The rest of what the core does is tested in Libraries/Core.

use crate::core::{AccountState, Core, CoreAnswer, CoreCommand, CoreNetwork, CoreRequest, Phase, Source, Watching};
use pplay_base::exec::{millis, run_until};
use pplay_base::{Date, Settings, AppLanguage, places};
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Default)]
pub struct FakeWorld(Mutex<Known>);

#[derive(Default)]
struct Known { kept: Vec<Value>, asked: Vec<CoreRequest>, forgot: u32, has_trakt: bool }

const MANIFEST: &str = r#"
    {"id": "example.films", "version": "1.2.3", "name": "Films", "types": ["movie", "series"], "resources": ["catalog", "meta", "stream"],
    "addonCatalogs": [{"type": "all", "id": "community"}], "catalogs": [{"type": "movie", "id": "top", "name": "Popular",
    "extra": [{"name": "search"}, {"name": "genre", "options": ["Drama"]}, {"name": "skip"}]},
    {"type": "movie", "id": "soon", "extra": [{"name": "calendarVideosIds", "isRequired": true}]}]}"#;

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

fn manifest() -> Value { serde_json::from_str(MANIFEST).unwrap() }

fn user(has_trakt: bool) -> Value {
    let mut user = json!({"_id": "user", "email": "viewer@example.com", "lastModified": "2025-01-01T00:00:00Z", "dateRegistered": "2025-01-01T00:00:00Z",
                          "premium_expire": null, "gdpr_consent": {"tos": true, "privacy": true, "marketing": false, "from": null}});
    if has_trakt { user["trakt"] = json!({"created_at": Date::now().since_1970() as i64, "expires_in": 7_776_000, "access_token": "key"}) }
    user
}

fn torrent(file: i64) -> Value { json!({"streams": [{"name": "Torrent", "infoHash": HASH, "fileIdx": file}]}) }

impl FakeWorld {
    fn known(&self) -> MutexGuard<'_, Known> { self.0.lock().unwrap_or_else(|held| held.into_inner()) }

    pub fn network(self: &Arc<Self>) -> CoreNetwork {
        let (asked, forgot) = (self.clone(), self.clone());
        CoreNetwork::new(move |request, answer| {
            let found = asked.known().reply(request);
            std::thread::spawn(move || answer(found));
        }, move || forgot.known().forgot += 1)
    }

    pub fn set_trakt(&self, has: bool) { self.known().has_trakt = has }
    pub fn requests(&self) -> Vec<CoreRequest> { self.known().asked.clone() }
    /// How often the kept answers were dropped.
    pub fn times_forgotten(&self) -> u32 { self.known().forgot }

    /// Where the account says that the viewer is, in milliseconds.
    pub fn place(&self, id: &str) -> Option<i64> { self.known().kept.iter().rev().find(|one| one["_id"] == id)?["state"]["timeOffset"].as_i64() }
}

impl Known {
    fn reply(&mut self, request: CoreRequest) -> CoreAnswer {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
        let address = request.url.to_string();
        self.asked.push(request);
        let found = match address.as_str() {
            "https://api.strem.io/api/login" if body["password"] == "right" => json!({"result": {"authKey": "key", "user": user(false)}}),
            "https://api.strem.io/api/login" => json!({"error": {"message": "Wrong password", "code": 3}}),
            "https://api.strem.io/api/register" => json!({"result": {"authKey": "key", "user": user(false)}}),
            // By now the viewer has connected Trakt.
            "https://api.strem.io/api/getUser" => json!({"result": user(self.has_trakt)}),
            "https://api.strem.io/api/saveUser" | "https://api.strem.io/api/logout" => json!({"result": {"success": true}}),
            "https://api.strem.io/api/addonCollectionGet" => json!({"result": {"lastModified": "2025-01-01T00:00:00Z", "addons": [
                {"transportUrl": "https://films.example/manifest.json", "flags": {"official": false, "protected": false}, "manifest": manifest()}]}}),
            "https://api.strem.io/api/datastoreMeta" => json!({"result": [["f2", 1_748_736_000_000_i64]]}),
            "https://api.strem.io/api/datastoreGet" => {
                json!({"result": [{"_id": "f2", "name": "Film f2", "type": "movie", "poster": "not an address at all", "posterShape": "poster",
                "removed": false, "temp": false, "_ctime": "2025-01-01T00:00:00Z", "_mtime": "2025-06-01T00:00:00Z",
                "state": {"lastWatched": "2025-06-01T00:00:00Z", "timeWatched": 60000, "timeOffset": 60000, "overallTimeWatched": 60000,
                "timesWatched": 0, "flaggedWatched": 0, "duration": 120_000, "video_id": "f2", "watched": null, "noNotif": false}}]})
            }
            "https://api.strem.io/api/datastorePut" => {
                self.kept.extend(body["changes"].as_array().cloned().unwrap_or_default());
                json!({"result": {"success": true}})
            }
            "https://link.stremio.com/api/v2/create?type=Create" => {
                json!({"result": {"code": "ABCD", "link": "https://link.example/?code=ABCD", "qrcode": ""}})
            }
            "https://films.example/manifest.json" => manifest(),
            "https://films.example/addon_catalog/all/community.json" => {
                let another: Value = serde_json::from_str(&MANIFEST.replace("Films", "Others")).unwrap();
                json!({"addons": [{"transportUrl": "https://films.example/manifest.json", "manifest": manifest()},
                    {"transportUrl": "https://others.example/manifest.json", "manifest": another}]})
            }
            "https://films.example/catalog/movie/soon/calendarVideosIds=f2.json" => json!({"metasDetailed": [{"id": "f2", "type": "movie", "name": "Film f2",
                "videos": [{"id": "f2:1:1", "title": "Pilot", "season": 1, "episode": 1, "released": "2020-01-01T00:00:00Z"}]}]}),
            "https://films.example/catalog/movie/top.json"
            | "https://films.example/catalog/movie/top/search=film.json"
            | "https://films.example/catalog/movie/top/genre=Drama.json" => {
                json!({"metas": [{"id": "f1", "type": "movie", "name": "Film f1", "poster": "https://films.example/f1.jpg", "genres": ["Drama"]}]})
            }
            "https://films.example/meta/movie/f1.json" => {
                json!({"meta": {"id": "f1", "type": "movie", "name": "Film f1", "imdbRating": "8.1", "runtime": "90 min",
                "background": "https://films.example/f1-wide.jpg", "trailers": [{"source": "trailer1", "type": "Trailer"}]}})
            }
            "https://films.example/meta/movie/f3.json" => {
                json!({"meta": {"id": "f3", "type": "movie", "name": "Film f3", "background": "https://films.example/f3-wide.jpg"}})
            }
            "https://films.example/stream/movie/f3.json" => torrent(3),
            // Nobody has this one yet.
            "https://films.example/stream/movie/f4.json" => json!({"streams": []}),
            "https://films.example/meta/series/s1.json" => {
                json!({"meta": {"id": "s1", "type": "series", "name": "Series s1", "videos": [{"id": "s1:1:1", "title": "Pilot",
                "season": 1, "episode": 1, "released": "2020-01-01T00:00:00Z", "thumbnail": "https://films.example/s1-1.jpg"}]}})
            }
            "https://films.example/meta/series/s2.json" => json!({"meta": {"id": "s2", "type": "series", "name": "Series s2", "videos": [
                {"id": "s2:1:1", "title": "Pilot", "season": 1, "episode": 1, "released": "2020-01-01T00:00:00Z"},
                {"id": "s2:1:2", "title": "Night Shift", "season": 1, "episode": 2, "released": "2020-01-08T00:00:00Z"}]}}),
            "https://films.example/stream/series/s2:1:1.json" | "https://films.example/stream/series/s2%3A1%3A1.json" => torrent(1),
            "https://films.example/stream/series/s2:1:2.json" | "https://films.example/stream/series/s2%3A1%3A2.json" => torrent(2),
            "https://films.example/stream/movie/f1.json" => json!({"streams": [
                {"name": "Link", "url": "https://cdn.example/f1.mkv", "behaviorHints": {"filename": "f1.mkv", "videoSize": 5_000_000_000_i64,
                 "proxyHeaders": {"request": {"Referer": "https://films.example"}}},
                 "subtitles": [{"id": "1", "url": "https://cdn.example/f1.srt", "lang": "eng"}]},
                {"name": "Torrent", "infoHash": HASH, "fileIdx": 2, "sources": ["tracker:udp://tracker.example:80"]},
                {"name": "Site", "externalUrl": "https://site.example/watch"}]}),
            _ => return Ok((404, Vec::new())),
        };
        Ok((200, found.to_string().into_bytes()))
    }
}

/// A folder of its own, gone with it.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Folder {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        Folder(std::env::temp_dir().join(format!("pplay-core-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed))))
    }
}

impl Drop for Folder { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

/// There is one core in a process, so these take turns. Nothing of the viewer's own is read or changed.
pub fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(|held| held.into_inner());
    places::use_root(&std::env::temp_dir().join(format!("pplay-core-root-{}", std::process::id())));
    Settings::alone();
    AppLanguage::set("en");
    turn
}

pub fn with_key(folder: &Folder, world: &Arc<FakeWorld>, key: impl Fn() -> Result<Option<Vec<u8>>, String> + Send + Sync + 'static) -> &'static Core {
    Box::leak(Box::new(Core::with(folder.0.clone(), world.network(), key)))
}

pub async fn start(core: &'static Core) {
    core.start();
    while core.phase.peek() == Phase::Starting { millis(5).await }
}

pub fn with_core(test: impl AsyncFnOnce(&'static Core, Arc<FakeWorld>) + 'static) {
    let (_turn, folder, world) = (turn(), Folder::new(), Arc::new(FakeWorld::default()));
    let core = with_key(&folder, &world, || Ok(None));
    let result = catch_unwind(AssertUnwindSafe(|| run_until(async move {
        start(core).await;
        assert_eq!(core.phase.peek(), Phase::Ready);
        core.settle().await;
        test(core, world).await;
    })));
    // The next one can't start while this one runs.
    run_until(core.stop());
    if let Err(fault) = result { resume_unwind(fault) }
}

pub async fn sign_in(core: &'static Core) {
    core.send(CoreCommand::SignIn { email: "viewer@example.com".into(), password: "right".into() });
    core.settle().await;
    assert_eq!(core.account.peek().state, AccountState::SignedIn);
}

pub async fn open(core: &'static Core, r#type: &str, id: &str) {
    core.send(CoreCommand::OpenTitle { r#type: r#type.into(), id: id.into(), video: None });
    core.settle().await;
}

pub fn source(name: &str, core: &Core) -> Source {
    core.sources.peek().unwrap().groups.iter().flat_map(|group| &group.items).find(|source| source.name.as_deref() == Some(name)).unwrap().clone()
}

/// Opens the film and starts one of its sources. The core asks for the film's details once more then, and has nothing to
/// keep a place in until they are here. An add-on answers sooner than a player starts, but not always sooner than a test.
pub async fn watch(name: &str, core: &'static Core) -> Rc<Watching> {
    sign_in(core).await;
    open(core, "movie", "f1").await;
    let watching = Watching::start(&source(name, core), None, core).await.unwrap().unwrap();
    core.settle().await;
    watching
}
