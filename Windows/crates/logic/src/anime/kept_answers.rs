//! What public lists say about titles.

use crate::core::Url;
use crate::platform::{KeptFile, Later};
use pplay_base::dates::Date;
use pplay_base::exec::Sender;
use pplay_base::net::{self, Ask};
use pplay_base::{blocking, channel, spawn};
use rustc_hash::FxHashMap;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// Asks an address. Gives the status and what came, or nothing when nothing came.
pub type Fetch = Rc<dyn Fn(Url) -> Later<Option<(u16, Vec<u8>)>>>;
/// The tests have a clock of their own.
pub type Now = Rc<dyn Fn() -> Date>;

/// Asks a public list about a title once and keeps what it says on this device. Whatever goes wrong only means that nothing is
/// known, or what was known before. Window's thread only; what takes time happens elsewhere.
pub struct KeptAnswers<V>(Rc<Inner<V>>);

impl<V> Clone for KeptAnswers<V> { fn clone(&self) -> Self { KeptAnswers(self.0.clone()) } }

type All<V> = FxHashMap<String, Kept<V>>;

#[derive(Serialize, Deserialize, Clone)]
struct Kept<V> { value: V, asked: Date }

struct Inner<V> {
    file: Rc<KeptFile<All<V>>>,
    /// How many titles are kept.
    limit: usize,
    read: fn(&[u8]) -> Option<V>,
    /// What it means when the list doesn't have the title. `None` if that isn't an answer.
    absent: Option<V>,
    /// How long what it said is good for, in seconds.
    lasts: fn(&V) -> f64,
    fetch: Fetch,
    now: Now,
    kept: RefCell<Option<Arc<All<V>>>>,
    /// Who waits for which answer.
    asking: RefCell<FxHashMap<String, Vec<Sender<Option<V>>>>>,
    rests_until: Cell<Option<Date>>,
}

impl<V: Clone + Serialize + DeserializeOwned + Send + Sync + 'static> KeptAnswers<V> {
    pub fn new(file: PathBuf, limit: usize, fetch: Fetch, now: Now, read: fn(&[u8]) -> Option<V>, absent: Option<V>, lasts: fn(&V) -> f64) -> KeptAnswers<V> {
        KeptAnswers(Rc::new(Inner { file: KeptFile::new(file), limit, read, absent, lasts, fetch, now, kept: RefCell::default(), asking: RefCell::default(),
                                    rests_until: Cell::new(None) }))
    }

    /// What is on the device, however old.
    pub async fn known(&self, key: &str) -> Option<V> { self.0.saved().await.get(key).map(|kept| kept.value.clone()) }

    /// Everything on the device, what was asked for last first.
    pub async fn all(&self) -> Vec<V> {
        let all = self.0.saved().await;
        let mut list: Vec<&Kept<V>> = all.values().collect();
        list.sort_by(|one, other| (other.asked - one.asked).total_cmp(&0.0));
        list.into_iter().map(|kept| kept.value.clone()).collect()
    }

    /// What is on the device while it is fresh, or else what is at the address.
    pub async fn value(&self, key: &str, address: Url) -> Option<V> {
        let inner = &self.0;
        let old = inner.saved().await.get(key).cloned();
        let now = (inner.now)();
        if let Some(old) = &old && now - old.asked < (inner.lasts)(&old.value) { return Some(old.value.clone()) }
        let (sender, mut answers) = channel();
        let is_asked = inner.asking.borrow().contains_key(key);
        if !is_asked && inner.rests_until.get().is_some_and(|until| until - now > 0.0) { return old.map(|old| old.value) }
        inner.asking.borrow_mut().entry(key.to_owned()).or_default().push(sender);
        if !is_asked {
            // It goes on when whoever asked first has left, and then others find it on the device.
            let (inner, key) = (inner.clone(), key.to_owned());
            spawn(async move {
                let value = inner.ask(address).await;
                if let Some(value) = &value { inner.keep(value.clone(), &key).await }
                for one in inner.asking.borrow_mut().remove(&key).into_iter().flatten() { one.send(value.clone()) }
            });
        }
        answers.next().await.flatten().or(old.map(|old| old.value))
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) { self.0.file.flush().await }
}

impl<V: Clone + Serialize + DeserializeOwned + Send + Sync + 'static> Inner<V> {
    async fn ask(&self, address: Url) -> Option<V> {
        let (status, answer) = (self.fetch)(address).await?;
        if (200..300).contains(&status) { let read = self.read; return blocking(move || read(&answer)).await }
        if status == 404 { return self.absent.clone() }
        // It is refused, too much, or the site has trouble. None of that is better a second later.
        if status == 403 || status == 429 || status >= 500 { self.rests_until.set(Some((self.now)() + 15.0 * 60.0)) }
        None
    }

    async fn saved(&self) -> Arc<All<V>> {
        if let Some(kept) = &*self.kept.borrow() { return kept.clone() }
        let stored = Arc::new(self.file.read().await.unwrap_or_default());
        // Somebody else may have been faster, and know more by now.
        self.kept.borrow_mut().get_or_insert(stored).clone()
    }

    async fn keep(&self, value: V, key: &str) {
        drop(self.saved().await);
        let mut kept = self.kept.borrow_mut();
        let Some(kept) = kept.as_mut() else { return };
        let all = Arc::make_mut(kept);
        all.insert(key.to_owned(), Kept { value, asked: (self.now)() });
        if all.len() > self.limit {
            let mut ages: Vec<(Date, String)> = all.iter().map(|(key, kept)| (kept.asked, key.clone())).collect();
            ages.sort_by(|one, other| (one.0 - other.0).total_cmp(&0.0));
            for (_, key) in &ages[..all.len() - self.limit] { all.remove(key); }
        }
        self.file.write(kept.clone());
    }
}

/// Lists on the internet that anyone may ask. They only ever get a title's number or name, a genre or a country, and
/// nothing else about the viewer.
pub struct PublicList;

impl PublicList {
    pub fn live() -> Fetch { Rc::new(|address| Box::pin(PublicList::fetch(address))) }

    async fn fetch(mut address: Url) -> Option<(u16, Vec<u8>)> {
        // It can lead somewhere else, but not for ever.
        for _ in 0..8 {
            let found = net::fetch(Ask::get(address.clone()).timeout(Duration::from_secs(10)).cache(net::Cache::Ignore)).await.ok()?;
            // TVmaze sometimes says where a series is in a way of its own, which nothing follows by itself.
            if let 300..400 = found.status && let Some(place) = found.headers.get("x-redirect").and_then(|place| address.join(place).ok())
                && place.host_str() == address.host_str() && place.path() != address.path() {
                let mut place = place;
                let _ = place.set_scheme(address.scheme());
                address = place;
                continue;
            }
            return Some((found.status, found.body.into()));
        }
        None
    }
}
