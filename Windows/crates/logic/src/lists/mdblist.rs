//! Asks MDBList for lists and for everything it knows in an order.

use crate::core::Url;
use crate::platform::Later;
use pplay_base::dates::Date;
use pplay_base::exec::Sender;
use pplay_base::{blocking, channel, net, places, spawn};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MdbFailure { NoKey, Refused, UsedUp, Unreachable }

impl std::fmt::Display for MdbFailure { fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result { write!(to, "{self:?}") } }
impl std::error::Error for MdbFailure {}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MdbPage {
    #[serde(with = "as_text")]
    pub answer: Arc<Vec<u8>>,
    pub has_more: bool,
    /// Of all pages together, where it says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<i64>,
}

/// Asks an address. `None` when nothing came.
pub type MdbFetch = Rc<dyn Fn(Url) -> Later<Option<net::Answer>>>;
type Key = Arc<dyn Fn() -> Option<String> + Send + Sync>;
type Found = Result<MdbPage, MdbFailure>;
type Waiting = Rc<RefCell<Vec<Sender<Found>>>>;

#[derive(Serialize, Deserialize, Clone)]
struct Kept { page: MdbPage, asked: Date }

/// Asks MDBList for lists and for everything it knows in an order, with the viewer's own key. It gets the words that were searched for,
/// a list's number, or a genre, a country and years, and nothing else about the viewer.
///
/// Neither the key nor an address with it is ever logged or kept. What it said is kept for a day, because an account without a
/// subscription has 1,000 questions a day for all of its apps together. Window's thread only; what takes time happens elsewhere.
#[derive(Clone)]
pub struct MdbList(Rc<Inner>);

struct Inner {
    folder: PathBuf,
    /// It may read a file.
    key: Key,
    fetch: MdbFetch,
    now: Rc<dyn Fn() -> Date>,
    kept: RefCell<FxHashMap<String, Kept>>,
    /// Who waits for which answer.
    asking: RefCell<FxHashMap<String, Waiting>>,
    rests: RefCell<Option<(String, MdbFailure, Date)>>,
    /// Counts how often everything was forgotten, so that a late answer isn't kept after all.
    round: Cell<u64>,
    /// The round that the files are from. Held by whoever reads or writes them.
    files: Arc<Mutex<u64>>,
}

impl MdbList {
    pub const LASTS: f64 = 24.0 * 60.0 * 60.0;
    const MOST_KEPT: usize = 60;

    pub fn with(folder: PathBuf, key: Key, fetch: MdbFetch, now: Rc<dyn Fn() -> Date>) -> MdbList {
        MdbList(Rc::new(Inner { folder, key, fetch, now, kept: RefCell::default(), asking: RefCell::default(), rests: RefCell::default(), round: Cell::new(0),
                                files: Arc::default() }))
    }

    pub async fn has_key(&self) -> bool { self.0.key().await.is_some() }

    /// - `path`: such as "lists/search".
    /// - `questions`: such as ("query", "horror"), always in the same order for the same question.
    pub async fn page(&self, path: &str, questions: &[(&str, &str)]) -> Found {
        let inner = &self.0;
        let key = inner.key().await.ok_or(MdbFailure::NoKey)?;
        let (Some(asked), Some(address)) = (address(path, questions, None), address(path, questions, Some(&key))) else { return Err(MdbFailure::Unreachable) };
        let name = String::from(asked);
        if let Some(known) = inner.saved(&name).await && (inner.now)() - known.asked < MdbList::LASTS { return Ok(known.page) }
        let (sender, mut answers) = channel();
        let asking = inner.asking.borrow().get(&name).cloned();
        let is_first = asking.is_none();
        match asking {
            Some(waiting) => waiting.borrow_mut().push(sender),
            None => {
                if let Some((resting, why, until)) = &*inner.rests.borrow() && *resting == key && (inner.now)() < *until { return Err(*why) }
                let waiting: Waiting = Rc::new(RefCell::new(vec![sender]));
                inner.asking.borrow_mut().insert(name.clone(), waiting.clone());
                // It goes on when whoever asked first has left, and then others find it on the device.
                let (inner, name, round) = (inner.clone(), name.clone(), inner.round.get());
                spawn(async move {
                    let found = inner.ask(address, key).await;
                    if round == inner.round.get() {
                        if let Ok(page) = &found { inner.keep(page.clone(), &name) }
                        inner.asking.borrow_mut().remove(&name);
                    }
                    for one in waiting.take() { one.send(found.clone()) }
                });
            }
        }
        match answers.next().await.unwrap_or(Err(MdbFailure::Unreachable)) {
            // What it said yesterday is better than nothing, but not with a key that it doesn't take any more.
            Err(why) if is_first && why != MdbFailure::Refused => inner.saved(&name).await.map(|known| known.page).ok_or(why),
            found => found,
        }
    }

    /// For when the key is taken away or changed.
    pub async fn forget(&self) {
        let inner = &self.0;
        inner.round.set(inner.round.get() + 1);
        (*inner.kept.borrow_mut(), *inner.asking.borrow_mut(), *inner.rests.borrow_mut()) = Default::default();
        let (folder, files, round) = (inner.folder.clone(), inner.files.clone(), inner.round.get());
        blocking(move || {
            let mut held = files.lock().unwrap_or_else(|held| held.into_inner());
            let _ = std::fs::remove_dir_all(folder);
            *held = round;
        }).await;
    }
}

impl Inner {
    async fn key(&self) -> Option<String> { let key = self.key.clone(); blocking(move || key()).await }

    async fn ask(&self, address: Url, key: String) -> Found {
        let answer = (self.fetch)(address).await.ok_or(MdbFailure::Unreachable)?;
        match answer.status {
            200..300 => Ok(MdbPage {
                has_more: answer.headers.get("X-Has-More").is_some_and(|more| more.eq_ignore_ascii_case("true")),
                total: answer.headers.get("X-Total-Items").and_then(|total| total.parse().ok()),
                answer: Arc::new(answer.body.into()),
            }),
            401 | 403 => {
                *self.rests.borrow_mut() = Some((key, MdbFailure::Refused, (self.now)() + 15.0 * 60.0));
                Err(MdbFailure::Refused)
            }
            429 => {
                let seconds = answer.headers.get("Retry-After").and_then(|wait| wait.parse::<f64>().ok()).unwrap_or(15.0 * 60.0);
                *self.rests.borrow_mut() = Some((key, MdbFailure::UsedUp, (self.now)() + seconds.max(5.0).min(60.0 * 60.0)));
                Err(MdbFailure::UsedUp)
            }
            _ => Err(MdbFailure::Unreachable),
        }
    }

    // Keeping

    async fn saved(&self, name: &str) -> Option<Kept> {
        if let Some(known) = self.kept.borrow().get(name) { return Some(known.clone()) }
        let (path, files, round) = (self.folder.join(file(name)), self.files.clone(), self.round.get());
        let known: Kept = blocking(move || {
            let held = files.lock().unwrap_or_else(|held| held.into_inner());
            if *held != round { return None }
            serde_json::from_slice(&std::fs::read(path).ok()?).ok()
        }).await?;
        if round != self.round.get() { return None }
        Some(self.kept.borrow_mut().entry(name.to_owned()).or_insert(known).clone())
    }

    fn keep(&self, page: MdbPage, name: &str) {
        let new = Kept { page, asked: (self.now)() };
        let mut kept = self.kept.borrow_mut();
        if kept.len() >= MdbList::MOST_KEPT { kept.clear() }
        kept.insert(name.to_owned(), new.clone());
        let (folder, file, files, round) = (self.folder.clone(), file(name), self.files.clone(), self.round.get());
        spawn(async move {
            blocking(move || {
                let held = files.lock().unwrap_or_else(|held| held.into_inner());
                if *held != round { return }
                // Nothing in it is missed for long: it is asked for again.
                if let Ok(json) = serde_json::to_vec(&new) { let _ = places::write_lightly(&folder.join(file), &json); }
                tidy(&folder);
            }).await
        });
    }
}

/// The oldest files go.
fn tidy(folder: &Path) {
    let Ok(all) = std::fs::read_dir(folder) else { return };
    let all: Vec<PathBuf> = all.filter_map(|file| Some(file.ok()?.path())).collect();
    if all.len() <= MdbList::MOST_KEPT { return }
    let day = |file: &PathBuf| std::fs::metadata(file).and_then(|facts| facts.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    let mut old: Vec<(SystemTime, PathBuf)> = all.into_iter().map(|file| (day(&file), file)).collect();
    old.sort();
    for (_, file) in &old[..old.len() - MdbList::MOST_KEPT] { let _ = std::fs::remove_file(file); }
}

fn file(name: &str) -> String {
    // A name that is the same at every launch.
    let mut number = name.bytes().fold(14_695_981_039_346_656_037_u64, |number, byte| (number ^ u64::from(byte)).wrapping_mul(1_099_511_628_211));
    let mut digits = Vec::new();
    loop {
        digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(number % 36) as usize] as char);
        number /= 36;
        if number == 0 { break }
    }
    digits.into_iter().rev().chain(".json".chars()).collect()
}

fn address(path: &str, questions: &[(&str, &str)], key: Option<&str>) -> Option<Url> {
    let mut text = format!("https://api.mdblist.com/{path}");
    for (place, (name, value)) in questions.iter().copied().chain(key.map(|key| ("apikey", key))).enumerate() {
        text.push(if place == 0 { '?' } else { '&' });
        text.push_str(name);
        text.push('=');
        write(value, &mut text);
    }
    Url::parse(&text).ok()
}

/// Only letters, digits and - . _ ~ stay as they are.
fn write(value: &str, text: &mut String) {
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { text.push(byte as char) } else { text.push_str(&format!("%{byte:02X}")) }
    }
}

/// Bytes as text, as Swift writes them.
mod as_text {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use std::sync::Arc;

    pub fn serialize<S: Serializer>(data: &Arc<Vec<u8>>, to: S) -> Result<S::Ok, S::Error> { to.serialize_str(&STANDARD.encode(data.as_slice())) }
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Arc<Vec<u8>>, D::Error> {
        STANDARD.decode(String::deserialize(from)?).map(Arc::new).map_err(D::Error::custom)
    }
}
