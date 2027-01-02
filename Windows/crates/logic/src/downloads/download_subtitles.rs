//! Fetches the subtitles that belong to a download: those that its source named, and those of the add-ons.

use super::fresh_source::url_ending;
use super::{Download, DownloadFolder, DownloadId, DownloadOrigin, KeptSubtitles, OfferedSubtitles};
use crate::core::{Url, address};
use crate::platform::Later;
use pplay_base::blocking;
use pplay_base::net::{self, Ask, Bytes, Cache};
use serde::Deserialize;
use std::rc::Rc;

/// Asks for something small and keeps nothing of it. The usual way keeps answers with their addresses, and those of add-ons can have the viewer's
/// keys in them.
pub type Unkept = Rc<dyn Fn(Url) -> Later<Option<Bytes>>>;

const MOST: usize = 10_000_000;

/// An add-on's answer, or a file with subtitles. `None` for anything else, and for what is too large to be either.
pub async fn words_at(url: Url) -> Option<Bytes> {
    let answer = net::fetch(Ask::get(url).cache(Cache::Ignore).most(MOST)).await.ok()?;
    (answer.status == 200 && answer.body.len() < MOST).then_some(answer.body)
}

pub struct DownloadSubtitles { pub folder: DownloadFolder, pub ask: Unkept }

#[derive(Default)]
pub struct FoundSubtitleFiles {
    pub kept: Vec<KeptSubtitles>,
    /// What didn't come in. It is asked for again at the next start.
    pub missed: Vec<OfferedSubtitles>,
    pub unanswered: Vec<Url>,
}

impl DownloadSubtitles {
    /// `None` if the download is gone by the time they are here.
    pub async fn fetch(&self, id: DownloadId, origin: &DownloadOrigin, is_wanted: impl Fn() -> bool) -> Option<FoundSubtitleFiles> {
        let (mut result, mut more) = (FoundSubtitleFiles::default(), vec![]);
        for from in &origin.asks_subtitles {
            match (self.ask)(from.clone()).await.and_then(|data| serde_json::from_slice::<SubtitleAnswer>(&data).ok()) {
                Some(answer) => more.extend(answer.offered()),
                None => result.unanswered.push(from.clone()),
            }
        }
        for offer in Download::wanted(&origin.offered, more) {
            let Some(data) = (self.ask)(offer.url.clone()).await.filter(|data| !data.is_empty()) else { result.missed.push(offer); continue };
            let ending = url_ending(&offer.url).to_lowercase();
            let ending = if ["srt", "vtt", "ass", "ssa"].contains(&ending.as_str()) { &ending } else { "srt" };
            let name = format!("{id}-{}.{ending}", &DownloadId::new().to_string()[..8]);
            if !is_wanted() { return None }
            let file = self.folder.file(&name);
            if !blocking(move || std::fs::write(file, data).is_ok()).await { return None }
            result.kept.push(KeptSubtitles { file: name, title: offer.title, language: offer.language });
        }
        Some(result)
    }
}

/// What an add-on answers when it is asked for subtitles.
#[derive(Deserialize)]
pub struct SubtitleAnswer { subtitles: Vec<Entry> }

#[derive(Deserialize)]
struct Entry { url: String, lang: String, label: Option<String> }

impl SubtitleAnswer {
    pub fn offered(self) -> impl Iterator<Item = OfferedSubtitles> {
        self.subtitles.into_iter().filter_map(|entry| {
            Some(OfferedSubtitles { url: address(&entry.url)?, title: entry.label.unwrap_or_default(), language: entry.lang })
        })
    }
}
