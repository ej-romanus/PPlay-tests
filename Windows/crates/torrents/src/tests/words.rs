use std::time::Duration;

use pplay_base::AppLanguage;
use pplay_logic::core::Url;
use serde_json::Value;

use super::{Folder, HASH, guessing, stats};
use crate::*;

fn server() -> TorrentServer { TorrentServer::new(4321, "secret") }
fn magnet(text: &str) -> Magnet { Magnet::read(text).unwrap() }
fn folder() -> Url { Url::parse("http://127.0.0.1:1/x").unwrap() }

fn sources(magnet: &Magnet) -> Vec<String> {
    let body: Value = serde_json::from_slice(&server().create(magnet).body.unwrap()).unwrap();
    assert!(body["guessFileIdx"].is_object());
    serde_json::from_value(body["peerSearch"]["sources"].clone()).unwrap()
}

#[test]
fn addresses() {
    let (server, mut magnet, root) = (server(), magnet(HASH), "http://127.0.0.1:4321/secret");
    assert_eq!(server.create(&magnet).url.as_str(), format!("{root}/{HASH}/create"));
    assert_eq!(server.create(&magnet).method.as_str(), "POST");
    assert!(server.create(&magnet).timeout > TorrentServer::PATIENCE);
    assert_eq!(server.heartbeat().url.as_str(), format!("{root}/heartbeat"));
    assert_eq!(server.heartbeat().timeout, Duration::from_secs(1));
    magnet.file = Some(3);
    assert_eq!(server.stats(&magnet).url.as_str(), format!("{root}/{HASH}/3/stats.json"));
}

#[test]
fn asks_the_links_trackers_or_the_usual_ones() {
    assert_eq!(sources(&magnet(&format!("magnet:?xt=urn:btih:{HASH}&tr=udp://a.example"))), ["tracker:udp://a.example"]);
    assert_eq!(sources(&magnet(HASH)), TorrentServer::TRACKERS.map(|tracker| format!("tracker:{tracker}")));
}

#[test]
fn reads_the_answer() {
    let answer = format!(r#"{{"infoHash":"{HASH}","name":"A","error":null,"peers":12,"unique":40,"downloadSpeed":4200000.5,"opts":{{"dht":true}},"guessedFileIdx":1,
        "files":[{{"name":"a.nfo","path":"A/a.nfo","length":10,"offset":0}},{{"name":"A.Film.mkv","path":"A/A.Film.mkv","length":900,"offset":10}}]}}"#);
    let torrent = server().torrent(&magnet(HASH), answer.as_bytes(), 200).unwrap();
    let film = torrent.chosen.as_ref().unwrap();
    assert_eq!(film.title(), "A Film");
    assert_eq!(torrent.link(film).as_str(), format!("http://127.0.0.1:4321/secret/{HASH}/1"));
}

#[test]
fn says_what_went_wrong() {
    AppLanguage::set("en");
    let magnet = magnet(HASH);
    let refused = |answer: &str, status| server().torrent(&magnet, answer.as_bytes(), status).unwrap_err();
    assert_eq!(refused("", 504), TorrentProblem::Nobody);
    assert_eq!(refused(r#"{"error":"no room"}"#, 500), TorrentProblem::Failed("no room".into()));
    assert_eq!(refused("", 500), TorrentProblem::Failed("".into()));
    assert_eq!(refused(r#"{"error":"This torrent is damaged."}"#, 504), TorrentProblem::Failed("This torrent is damaged.".into()));
    for reason in ["", "no room", "The video engine has stopped.", "listen tcp: too many open files"] {
        let words = TorrentProblem::Failed(reason.into()).to_string();
        assert!(words.ends_with('.') && !words.ends_with("..") && !words.contains("tcp"), "{words}");
    }
    AppLanguage::set("de");
    assert_ne!(TorrentProblem::Failed("The video engine has stopped.".into()).to_string(), "The video engine has stopped.");
}

#[test]
fn leaves_room_on_the_device() {
    assert_eq!(TorrentConfig::cache_bytes(100 << 30), 2 << 30);
    assert_eq!(TorrentConfig::cache_bytes(4 << 30), 1 << 30);
    assert!(TorrentConfig::cache_bytes(0) > 0);
    let folder = Folder::new();
    assert!(TorrentConfig::new(&folder.0, "secret", 0, false).unwrap().cache_bytes > 64 << 20, "the room wasn't found out");
}

#[test]
fn starts_quietly_on_mobile_data() {
    let folder = Folder::new();
    assert!(TorrentConfig::new(&folder.0, "secret", 0, true).unwrap().upload_bytes_per_s < 0);
    assert_eq!(TorrentConfig::new(&folder.0, "secret", 0, false).unwrap().upload_bytes_per_s, 262_144);
}

#[test]
fn loads_less_ahead_on_mobile_data() {
    let folder = Folder::new();
    let text = TorrentConfig::new(&folder.0, "secret", 7, true).unwrap().text();
    assert!(text.contains("\"readaheadBytes\":67108864"));
    assert!(TorrentConfig::new(&folder.0, "secret", 0, false).unwrap().text().contains("\"readaheadBytes\":268435456"));
    // As the engine reads them: Config in Libraries/Torrents/ppt/engine.go.
    let config: serde_json::Map<String, Value> = serde_json::from_str(&text).unwrap();
    let mut names: Vec<&str> = config.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["cacheBytes", "cacheDir", "metadataSeconds", "port", "readaheadBytes", "token", "uploadBytesPerS"]);
    assert_eq!((&config["port"], &config["token"], &config["metadataSeconds"]), (&7.into(), &"secret".into(), &90.into()));
}

fn numbers(torrent: &Torrent) -> Vec<i64> { torrent.videos.iter().map(|video| video.index).collect() }

#[test]
fn asks_which_episode() {
    let torrent = Torrent::new(&stats(&["E10.mkv", "E2.mkv", "E1.mkv"]), None, folder()).unwrap();
    assert_eq!(torrent.chosen, None);
    assert_eq!(numbers(&torrent), [2, 1, 0]);
    assert_eq!(Torrent::new(&stats(&["E1.mkv", "E2.mkv"]), Some(1), folder()).unwrap().chosen.unwrap().index, 1);
}

#[test]
fn leaves_out_samples() {
    let mut found = guessing(&["Sample.mkv", "Film.mkv", "Film.srt"], 1);
    let mut files = found.files.to_vec();
    files[0] = SharedFile { name: "Sample.mkv".into(), path: "Sample.mkv".into(), length: 50 };
    found.files = files.into();
    let torrent = Torrent::new(&found, None, folder()).unwrap();
    assert_eq!(numbers(&torrent), [1]);
    assert_eq!(torrent.chosen.unwrap().index, 1);
    assert_eq!(Torrent::new(&found, Some(0), folder()).unwrap().chosen.unwrap().index, 0);
}

#[test]
fn says_when_there_is_no_video() {
    assert_eq!(Torrent::new(&stats(&["a.txt"]), None, folder()), Err(TorrentProblem::NoVideo));
    assert_eq!(Torrent::new(&guessing(&[], -1), None, folder()), Err(TorrentProblem::NoVideo));
}

#[test]
fn says_how_it_goes() {
    AppLanguage::set("en");
    let going = |peers, download_speed| TorrentStats { peers, download_speed, unique: 40, stream_progress: Some(0.256), ..TorrentStats::default() };
    assert_eq!(TorrentStats::default().words(), TorrentStats::looking());
    assert!(going(1, 0.0).words().starts_with("1 person, "));
    assert!(going(12, 4_200_000.0).words().starts_with("12 people, 4"));
    assert!(going(12, 4_200_000.0).words().ends_with("/s"));
    let rows = going(12, 4_200_000.0).rows();
    assert_eq!((rows[0].1.as_str(), rows[2].1.as_str()), ("12 connected, 40 found", "26%"));
}

#[test]
fn asks_when_the_link_names_a_file_that_is_no_video() {
    let mut link = magnet(&format!("magnet:?xt=urn:btih:{HASH}&so=0"));
    let torrent = Torrent::new(&guessing(&["a.nfo", "E1.mkv", "E2.mkv"], 1), link.file, folder()).unwrap();
    assert_eq!(torrent.play(&mut link), None);
    assert_eq!(link.file, None);
    let torrent = Torrent::new(&guessing(&["a.nfo", "E1.mkv"], 1), link.file, folder()).unwrap();
    assert_eq!(torrent.play(&mut link).unwrap().1.path(), "/x/1");
    assert_eq!(link.file, Some(1));
}

#[test]
fn reads_only_what_is_about_a_torrent() {
    assert_eq!(TorrentServer::activity(b"null"), None);
    assert_eq!(TorrentServer::activity(br#"{"error":"bad info hash"}"#), None);
    let found = TorrentServer::activity(br#"{"peers":3,"unique":9,"downloadSpeed":1,"files":[],"error":"No room."}"#).unwrap();
    assert_eq!((found.peers, found.error.as_deref(), found.guessed_file_idx), (3, Some("No room."), None));
}
