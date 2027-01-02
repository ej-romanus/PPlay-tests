//! The viewer's own key for MDBList. It stays on this device, sealed for them by Windows, and is never logged.

use super::{OpenScores, RatingsLibrary};
use crate::core::Url;
use crate::lists::MdbList;
use pplay_base::dates::Date;
use pplay_base::net::{self, Ask};
use pplay_base::{places, seal::Keychain};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct RatingsKey;

/// What was read from the disk. Pages ask each time they are built.
static KNOWN: Mutex<Option<Option<String>>> = Mutex::new(None);

impl RatingsKey {
    fn keychain() -> Keychain { Keychain::new("ratings", "mdblist") }

    pub fn saved() -> Option<String> {
        let mut known = KNOWN.lock().unwrap_or_else(|held| held.into_inner());
        if let Some(known) = &*known { return known.clone() }
        match RatingsKey::keychain().read() {
            Ok(kept) => known.insert(kept.and_then(|kept| String::from_utf8(kept).ok()).filter(|kept| !kept.is_empty())).clone(),
            // It may be there in a moment.
            Err(_) => None,
        }
    }

    /// False if it couldn't be kept.
    pub fn save(key: &str) -> bool { RatingsKey::forgetting(|keychain| keychain.keep(key.as_bytes()).is_ok()) }

    pub fn remove() -> bool { RatingsKey::forgetting(|keychain| keychain.remove().is_ok()) }

    fn forgetting(change: impl FnOnce(&Keychain) -> bool) -> bool {
        let mut known = KNOWN.lock().unwrap_or_else(|held| held.into_inner());
        *known = None;
        change(&RatingsKey::keychain())
    }
}

pplay_base::shared!(RatingsLibrary);

impl RatingsLibrary {
    fn new() -> RatingsLibrary {
        RatingsLibrary::with(places::cache().join("Ratings.json"), Rc::new(RatingsLibrary::key), Rc::new(|address| Box::pin(RatingsLibrary::live(address))),
                             Rc::new(|id| Box::pin(async move { OpenScores::shared().metacritic(&id).await })), Rc::new(Date::now))
    }

    /// Whether scores can come for a title.
    pub fn has_key() -> bool { RatingsLibrary::key().is_some() }

    fn key() -> Option<String> {
        #[cfg(debug_assertions)]
        if crate::core::Demo::is_on() { return Some("demo".to_owned()) }
        RatingsKey::saved()
    }

    /// Keeps nothing on disk, because the address holds the key.
    async fn live(address: Url) -> Option<(u16, Vec<u8>)> {
        let found = net::fetch(Ask::get(address).timeout(Duration::from_secs(15)).cache(net::Cache::Ignore)).await.ok()?;
        Some((found.status, found.body.into()))
    }
}

pplay_base::shared!(MdbList);

impl MdbList {
    fn new() -> MdbList {
        MdbList::with(places::cache().join("MDBList"), Arc::new(RatingsLibrary::key), Rc::new(|address| Box::pin(MdbList::live(address))), Rc::new(Date::now))
    }

    /// Keeps nothing on disk, because the address holds the key.
    async fn live(address: Url) -> Option<net::Answer> {
        net::fetch(Ask::get(address).timeout(Duration::from_secs(15)).cache(net::Cache::Ignore)).await.ok()
    }
}
