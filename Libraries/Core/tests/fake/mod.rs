//! A stand-in for the account service and two add-ons, all in memory, and an app that listens.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use pplay_core::{Answer, Command, Core, Listener, Notice, NoticeKind, Request, Response, View};
use serde_json::{json, Value};

pub const FILMS: &str = "https://films.example/manifest.json";
pub const MORE: &str = "https://more.example/key%3Dsecret/manifest.json";
/// The same add-on as `MORE` with another key.
pub const AGAIN: &str = "https://more.example/key%3Dother/manifest.json";
pub const GUIDE: &str = "https://guide.example/manifest.json";
pub const FINDER: &str = "https://finder.example/manifest.json";
pub const TRAKT: &str = "https://www.strem.io/trakt/addon/user/manifest.json";
pub const KEY: &str = "account-key";
pub const PASSWORD: &str = "right";

#[derive(Default)]
pub struct World {
    pub library: BTreeMap<String, Value>,
    pub addons: Vec<Value>,
    /// Endpoints that don't answer, such as "datastoreGet".
    pub broken: Vec<&'static str>,
    /// Endpoints that take their time, until `Test::release`.
    pub slow: Vec<&'static str>,
    /// The account service has ended the session.
    pub ended: bool,
    /// Counts up in the links to f1, whose old ones stop working.
    pub key: u32,
    /// The requests that no kept answer may stand in for.
    pub afresh: Vec<String>,
    /// Makes nonsense of parts of every answer.
    pub nonsense: Option<Nonsense>,
    late: Vec<(u64, Answer)>,
    pub code_approved: bool,
    /// The account is connected to Trakt.
    pub trakt: bool,
    /// How many seconds ago it was.
    pub trakt_age: i64,
    pub requests: Vec<(String, Value)>,
    pub notices: Vec<Notice>,
    pub changed: u32,
}

#[derive(Clone, Default)]
pub struct Fake(Arc<Mutex<World>>);

/// The core is one per process, so tests that use it take turns.
static TURN: Mutex<()> = Mutex::new(());

pub struct Test {
    pub fake: Fake,
    pub core: Arc<Core>,
    pub folder: tempfile::TempDir,
    pub _turn: MutexGuard<'static, ()>,
}

pub fn start(folder: &tempfile::TempDir, fake: &Fake) -> Result<Arc<Core>, String> {
    start_with(Some([1; 32]), folder, fake)
}

/// Without a key, what is kept can be looked at.
fn start_with(
    key: Option<[u8; 32]>,
    folder: &tempfile::TempDir,
    fake: &Fake,
) -> Result<Arc<Core>, String> {
    Core::start(folder.path(), key, Box::new(Phone(fake.clone())))
}

pub fn addon(url: &str, name: &str, resources: Value, catalogs: Value) -> Value {
    json!({
        "transportUrl": url,
        "flags": { "official": false, "protected": false },
        "manifest": {
            "id": format!("example.{name}"), "version": "1.2.3", "name": name,
            "description": "An add-on for tests", "types": ["movie", "series"],
            "resources": resources, "catalogs": catalogs,
        },
    })
}

pub fn films() -> Value {
    let catalogs = json!([
        { "type": "movie", "id": "top", "name": "Popular" },
        { "type": "series", "id": "top", "name": "Popular" },
        { "type": "movie", "id": "broken", "name": "Broken" },
    ]);
    addon(FILMS, "Films", json!(["catalog", "meta", "stream"]), catalogs)
}

pub fn more() -> Value {
    addon(MORE, "More", json!(["stream", "subtitles"]), json!([]))
}

/// Knows more about titles. The catalogue in it only answers searches.
pub fn guide() -> Value {
    let search = json!([{ "name": "search", "isRequired": true }]);
    let catalogs = json!([{ "type": "movie", "id": "find", "name": "Find", "extra": search }]);
    let details = json!({ "name": "meta", "types": ["movie", "series"] });
    addon(GUIDE, "Guide", json!([details]), catalogs)
}

/// Has filters, pages, a search and a calendar.
pub fn finder() -> Value {
    let search = json!({ "name": "search" });
    let genre = json!({ "name": "genre", "options": ["Drama", "Comedy"] });
    let ids = json!({ "name": "calendarVideosIds", "isRequired": true });
    let catalogs = json!([
        { "type": "movie", "id": "all", "name": "Everything", "extra": [genre, search, { "name": "skip" }] },
        { "type": "series", "id": "all", "name": "Everything", "extra": [search] },
        { "type": "series", "id": "soon", "name": "Soon", "extra": [ids] },
    ]);
    addon(FINDER, "Finder", json!(["catalog"]), catalogs)
}

/// Tells which episodes of a series are new.
pub fn news() -> Value {
    let ids = json!([{ "name": "lastVideosIds", "isRequired": true }]);
    let catalogs = json!([{ "type": "series", "id": "last", "name": "Last", "extra": ids }]);
    addon("https://news.example/manifest.json", "News", json!(["catalog"]), catalogs)
}

/// Stremio's own, on a server that isn't there.
pub fn local() -> Value {
    let url = "http://127.0.0.1:11470/local-addon/manifest.json";
    addon(url, "Local Files", json!(["stream"]), json!([]))
}

pub fn kept(id: &str, kind: &str, name: &str, video: &str, at: u64, of: u64) -> Value {
    json!({
        "_id": id, "name": name, "type": kind, "poster": null, "posterShape": "poster",
        "removed": false, "temp": false, "_ctime": "2025-01-01T00:00:00Z",
        "_mtime": "2025-06-01T00:00:00Z",
        "state": {
            "lastWatched": "2025-06-01T00:00:00Z", "timeWatched": at, "timeOffset": at,
            "overallTimeWatched": at, "timesWatched": 0, "flaggedWatched": 0, "duration": of,
            "video_id": video, "watched": null, "noNotif": false,
        },
    })
}

impl Fake {
    pub fn world(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }

    /// The bodies of every request to one endpoint.
    pub fn sent(&self, endpoint: &str) -> Vec<Value> {
        let world = self.world();
        let requests = world.requests.iter().filter(|(url, _)| url.contains(endpoint));
        requests.map(|(_, body)| body.clone()).collect()
    }

    fn reply(&self, request: &Request) -> Answer {
        let url = request.url.clone();
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let mut world = self.world();
        world.requests.push((url.clone(), body.clone()));
        if request
            .headers
            .iter()
            .any(|(name, value)| name == "cache-control" && value == "no-cache")
        {
            world.afresh.push(url.clone());
        }
        if world.broken.iter().any(|broken| url.contains(broken)) {
            return Err("The connection was lost".to_owned());
        }
        let ok = |value: Value| Ok(Response { status: 200, body: value.to_string().into_bytes() });
        let key = world.key;
        let link = |name: &str| match key {
            0 => format!("https://cdn.example/{name}.mkv"),
            key => format!("https://cdn.example/{key}/{name}.mkv"),
        };
        let missing = || Ok(Response { status: 404, body: b"<html>".to_vec() });

        if let Some(endpoint) = url.strip_prefix("https://api.strem.io/api/") {
            let trakt = world.trakt.then(|| {
                let since = chrono::Utc::now().timestamp() - world.trakt_age;
                json!({ "created_at": since, "expires_in": 7_776_000,
                        "access_token": "trakt-key" })
            });
            let user = json!({
                "trakt": trakt,
                "_id": "user", "email": "viewer@example.com", "lastModified": "2025-01-01T00:00:00Z",
                "dateRegistered": "2025-01-01T00:00:00Z", "premium_expire": null,
                "gdpr_consent": { "tos": true, "privacy": true, "marketing": false, "from": null },
            });
            let signed_in = json!({ "result": { "authKey": KEY, "user": user } });
            if world.ended && !["login", "register", "loginWithToken"].contains(&endpoint) {
                return ok(json!({ "error": { "message": "Session does not exist", "code": 1 } }));
            }
            return match endpoint {
                "login" if body["password"] == PASSWORD => ok(signed_in),
                "login" => ok(json!({ "error": { "message": "Wrong password", "code": 3 } })),
                "register" if body["email"] == "taken@example.com" => {
                    ok(json!({ "error": { "message": "Email already registered", "code": 26 } }))
                }
                "register" => ok(signed_in),
                "loginWithToken" if body["token"] == "code-key" => ok(signed_in),
                "getUser" => ok(json!({ "result": user })),
                "addonCollectionGet" => ok(json!({
                    "result": { "addons": world.addons, "lastModified": "2025-01-01T00:00:00Z" },
                })),
                "addonCollectionSet" => {
                    world.addons = body["addons"].as_array().unwrap().clone();
                    ok(json!({ "result": { "success": true } }))
                }
                "datastoreMeta" => {
                    let items = world.library.iter().map(|(id, item)| {
                        let changed = item["_mtime"].as_str().unwrap();
                        let changed = chrono::DateTime::parse_from_rfc3339(changed).unwrap();
                        json!([id, changed.timestamp_millis()])
                    });
                    ok(json!({ "result": items.collect::<Vec<_>>() }))
                }
                "datastoreGet" => {
                    let ids = body["ids"].as_array().unwrap();
                    let wanted = |id: &str| body["all"] == true || ids.iter().any(|it| it == id);
                    let items = world.library.iter().filter(|(id, _)| wanted(id));
                    ok(json!({ "result": items.map(|(_, item)| item).collect::<Vec<_>>() }))
                }
                "datastorePut" => {
                    for item in body["changes"].as_array().unwrap() {
                        let id = item["_id"].as_str().unwrap().to_owned();
                        world.library.insert(id, item.clone());
                    }
                    ok(json!({ "result": { "success": true } }))
                }
                _ => ok(json!({ "result": { "success": true } })),
            };
        }

        if url.starts_with("https://link.stremio.com/api/v2/create") {
            return ok(json!({ "result": {
                "code": "ABCD", "link": "https://link.example/?code=ABCD", "qrcode": "",
            } }));
        }
        if url.starts_with("https://link.stremio.com/api/v2/read") {
            return match world.code_approved {
                true => ok(json!({ "result": { "authKey": "code-key" } })),
                false => ok(json!({ "error": { "message": "Not approved yet", "code": 101 } })),
            };
        }

        let film = |id: &str| {
            json!({
                "id": id, "type": "movie", "name": format!("Film {id}"), "genres": ["Drama", "Crime"],
            })
        };
        match url.as_str() {
            FILMS => ok(films()["manifest"].clone()),
            MORE | AGAIN => ok(more()["manifest"].clone()),
            TRAKT => ok(addon(TRAKT, "Trakt", json!(["catalog"]), json!([]))["manifest"].clone()),
            "https://films.example/catalog/movie/top.json" => {
                let films: Vec<_> = (0..100).map(|number| film(&format!("f{number}"))).collect();
                ok(json!({ "metas": films }))
            }
            "https://films.example/catalog/series/top.json" => ok(json!({ "metas": [] })),
            "https://films.example/meta/movie/f1.json" => ok(json!({ "meta": {
                "id": "f1", "type": "movie", "name": "Film f1", "releaseInfo": "1968",
                "description": "A film.", "imdbRating": "8.1", "genres": ["Drama"],
                "country": "South Korea, France",
                "cast": ["Someone"], "runtime": "90 min",
                "background": "https://films.example/f1-wide.jpg",
                "logo": "https://films.example/f1-logo.png",
                "trailers": [{ "source": "trailer1", "type": "Trailer" }],
            } })),
            "https://finder.example/catalog/movie/all.json"
            | "https://finder.example/catalog/movie/all/search=film%20one.json" => {
                ok(json!({ "metas": [film("a1"), film("a2")] }))
            }
            "https://finder.example/catalog/movie/all/skip=2.json" => {
                ok(json!({ "metas": [film("a2"), film("a3")] }))
            }
            "https://finder.example/catalog/movie/all/genre=Drama.json" => {
                ok(json!({ "metas": [film("a1")] }))
            }
            "https://finder.example/catalog/series/soon/calendarVideosIds=s1.json" => {
                let video = |id: &str, episode: u32, released: &str| {
                    json!({ "id": id, "title": format!("Episode {episode}"), "season": 1,
                            "episode": episode, "released": released })
                };
                ok(json!({ "metasDetailed": [{
                    "id": "s1", "type": "series", "name": "Series s1",
                    "videos": [
                        video("s1:1:4", 4, "2021-02-01T03:00:00Z"),
                        video("s1:1:3", 3, "2021-01-20T03:00:00Z"),
                        video("s1:1:2", 2, "2020-12-31T03:00:00Z"),
                        video("s1:1:1", 1, "2020-12-30T03:00:00Z"),
                    ],
                }] }))
            }
            "https://news.example/catalog/series/last/lastVideosIds=s1.json" => {
                ok(json!({ "metasDetailed": [{
                    "id": "s1", "type": "series", "name": "Series s1",
                    "videos": [
                        { "id": "s1:1:2", "title": "Episode 2", "season": 1, "episode": 2,
                          "released": "2025-07-01T00:00:00Z" },
                        { "id": "s1:1:1", "title": "Episode 1", "season": 1, "episode": 1,
                          "released": "2025-05-01T00:00:00Z" },
                    ],
                }] }))
            }
            "https://films.example/addon_catalog/all/community.json" => {
                let mut adult = guide();
                adult["transportUrl"] = json!("https://adult.example/manifest.json");
                adult["manifest"]["behaviorHints"] = json!({ "adult": true });
                ok(json!({ "addons": [more(), finder(), finder(), adult, local()] }))
            }
            "https://films.example/addon_catalog/movie/official.json" => {
                ok(json!({ "addons": [films()] }))
            }
            url if url.contains("/search=") => ok(json!({ "metas": [] })),
            // Known by another id than it is asked for with.
            "https://films.example/meta/movie/also-f3.json" => ok(json!({ "meta": film("f3") })),
            "https://films.example/meta/series/s2.json" => {
                let episode = |season: u32, number: u32| {
                    json!({
                        "id": format!("s2:{season}:{number}"), "title": format!("Part {number}"),
                        "season": season, "episode": number,
                        "thumbnail": format!("https://films.example/s2-{season}-{number}.jpg"),
                    })
                };
                ok(json!({ "meta": {
                    "id": "s2", "type": "series", "name": "Series s2",
                    "videos": [episode(0, 1), episode(1, 1), episode(1, 2), episode(2, 1)],
                } }))
            }
            "https://guide.example/meta/movie/f1.json" => {
                ok(json!({ "meta": { "id": "f1", "type": "movie", "name": "Guide to f1" } }))
            }
            "https://guide.example/meta/movie/f2.json" => {
                ok(json!({ "meta": { "id": "f2", "type": "movie", "name": "Guide to f2" } }))
            }
            "https://films.example/meta/series/s1.json" => {
                let episode = |number: u32, released: &str| {
                    json!({
                        "id": format!("s1:1:{number}"), "title": format!("Episode {number}"),
                        "season": 1, "episode": number, "released": released,
                    })
                };
                ok(json!({ "meta": {
                    "id": "s1", "type": "series", "name": "Series s1",
                    "behaviorHints": { "hasScheduledVideos": true },
                    "videos": [
                        episode(1, "2020-01-01T00:00:00Z"),
                        episode(2, "2020-01-08T00:00:00Z"),
                        episode(3, "2999-01-01T00:00:00Z"),
                    ],
                } }))
            }
            "https://films.example/stream/movie/f1.json" => ok(json!({ "streams": [
                { "name": "4K", "title": "A link", "url": link("f1"),
                  "behaviorHints": { "filename": "f1.mkv", "videoSize": 5_000_000_000_u64,
                    "proxyHeaders": { "request": { "User-Agent": "Films", "Referer": "https://films.example" } } },
                  "subtitles": [{ "id": "own", "url": "https://cdn.example/f1.srt", "lang": "eng" }] },
                { "name": "4K", "title": "A link", "url": link("f1") },
                { "name": "Torrent", "infoHash": "0123456789abcdef0123456789abcdef01234567",
                  "fileIdx": 2, "sources": ["tracker:udp://tracker.example:80", "dht:0123"] },
                { "name": "Video", "ytId": "abc123" },
                { "name": "Site", "externalUrl": "https://site.example/watch" },
                { "name": "Archive", "rarUrls": [["https://cdn.example/f1.rar"]] },
            ] })),
            "https://films.example/stream/series/s1%3A1%3A1.json"
            | "https://films.example/stream/series/s1%3A1%3A2.json" => ok(json!({ "streams": [
                { "name": "HD", "url": format!("https://cdn.example/key/89ABCDEF0123456789abcdef0123456789abcdef/{}.mkv", &url[41..50]),
                  "behaviorHints": { "bingeGroup": "hd|89abcdef0123456789abcdef0123456789abcdef" } },
            ] })),
            "https://more.example/key%3Dsecret/stream/movie/f1.json" => missing(),
            url if url.starts_with("https://more.example/key%3Dsecret/subtitles/movie/f1") => {
                ok(json!({ "subtitles": [
                    { "id": "1", "url": "https://subs.example/1.srt", "lang": "nld" },
                    { "id": "2", "url": "https://cdn.example/f1.srt", "lang": "eng" },
                ] }))
            }
            _ => missing(),
        }
    }
}

/// What servers could answer when something is wrong with them, always the same for the same number. The second one says how rarely:
/// where much is wrong, most of it is refused at once.
pub struct Nonsense(pub u64, pub u64);

impl Nonsense {
    pub fn below(&mut self, most: u64) -> u64 {
        // SplitMix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (mixed ^ (mixed >> 31)) % most
    }

    pub fn of(&mut self, answer: Answer) -> Answer {
        let Ok(mut answer) = answer else { return answer };
        if let Ok(mut value) = serde_json::from_slice::<Value>(&answer.body) {
            self.spoil(&mut value);
            answer.body = value.to_string().into_bytes();
        }
        if self.below(40) == 0 {
            let end = self.below(answer.body.len() as u64 + 1) as usize;
            answer.body.truncate(end);
        }
        Ok(answer)
    }

    pub fn spoil(&mut self, value: &mut Value) {
        if self.below(self.1) == 0 {
            *value = self.odd(value);
            return;
        }
        match value {
            Value::Array(items) => {
                items.iter_mut().for_each(|item| self.spoil(item));
                if !items.is_empty() && self.below(self.1) == 0 {
                    let copy = items[self.below(items.len() as u64) as usize].clone();
                    items.push(copy);
                }
            }
            Value::Object(fields) => {
                if !fields.is_empty() && self.below(self.1) == 0 {
                    let gone = self.below(fields.len() as u64) as usize;
                    let gone = fields.keys().nth(gone).cloned();
                    gone.map(|name| fields.remove(&name));
                }
                fields.values_mut().for_each(|field| self.spoil(field));
            }
            _ => {}
        }
    }

    /// Mostly of the same kind, because everything else is refused at once.
    fn odd(&mut self, value: &Value) -> Value {
        let texts = [
            "",
            " ",
            ":",
            "::",
            "s1:1:",
            "s1:99999999999:1",
            "\u{0}",
            "é",
            "\u{1F3AC}\u{FE0F}",
            "%",
            "%zz",
            "https://",
            "http://[::1",
            "magnet:?xt=",
            "https://films.example/é%/manifest.json",
            "stremio:///",
            "9999999-99-99T99:99:99Z",
            "0000-01-01T00:00:00Z",
            "-262143-01-01T00:00:00Z",
            "+262142-12-31T23:59:59Z",
            "1969-12-31T23:59:59.999999999Z",
            "2024-",
            "1994–2004",
            "999 h 999 min",
            "abc:0:eJwDAAAAAAE=",
            "tt1:1:1:4294967295:eJw=",
            "channel",
        ];
        let numbers = [
            json!(0),
            json!(-1),
            json!(u64::MAX),
            json!(i64::MIN),
            json!(i64::MAX),
            json!(u32::MAX),
            json!(1e300),
            json!(-0.5),
            json!(4_294_967_296_u64),
            json!(9_007_199_254_740_993_u64),
        ];
        let is_same = self.below(4) > 0;
        match value {
            Value::Number(_) if is_same => {
                numbers[self.below(numbers.len() as u64) as usize].clone()
            }
            Value::String(text) if is_same => match self.below(4) {
                0 => json!(text.repeat(self.below(200) as usize)),
                1 => json!(
                    text.chars()
                        .take(self.below(text.chars().count() as u64 + 1) as usize)
                        .collect::<String>()
                        + "é"
                ),
                _ => json!(texts[self.below(texts.len() as u64) as usize]),
            },
            Value::Array(_) if is_same => json!([]),
            Value::Bool(is) if is_same => json!(!is),
            _ => match self.below(6) {
                0 => Value::Null,
                1 => json!([]),
                2 => json!({}),
                3 => json!([[null]]),
                4 => json!(texts[self.below(texts.len() as u64) as usize]),
                _ => numbers[self.below(numbers.len() as u64) as usize].clone(),
            },
        }
    }
}

struct Phone(Fake);

impl Listener for Phone {
    fn changed(&self, views: u32) {
        self.0.world().changed |= views;
    }
    fn notice(&self, notice: &Notice) {
        self.0.world().notices.push(notice.clone());
    }
    fn fetch(&self, id: u64, request: &Request) {
        let answer = self.0.reply(request);
        let mut world = self.0.world();
        let answer = match &mut world.nonsense {
            Some(nonsense) => nonsense.of(answer),
            None => answer,
        };
        if world.slow.iter().any(|slow| request.url.contains(slow)) {
            world.late.push((id, answer));
            return;
        }
        drop(world);
        // On a thread of its own, as the app's network does it.
        std::thread::spawn(move || {
            if let Some(core) = Core::running() {
                core.answer(id, answer);
            }
        });
    }
}

impl Test {
    pub fn start() -> Test {
        Test::start_with(Some([1; 32]))
    }

    fn start_with(key: Option<[u8; 32]>) -> Test {
        let turn = TURN.lock().unwrap_or_else(|held| held.into_inner());
        let fake = Fake::default();
        fake.world().addons = vec![films(), more()];
        let folder = tempfile::tempdir().unwrap();
        let core = start_with(key, &folder, &fake).unwrap();
        Test { fake, core, folder, _turn: turn }
    }

    pub fn signed_in() -> Test {
        Test::start().sign_in()
    }

    pub fn signed_in_without_a_key() -> Test {
        Test::start_with(None).sign_in()
    }

    /// Everything in the folder, by the file's name.
    pub fn kept(&self) -> Vec<(String, String)> {
        let files = std::fs::read_dir(self.folder.path()).unwrap().map(|file| file.unwrap());
        let text = |file: &std::fs::DirEntry| std::fs::read(file.path()).unwrap();
        files
            .map(|file| {
                let name = file.file_name().to_string_lossy().into_owned();
                (name, String::from_utf8_lossy(&text(&file)).into_owned())
            })
            .collect()
    }

    fn sign_in(self) -> Test {
        let test = self;
        test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
        assert_eq!(
            test.view(View::Account)["state"],
            "signedIn",
            "{:?}",
            test.fake.world().notices
        );
        test
    }

    /// As if the app was closed and opened again.
    pub fn restart(self) -> Test {
        Core::stop(Duration::from_secs(5));
        let core = start(&self.folder, &self.fake).unwrap();
        Test { core, ..self }
    }

    pub fn try_send(&self, command: Value) -> Result<(), String> {
        let command: Command = serde_json::from_value(command).unwrap();
        self.core.send(command)
    }

    /// Runs a command and waits for everything that follows from it.
    pub fn send(&self, command: Value) {
        self.try_send(command).unwrap();
        self.settle();
    }

    pub fn settle(&self) {
        assert!(self.core.settle(Duration::from_secs(5)), "still running");
    }

    /// Lets the slow answers in, and waits for what follows from them.
    pub fn release(&self) {
        let late = {
            let mut world = self.fake.world();
            world.slow.clear();
            std::mem::take(&mut world.late)
        };
        for (id, answer) in late {
            self.core.answer(id, answer);
        }
        self.settle();
    }

    pub fn view(&self, view: View) -> Value {
        serde_json::from_slice(&self.core.view(view)).unwrap()
    }

    pub fn notices(&self) -> Vec<NoticeKind> {
        self.fake.world().notices.drain(..).map(|notice| notice.kind).collect()
    }

    pub fn names(&self, view: View) -> Vec<String> {
        let list = self.view(view);
        let list = list.as_array().unwrap().iter();
        list.map(|item| item["name"].as_str().unwrap().to_owned()).collect()
    }

    /// The id of a source on screen, by its name.
    pub fn source(&self, name: &str) -> String {
        let sources = self.view(View::Sources);
        let groups = sources["groups"].as_array().unwrap().iter();
        let mut items = groups.flat_map(|group| group["items"].as_array().unwrap());
        items.find(|item| item["name"] == name).unwrap()["id"].as_str().unwrap().to_owned()
    }
}
