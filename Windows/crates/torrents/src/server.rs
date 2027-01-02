//! The engine's server on this PC, and what can be asked of it.

use std::time::Duration;

use pplay_base::net::{Answer, Ask, Cache};
use pplay_logic::core::Url;
use serde::Deserialize;
use serde_json::json;

use crate::torrent::inside;
use crate::{Magnet, Torrent, TorrentProblem, TorrentStats};

#[derive(Clone, Debug, PartialEq)]
pub struct TorrentServer { root: Url }

impl TorrentServer {
    /// How long the engine looks for someone who has the film.
    pub const PATIENCE: Duration = Duration::from_secs(90);
    /// For links that don't say where to look.
    pub const TRACKERS: [&str; 5] = [
        "udp://tracker.opentrackr.org:1337/announce",
        "udp://open.stealth.si:80/announce",
        "udp://tracker.torrent.eu.org:451/announce",
        "udp://exodus.desync.com:6969/announce",
        "udp://open.demonii.com:1337/announce",
    ];

    /// - `token`: letters and digits, as the engine makes it.
    pub fn new(port: u16, token: &str) -> TorrentServer {
        TorrentServer { root: Url::parse(&format!("http://127.0.0.1:{port}/{token}")).expect("letters and digits make an address") }
    }

    pub fn folder(&self, magnet: &Magnet) -> Url { inside(&self.root, magnet.hash()) }

    /// Answers once the torrent's files are known.
    pub fn create(&self, magnet: &Magnet) -> Ask {
        let sources: Vec<String> = if magnet.trackers.is_empty() {
            Self::TRACKERS.iter().map(|tracker| format!("tracker:{tracker}")).collect()
        } else {
            magnet.trackers.iter().map(|tracker| format!("tracker:{tracker}")).collect()
        };
        self.ask(inside(&self.folder(magnet), "create"), Self::PATIENCE + Duration::from_secs(10))
            .json(&json!({ "peerSearch": { "sources": sources }, "guessFileIdx": {} }))
    }

    /// For a file that ends in ".torrent". The answer only says which torrent it is: see [`magnet`](Self::magnet).
    pub fn create_from(&self, file: &[u8]) -> Ask {
        let mut blob = String::with_capacity(file.len() * 2);
        for byte in file { for half in [byte >> 4, byte & 15] { blob.push(char::from_digit(half.into(), 16).unwrap_or('0')) } }
        self.ask(inside(&self.root, "create"), Duration::from_secs(10)).json(&json!({ "blob": blob }))
    }

    pub fn stats(&self, magnet: &Magnet) -> Ask {
        self.ask(inside(&self.folder(magnet), &format!("{}/stats.json", magnet.file.unwrap_or(0))), Duration::from_secs(5))
    }

    /// Ends the torrent's connections and deletes what there is of it.
    pub fn remove(&self, magnet: &Magnet) -> Ask { self.ask(inside(&self.folder(magnet), "remove"), Duration::from_secs(10)) }

    pub fn heartbeat(&self) -> Ask { self.ask(inside(&self.root, "heartbeat"), Duration::from_secs(1)) }

    fn ask(&self, url: Url, patience: Duration) -> Ask { Ask::get(url).timeout(patience).cache(Cache::Ignore).follows(false) }

    /// Reads the answer to `create`.
    pub fn torrent(&self, magnet: &Magnet, answer: &[u8], status: u16) -> Result<Torrent, TorrentProblem> {
        Torrent::new(&read(answer, status)?, magnet.file, self.folder(magnet))
    }

    /// Reads the answer to [`create_from`](Self::create_from).
    pub fn magnet(&self, answer: &Answer) -> Result<Magnet, TorrentProblem> {
        #[derive(Deserialize)]
        struct Tracker { url: String }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Known { info_hash: String, name: Option<String>, #[serde(default)] sources: Vec<Tracker> }
        let known: Known = read(&answer.body, answer.status)?;
        let mut magnet = Magnet::read(&known.info_hash).map_err(|_| TorrentProblem::Failed(String::new()))?;
        magnet.title = known.name.filter(|name| !name.is_empty());
        magnet.trackers = known.sources.into_iter().filter_map(|tracker| Some(tracker.url.strip_prefix("tracker:")?.to_owned())).collect();
        Ok(magnet)
    }

    /// Reads the answer to [`stats`](Self::stats). The engine says "null" of a torrent that isn't open.
    pub fn activity(answer: &[u8]) -> Option<TorrentStats> { serde_json::from_slice(answer).ok() }
}

fn read<T: serde::de::DeserializeOwned>(answer: &[u8], status: u16) -> Result<T, TorrentProblem> {
    #[derive(Deserialize)]
    struct Refusal { error: String }
    if status == 200 { return serde_json::from_slice(answer).map_err(|problem| TorrentProblem::Failed(problem.to_string())) }
    let reason = serde_json::from_slice::<Refusal>(answer).map(|refusal| refusal.error).unwrap_or_default();
    // It also says so of one that nobody can send any more, and there it doesn't help to wait.
    if status == 504 && reason != "This torrent is damaged." { return Err(TorrentProblem::Nobody) }
    log::warn!("The torrent engine refused with {status}: {reason}");
    Err(TorrentProblem::Failed(reason))
}
