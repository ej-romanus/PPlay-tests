//! Links that somebody typed, or that came from another app.

use std::path::PathBuf;

use pplay_logic::open::{FilmFile, RecentLinks};
use pplay_logic::player::{LinkParser, PlayerItem, Resume};
use pplay_logic::torrents::Magnet;

use crate::prelude::*;

/// What to play for a link that was typed in or came from another app. `None` for one that can't be opened.
pub fn item_for(link: &str) -> Option<PlayerItem> {
    let recents = RecentLinks::shared();
    if let Ok(magnet) = Magnet::read(link) { return Some(recents.open_magnet(magnet)) }
    LinkParser::url(link).map(|url| recents.open(&url))
}

/// Opens a local video file off-thread, including subtitles that lie beside it, and remembers where the viewer stopped.
pub fn play_file(path: PathBuf) {
    spawn(async move {
        let start = Url::from_file_path(&path).ok().and_then(|url| {
            RecentLinks::shared().links().iter().find(|one| one.url == url).map(|one| Resume::start(one.position, one.duration))
        }).unwrap_or(0.0);
        let Some(item) = blocking(move || FilmFile::item(&path, start)).await else { return };
        let _ = RecentLinks::shared().open(&item.url);
        Stage::shared().play_item_from(item);
    });
}

pub trait PlaysLinks {
    /// Plays one of the links, and keeps the place in it.
    fn play_item_from(&'static self, item: PlayerItem);
    /// Plays a web address or a magnet link that somebody typed. False when nothing can be played from it, so that it stays where it stands.
    fn play_link(&'static self, text: &str) -> bool;
}

impl PlaysLinks for Stage {
    fn play_item_from(&'static self, item: PlayerItem) {
        let (recents, url, place) = (RecentLinks::shared(), item.url.clone(), item.url.clone());
        self.play_item(item, Rc::new(move |video| recents.plays(video, &url)), Rc::new(move |position, duration| recents.progress(&place, position, duration)));
    }
    fn play_link(&'static self, text: &str) -> bool { item_for(text).map(|item| self.play_item_from(item)).is_some() }
}
