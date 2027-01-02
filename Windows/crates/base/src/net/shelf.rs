//! Where answers are kept, by the rules that servers give for them (RFC 9111, as a browser of one person does it).
//!
//! Each is a file of its own: the body, then what was said about it. So nothing has to be read at the start, one that is found costs one read, and the
//! file's own time says when it was last used. Writing and throwing away happen after the answer was given.

use std::fs::{self, File, FileTimes};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use http::header::{self, HeaderMap, HeaderName};
use ring::digest;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use url::Url;

use super::{Ask, Cache, Headers};

/// A place for answers, with room for so many bytes. When it is full, those that nobody used for the longest time go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shelf { name: &'static str, room: u64, is_on_disk: bool }

impl Shelf {
    /// 200 MB on the disk.
    pub const USUAL: Shelf = Shelf::new("Net", 200 << 20);
    /// For what may not be kept at all.
    pub const NOWHERE: Shelf = Shelf { name: "", room: 0, is_on_disk: false };

    /// On the disk, in a folder of this name.
    pub const fn new(name: &'static str, room: u64) -> Shelf { Shelf { name, room, is_on_disk: true } }
    /// Only while PPlay is open: for what has something of the viewer's in its address.
    pub const fn in_memory(name: &'static str, room: u64) -> Shelf { Shelf { name, room, is_on_disk: false } }

    fn folder(&self) -> PathBuf { crate::places::cache().join(self.name) }

    /// Throws everything away, also what is on its way now.
    pub fn forget(&self) {
        let (shelf, state) = (*self, self.state());
        { let mut state = state.lock().unwrap(); state.round += 1; state.memory.clear(); state.size = None }
        if shelf.is_on_disk { super::threads().spawn_blocking(move || { let _turn = state.lock().unwrap(); let _ = fs::remove_dir_all(shelf.folder()); }); }
    }

    /// How much is on it.
    pub fn size(&self) -> u64 {
        // What is still being written has a point before its name.
        let is_whole = |file: &PathBuf| !file.file_name().is_some_and(|name| name.as_encoded_bytes().starts_with(b"."));
        if self.is_on_disk {
            files(&self.folder()).iter().filter(|(file, ..)| is_whole(file)).map(|(_, size, _)| size).sum()
        } else {
            self.state().lock().unwrap().memory.values().map(|kept| kept.0.size()).sum()
        }
    }

    pub(super) fn round(&self) -> u64 { self.state().lock().unwrap().round }

    fn state(&self) -> Arc<Mutex<State>> {
        static STATES: LazyLock<Mutex<FxHashMap<&'static str, Arc<Mutex<State>>>>> = LazyLock::new(Mutex::default);
        STATES.lock().unwrap().entry(self.name).or_default().clone()
    }

    pub(super) async fn find(&self, ask: &Ask) -> Option<Kept> {
        let kept = if self.is_on_disk {
            let file = self.folder().join(name(&ask.url));
            tokio::task::spawn_blocking(move || read(&file)).await.ok()??
        } else {
            let state = self.state();
            let mut state = state.lock().unwrap();
            state.turn += 1;
            let turn = state.turn;
            let found = state.memory.get_mut(ask.url.as_str())?;
            found.1 = turn;
            found.0.clone()
        };
        // Two addresses never have the same name, and a server can give others another answer.
        (kept.about.url == ask.url.as_str() && kept.about.varies.iter().all(|(name, value)| ask.said(name).unwrap_or_default() == value)).then_some(kept)
    }

    /// - `round`: from before the request. What was asked for before everything was thrown away isn't kept.
    pub(super) fn keep(&self, ask: &Ask, kept: Kept, round: u64) {
        let (shelf, state) = (*self, self.state());
        // One large one isn't worth many small ones.
        if kept.size() > self.room / 20 { return self.drop_one(ask) }
        if !self.is_on_disk {
            let mut state = state.lock().unwrap();
            if state.round != round { return }
            state.turn += 1;
            let turn = state.turn;
            state.memory.insert(ask.url.to_string(), (kept, turn));
            let mut size: u64 = state.memory.values().map(|kept| kept.0.size()).sum();
            while size > self.room {
                let Some(oldest) = state.memory.iter().min_by_key(|(_, kept)| kept.1).map(|(url, _)| url.clone()) else { break };
                size -= state.memory.remove(&oldest).map_or(0, |kept| kept.0.size());
            }
            return;
        }
        let file = self.folder().join(name(&ask.url));
        tokio::task::spawn_blocking(move || {
            let mut state = state.lock().unwrap();
            if state.round != round { return }
            let Ok(about) = serde_json::to_vec(&kept.about) else { return };
            let bytes = [&kept.body, about.as_slice(), &(about.len() as u32).to_le_bytes(), MARK].concat();
            let before = fs::metadata(&file).map_or(0, |about| about.len());
            if let Err(problem) = crate::places::write_lightly(&file, &bytes) { return log::warn!("an answer can't be kept: {problem}") }
            // Counted once, and then only what changes.
            let size = match state.size {
                Some(size) => (size + bytes.len() as u64).saturating_sub(before),
                None => files(&shelf.folder()).iter().map(|(_, size, _)| size).sum(),
            };
            state.size = Some(if size > shelf.room { shelf.make_room() } else { size });
        });
    }

    /// Down to nine tenths, so that not every new one has to look for the oldest.
    fn make_room(&self) -> u64 {
        let mut files = files(&self.folder());
        files.sort_by_key(|(_, _, used)| *used);
        let mut size: u64 = files.iter().map(|(_, size, _)| size).sum();
        for (file, length, _) in files {
            if size <= self.room / 10 * 9 { break }
            if fs::remove_file(file).is_ok() { size -= length }
        }
        size
    }

    pub(super) fn drop_one(&self, ask: &Ask) {
        let state = self.state();
        if !self.is_on_disk { state.lock().unwrap().memory.remove(ask.url.as_str()); return }
        let file = self.folder().join(name(&ask.url));
        tokio::task::spawn_blocking(move || {
            let mut state = state.lock().unwrap();
            let length = fs::metadata(&file).map_or(0, |about| about.len());
            if fs::remove_file(&file).is_ok() { state.size = state.size.map(|size| size.saturating_sub(length)) }
        });
    }
}

#[derive(Default)]
struct State {
    /// Counts up when everything is thrown away.
    round: u64,
    /// Of what is on the disk, once somebody had to know.
    size: Option<u64>,
    memory: FxHashMap<String, (Kept, u64)>,
    turn: u64,
}

const MARK: &[u8; 4] = b"PPN1";

fn name(url: &Url) -> String {
    let hash = digest::digest(&digest::SHA256, url.as_str().as_bytes());
    hash.as_ref()[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

fn files(folder: &PathBuf) -> Vec<(PathBuf, u64, SystemTime)> {
    fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| {
        let about = entry.metadata().ok()?;
        about.is_file().then(|| (entry.path(), about.len(), about.modified().unwrap_or(UNIX_EPOCH)))
    }).collect()
}

fn read(file: &PathBuf) -> Option<Kept> {
    let mut open = File::open(file).ok()?;
    let about = open.metadata().ok()?;
    let mut bytes = Vec::with_capacity(about.len() as usize + 1);
    open.read_to_end(&mut bytes).ok()?;
    let used = about.modified();
    let rest = bytes.strip_suffix(MARK)?;
    let (rest, length) = rest.split_last_chunk::<4>()?;
    let body = rest.len().checked_sub(u32::from_le_bytes(*length) as usize)?;
    let about: About = serde_json::from_slice(&rest[body..]).ok()?;
    bytes.truncate(body);
    // Once an hour is enough to know which ones nobody uses.
    if used.is_ok_and(|used| used.elapsed().is_ok_and(|ago| ago > Duration::from_secs(3600))) && let Ok(open) = File::options().write(true).open(file) {
        let _ = open.set_times(FileTimes::new().set_modified(SystemTime::now()));
    }
    let headers = about.headers.iter().map(|(name, value)| (name, value)).collect();
    Some(Kept { status: about.status, headers, body: bytes.into(), about })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct About {
    url: String,
    status: u16,
    headers: Vec<(String, String)>,
    /// What of the request the answer depends on.
    varies: Vec<(String, String)>,
    /// When the server said it, in seconds since 1970.
    at: u64,
}

/// An answer that is or can be kept.
#[derive(Clone, Debug)]
pub(super) struct Kept { pub status: u16, pub headers: Headers, pub body: Bytes, about: About }

pub(super) enum Use { AsItIs, /** With these in the request the server can say that it is still the same. */ AfterAsking(Vec<(HeaderName, String)>), Not }

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs()) }

/// What a server wants of whoever keeps its answers.
#[derive(Default)]
struct Wishes { lasts: Option<u64>, never: bool, always_asks: bool }

impl Wishes {
    fn of(headers: &Headers) -> Wishes {
        let mut wishes = Wishes::default();
        for wish in headers.all("cache-control").flat_map(|line| line.split(',')) {
            let (name, value) = wish.split_once('=').map_or((wish, None), |(name, value)| (name, Some(value.trim().trim_matches('"'))));
            match name.trim().to_ascii_lowercase().as_str() {
                "no-store" => wishes.never = true,
                "no-cache" => wishes.always_asks = true,
                // A number that makes no sense has run out already.
                "max-age" => wishes.lasts = Some(value.and_then(|value| value.parse().ok()).unwrap_or(0)),
                _ => {}
            }
        }
        if headers.get("cache-control").is_none() && headers.get("pragma").is_some_and(|pragma| pragma.contains("no-cache")) { wishes.always_asks = true }
        wishes
    }
}

fn moment(headers: &Headers, name: &str) -> Option<u64> {
    httpdate::parse_http_date(headers.get(name)?).ok()?.duration_since(UNIX_EPOCH).ok().map(|time| time.as_secs())
}

impl Kept {
    /// `None` for what may not or need not be kept.
    pub fn new(ask: &Ask, status: u16, headers: &Headers, body: &Bytes) -> Option<Kept> {
        let wishes = Wishes::of(headers);
        if wishes.never || headers.all("vary").any(|names| names.contains('*')) { return None }
        let lasts = lasts(headers, status, &wishes);
        match status {
            200 | 203 | 300 | 301 | 308 | 404 | 410 => {}
            302 | 303 | 307 if wishes.lasts.is_some() || headers.get("expires").is_some() => {}
            _ => return None,
        }
        // Kept for those who take it however old it is, but never that there is nothing.
        let is_for_later = ask.cache == Cache::Prefer && status < 400;
        if ask.cache == Cache::Prefer && status >= 400 { return None }
        if lasts == 0 && headers.get("etag").is_none() && headers.get("last-modified").is_none() && !is_for_later { return None }
        // What was packed on the way is unpacked here, and there is always the same wish for it.
        let varies = headers
            .all("vary")
            .flat_map(|names| names.split(','))
            .map(|name| name.trim().to_ascii_lowercase())
            .filter(|name| !name.is_empty() && name != "accept-encoding")
            .map(|name| {
                let value = ask.said(&name).unwrap_or_default().to_owned();
                (name, value)
            })
            .collect();
        let about = About { url: ask.url.as_str().to_owned(), status, headers: written(headers), varies, at: said_at(headers) };
        Some(Kept { status, headers: headers.clone(), body: body.clone(), about })
    }

    fn size(&self) -> u64 { self.body.len() as u64 + 500 }

    pub fn may_be_used(&self, cache: Cache) -> Use {
        match cache {
            Cache::Only => return Use::AsItIs,
            Cache::Prefer if self.status < 400 => return Use::AsItIs,
            Cache::Prefer | Cache::Ignore => return Use::Not,
            Cache::Usual => {}
        }
        let wishes = Wishes::of(&self.headers);
        if !wishes.always_asks && now().saturating_sub(self.about.at) < lasts(&self.headers, self.status, &wishes) { return Use::AsItIs }
        let asks: Vec<(HeaderName, String)> = [("etag", header::IF_NONE_MATCH), ("last-modified", header::IF_MODIFIED_SINCE)].into_iter()
            .filter_map(|(said, asks)| Some((asks, self.headers.get(said)?.to_owned()))).collect();
        if asks.is_empty() { Use::Not } else { Use::AfterAsking(asks) }
    }

    /// The server said that it is still the same, and perhaps something newer about it.
    pub fn renewed(mut self, newer: Headers) -> Kept {
        let mut headers: HeaderMap = std::mem::take(&mut self.headers.0);
        for name in newer.0.keys() {
            if [header::CONTENT_LENGTH, header::CONTENT_ENCODING, header::CONTENT_TYPE, header::TRANSFER_ENCODING].contains(name) { continue }
            headers.remove(name);
            for value in newer.0.get_all(name) { headers.append(name, value.clone()); }
        }
        if !newer.0.contains_key(header::AGE) { headers.remove(header::AGE); }
        if !newer.0.contains_key(header::DATE) { headers.remove(header::DATE); }
        self.headers = Headers(headers);
        (self.about.headers, self.about.at) = (written(&self.headers), said_at(&self.headers));
        self
    }
}

fn written(headers: &Headers) -> Vec<(String, String)> { headers.iter().map(|(name, value)| (name.to_owned(), value.to_owned())).collect() }

/// Others on the way may have had it for a while. A server whose clock goes wrong isn't believed.
fn said_at(headers: &Headers) -> u64 { now().saturating_sub(headers.get("age").and_then(|age| age.trim().parse().ok()).unwrap_or(0)) }

/// For how many seconds it is fresh.
fn lasts(headers: &Headers, status: u16, wishes: &Wishes) -> u64 {
    if let Some(lasts) = wishes.lasts { return lasts }
    let date = moment(headers, "date").unwrap_or_else(now);
    // What is no date has run out.
    if headers.get("expires").is_some() { return moment(headers, "expires").map_or(0, |expires| expires.saturating_sub(date)) }
    // Without a word about it: what hasn't changed for long won't change soon.
    if !matches!(status, 200 | 203 | 300 | 301 | 308 | 410) { return 0 }
    moment(headers, "last-modified").map_or(0, |changed| (date.saturating_sub(changed) / 10).min(86_400))
}
