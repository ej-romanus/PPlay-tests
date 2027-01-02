//! Watching a series from the device: the next episodes come by themselves, and those that were watched go.

use super::fresh_source::encoded;
use super::{Download, DownloadOrigin, FreshSource};
use crate::core::{Episode, Url, address};
use pplay_base::tr;
use serde_json::{Map, Value, json};

impl Download {
    /// The same add-on has to be asked for another episode. Its link is still unknown, which `Downloads` finds out by itself.
    ///
    /// `None` for a torrent, and for what says too little to ask again.
    pub fn next(&self, episode: &Episode) -> Option<Download> {
        let last = self.title.video.as_deref().filter(|_| self.title.is_series() && self.origin.magnet.is_none())?;
        let mut saved: Map<String, Value> = serde_json::from_str(&self.origin.saved).ok()?;
        if !ask(&episode.id, "streamRequest", &mut saved) { return None }
        ask(&episode.id, "subtitlesPath", &mut saved);
        // Nothing is known of the file. The best one is chosen from the add-on's answer.
        saved.insert("stream".into(), json!({}));
        let text = serde_json::to_string(&saved).ok().filter(|text| FreshSource::new(text).is_some())?;
        let (mut title, mut about) = (self.title.clone(), self.about.clone());
        title.video = Some(episode.id.clone());
        (about.detail, about.source) = (Some(episode.covered().label()), self.origin.addon.as_ref().map(|addon| tr!("From %@", addon)));
        let subtitles: Vec<Url> = self.origin.subtitles_from.iter().flatten().filter_map(|from| Download::address(from, last, &episode.id)).collect();
        let origin = DownloadOrigin {
            saved: text, asks_subtitles: subtitles.clone(), is_picked: Some(false), addon: self.origin.addon.clone(), subtitles_from: Some(subtitles),
            came_by_itself: Some(true), ..DownloadOrigin::default()
        };
        Some(Download { countries: self.countries.clone(), genres: self.genres.clone(), ..Download::new(title, about, origin) })
    }

    /// An add-on's address for another episode. The id is its last part.
    pub fn address(from: &Url, last: &str, next: &str) -> Option<Url> {
        let text = from.as_str();
        let small = text.to_ascii_lowercase();
        for plain in [&b"-._~"[..], b"-._~:"] {
            let old = format!("/{}.json", encoded(last, plain));
            let Some(place) = small.rfind(&old.to_ascii_lowercase()) else { continue };
            return address(&format!("{}/{}.json{}", &text[..place], encoded(next, plain), &text[place + old.len()..]));
        }
        None
    }
}

/// The core writes both the request and the path that way.
fn ask(video: &str, part: &str, saved: &mut Map<String, Value>) -> bool {
    let Some(asked) = saved.get_mut(part).and_then(Value::as_object_mut) else { return false };
    let place = if asked.get("path").is_some_and(Value::is_object) { asked.get_mut("path").and_then(Value::as_object_mut) } else { Some(asked) };
    if let Some(place) = place { place.insert("id".into(), video.into()); }
    true
}
