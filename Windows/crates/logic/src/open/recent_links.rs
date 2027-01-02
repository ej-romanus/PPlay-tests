//! The links opened lately.

use crate::core::Url;
use crate::player::{LinkParser, PlayerItem, Resume};
use crate::torrents::{Magnet, TorrentFile};
use pplay_base::seal::{Problem, Seal};
use pplay_base::signal::Signal;
use pplay_base::tidy::Saved;
use pplay_base::{Date, Settings, shared, tr};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecentLink {
    pub url: Url,
    pub title: String,
    pub position: f64,
    pub duration: f64,
    pub opened: Date,
    /// With the file that was played last. `url` is the same for every link to the same torrent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magnet: Option<Magnet>,
}

/// The links opened lately, newest first, kept on this device. They are sealed, because a link can have the viewer's key in it.
pub struct RecentLinks {
    links: Signal<Arc<Vec<RecentLink>>>,
    seal: Box<dyn Fn() -> Result<Seal, Problem>>,
    has_loaded: Cell<bool>,
}

shared!(RecentLinks);

const SEALED_KEY: &str = "RecentLinksSealed";
/// Where they lie open: where Windows keeps no key.
const OPEN_KEY: &str = "RecentLinks";

impl RecentLinks {
    pub const LIMIT: usize = 30;

    fn new() -> RecentLinks { RecentLinks::with(Seal::current) }

    pub fn with(seal: impl Fn() -> Result<Seal, Problem> + 'static) -> RecentLinks {
        let links = RecentLinks { links: Signal::new(Arc::default()), seal: Box::new(seal), has_loaded: Cell::new(false) };
        links.load();
        links
    }

    pub fn links(&self) -> Arc<Vec<RecentLink>> { self.links.get() }

    /// Nothing is saved before this has worked. For a moment the key may not be there to read.
    fn load(&self) {
        if self.has_loaded.get() { return }
        let Ok(seal) = (self.seal)() else { return };
        self.has_loaded.set(true);
        let open = Settings::data(OPEN_KEY);
        let example = RecentLink {
            url: Magnet::example().url(), title: String::new(), position: 0.0, duration: 0.0, opened: Date::DISTANT_PAST, magnet: Some(Magnet::example()),
        };
        let sealed = Settings::data(SEALED_KEY).and_then(|data| seal.open(&data, SEALED_KEY));
        let mut links = self.links.peek().to_vec();
        // They may have lain open again for a while, and the newer ones are there then.
        for kept in [&open, &sealed] {
            for link in Saved::list(kept.as_deref(), &example, &["url", "magnet.hash"]).0 {
                if !links.iter().any(|one| one.url == link.url) { links.push(link) }
            }
        }
        links.truncate(RecentLinks::LIMIT);
        self.links.set(Arc::new(links));
        if open.is_some() && !seal.is_open() { self.store() }
    }

    /// Moves the link to the top, and says where it should start.
    pub fn open(&self, url: &Url) -> PlayerItem { self.open_at(url, None, Date::now()) }

    pub fn open_magnet(&self, magnet: Magnet) -> PlayerItem { self.open_at(&magnet.url(), Some(magnet), Date::now()) }

    fn open_at(&self, url: &Url, magnet: Option<Magnet>, now: Date) -> PlayerItem {
        self.load();
        let links = self.links.peek();
        let mut link = links.iter().find(|link| link.url == *url).cloned().unwrap_or_else(|| {
            let title = match &magnet {
                Some(magnet) => LinkParser::tidy(&magnet.title.clone().unwrap_or_else(|| tr!("Magnet link"))),
                None => LinkParser::title(url),
            };
            RecentLink { url: url.clone(), title, position: 0.0, duration: 0.0, opened: now, magnet: magnet.clone() }
        });
        link.opened = now;
        if let Some(mut magnet) = magnet {
            if let Some(earlier) = &link.magnet { magnet.add(earlier) }
            // The place belongs to the file it was kept for.
            if magnet.file != link.magnet.as_ref().and_then(|magnet| magnet.file) { (link.position, link.duration) = (0.0, 0.0) }
            link.magnet = Some(magnet);
        }
        let item = PlayerItem {
            start: Resume::start(link.position, link.duration), magnet: link.magnet.clone(), ..PlayerItem::new(url.clone(), link.title.clone())
        };
        let others = links.iter().filter(|link| link.url != *url).cloned();
        self.links.set(Arc::new([link].into_iter().chain(others).take(RecentLinks::LIMIT).collect()));
        self.store();
        item
    }

    /// The torrent's file that plays from now on.
    pub fn plays(&self, video: &TorrentFile, url: &Url) {
        self.change(url, |link| {
            link.title = video.title();
            if link.magnet.as_ref().and_then(|magnet| magnet.file) != Some(video.index) { (link.position, link.duration) = (0.0, 0.0) }
            if let Some(magnet) = &mut link.magnet { magnet.file = Some(video.index) }
        });
    }

    pub fn progress(&self, url: &Url, position: f64, duration: f64) {
        self.change(url, |link| (link.position, link.duration) = (position, duration));
    }

    pub fn remove(&self, url: &Url) {
        self.links.update(|links| Arc::make_mut(links).retain(|link| link.url != *url));
        self.store();
    }

    pub fn clear(&self) {
        self.links.set(Arc::default());
        self.store();
    }

    fn change(&self, url: &Url, change: impl FnOnce(&mut RecentLink)) {
        let Some(place) = self.links.peek_with(|links| links.iter().position(|link| link.url == *url)) else { return };
        self.links.update(|links| change(&mut Arc::make_mut(links)[place]));
        self.store();
    }

    fn store(&self) {
        if !self.has_loaded.get() { return }
        let Ok(seal) = (self.seal)() else { return };
        let Ok(data) = self.links.peek_with(|links| serde_json::to_vec(&**links)) else { return };
        let Ok(closed) = seal.close(&data, SEALED_KEY) else { return };
        Settings::set(if seal.is_open() { OPEN_KEY } else { SEALED_KEY }, closed);
        if !seal.is_open() { Settings::remove(OPEN_KEY) }
    }
}
