//! What is played.

use crate::core::{Playback, PlaybackSubtitle, SourceKind, Url};
use crate::player::LinkParser;
use crate::player::tracks::{TrackLabel, TrackMarks};
use crate::torrents::Magnet;
use std::collections::BTreeMap;

/// What the player needs to begin.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerItem {
    pub url: Url,
    pub title: String,
    /// The title says more than the name of the torrent's file would.
    pub keeps_title: bool,
    pub headers: BTreeMap<String, String>,
    pub subtitles: Vec<PlayerSubtitle>,
    pub start: f64,
    /// For a film that comes from a torrent. `url` then only names it, and the player asks the engine for the real address.
    pub magnet: Option<Magnet>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerSubtitle {
    pub url: Url,
    pub title: String,
    pub language: String,
    /// The add-on that found it. `None` if it came with the source or is a file of the viewer's.
    pub addon: Option<String>,
}

impl PlayerItem {
    pub fn new(url: Url, title: impl Into<String>) -> PlayerItem {
        PlayerItem { url, title: title.into(), keeps_title: false, headers: BTreeMap::new(), subtitles: Vec::new(), start: 0.0, magnet: None }
    }

    /// Another video of the same torrent is another film.
    pub fn id(&self) -> String { format!("{} {}", self.url, self.magnet.as_ref().and_then(|magnet| magnet.file).unwrap_or(-1)) }

    /// `None` for a source that PPlay can't play.
    pub fn of(playback: &Playback) -> Option<PlayerItem> {
        let title = playback.title();
        let mut item = match playback.kind {
            SourceKind::Link => {
                let url = playback.url.clone()?;
                let named = title.clone().unwrap_or_else(|| LinkParser::title(&url));
                PlayerItem::new(url, named)
            }
            SourceKind::Torrent => {
                let torrent = playback.torrent.as_ref()?;
                let mut magnet = Magnet::read(&torrent.hash).ok()?;
                magnet.title = title.clone();
                magnet.trackers = torrent.trackers.clone();
                magnet.file = torrent.file;
                PlayerItem { magnet: Some(magnet.clone()), ..PlayerItem::new(magnet.url(), title.clone().unwrap_or_default()) }
            }
            SourceKind::Page | SourceKind::Unsupported => return None,
        };
        item.keeps_title = title.is_some();
        item.headers = playback
            .headers
            .iter()
            .filter_map(|pair| match pair.as_slice() {
                [name, value] => Some((name.clone(), value.clone())),
                _ => None,
            })
            .collect();
        // What add-ons find comes in later, so it is always added in the same way.
        item.subtitles = playback.subtitles.iter().filter(|one| one.addon.is_none()).filter_map(PlayerSubtitle::of).collect();
        item.start = playback.start;
        Some(item)
    }
}

impl PlayerSubtitle {
    pub fn label(&self) -> TrackLabel {
        TrackLabel::marked(&self.language, &self.title, TrackMarks { is_added: true, addon: self.addon.clone(), ..TrackMarks::default() })
    }

    pub fn of(subtitle: &PlaybackSubtitle) -> Option<PlayerSubtitle> {
        Some(PlayerSubtitle {
            url: subtitle.url.clone()?,
            title: subtitle.label.clone().unwrap_or_default(),
            language: subtitle.language.clone(),
            addon: subtitle.addon.clone(),
        })
    }
}
