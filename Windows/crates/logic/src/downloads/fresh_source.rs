//! Asks the add-on that a download came from once more.

use crate::anime::ending_of;
use crate::core::{LoadState, Source, SourceGroup, SourceKind, Sources, Url, address};
use crate::player::Screen;
use crate::shell::TitleRef;
use crate::title::{SourceAim, SourceChooser, SourceTaste, WantedFile};
use rustc_hash::FxHashSet;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Asks the add-on that a download came from once more, for when its link ran out or never was a film. What was kept for the
/// core says which add-on that is and what it was asked, so nobody has to have the title open.
pub struct FreshSource {
    /// Where the add-on answers.
    pub address: Url,
    stream: Stream,
    saved: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FoundSource {
    pub url: Url,
    pub headers: BTreeMap<String, String>,
    pub file: Option<String>,
    pub size: Option<i64>,
    /// For the core, if it is another source than before.
    pub saved: Option<String>,
    /// "1080p", if it is another one.
    pub summary: Option<String>,
}

/// As add-ons write it, and as the core does.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Stream {
    url: Option<String>,
    name: Option<String>,
    description: Option<String>,
    title: Option<String>,
    behavior_hints: Option<Hints>,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Hints { filename: Option<String>, video_size: Option<i64>, proxy_headers: Option<Headers> }

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
struct Headers { request: Option<BTreeMap<String, String>> }

impl Stream {
    fn words(&self) -> Option<&str> { self.description.as_deref().or(self.title.as_deref()) }
    fn file(&self) -> Option<&str> { self.behavior_hints.as_ref()?.filename.as_deref() }
    fn size(&self) -> Option<i64> { self.behavior_hints.as_ref()?.video_size }

    /// The same file, though its link can be another.
    fn is_same(&self, other: &Stream) -> bool {
        if let (Some(mine), Some(its)) = (self.file(), other.file()) {
            return mine == its && (self.size().is_none() || other.size().is_none() || self.size() == other.size()) && self.name == other.name;
        }
        self.name == other.name && self.words() == other.words() && (self.name.is_some() || self.words().is_some())
    }

    /// One that can be fetched as a file.
    fn link(&self) -> Option<Url> { address(self.url.as_deref()?).filter(|url| matches!(url.scheme(), "http" | "https") && !is_playlist(url)) }
}

/// A list of pieces instead of one file.
pub(super) fn is_playlist(url: &Url) -> bool { ["m3u8", "mpd"].iter().any(|one| url_ending(url).eq_ignore_ascii_case(one)) }

/// "mkv" of an address. Empty if it has none.
pub(super) fn url_ending(url: &Url) -> &str { url.path_segments().and_then(|mut parts| parts.next_back()).map_or("", ending_of) }

impl FreshSource {
    /// `None` for what says too little to ask again.
    pub fn new(saved: &str) -> Option<FreshSource> {
        let saved: Map<String, Value> = serde_json::from_str(saved).ok()?;
        let stream = Stream::deserialize(saved.get("stream")?).ok()?;
        let request = saved.get("streamRequest")?;
        let (base, path) = (request.get("base")?.as_str()?, request.get("path")?);
        let (r#type, id) = (path.get("type")?.as_str()?, path.get("id")?.as_str()?);
        let mut address = address(base).filter(|base| matches!(base.scheme(), "http" | "https"))?;
        let place = format!("{}/stream/{}/{}.json", address.path().strip_suffix("/manifest.json")?, encoded(r#type, b"-._~:"), encoded(id, b"-._~:"));
        address.set_path(&place);
        Some(FreshSource { address, stream, saved })
    }

    /// The same source with a link that wasn't tried, or else another one.
    /// - `may_change`: the viewer didn't pick this source by hand, so another will do.
    /// - `title`: what it should be, so that a file of another series isn't taken for it.
    pub fn choose(&self, answer: &[u8], tried: &FxHashSet<Url>, may_change: bool, title: Option<&TitleRef>, cap: Option<i64>, screen: &Screen) -> Option<FoundSource> {
        let answer: Value = serde_json::from_slice(answer).ok()?;
        let streams: Vec<(&Value, Stream, Url)> = answer.get("streams")?.as_array()?.iter().filter_map(|raw| {
            let stream = Stream::deserialize(raw).ok()?;
            let link = stream.link()?;
            Some((raw, stream, link))
        }).collect();
        if let Some((_, same, link)) = streams.iter().find(|(_, stream, link)| !tried.contains(link) && stream.is_same(&self.stream)) { return Some(found(same, link)) }
        if !may_change { return None }
        let items: Vec<Source> = streams.iter().enumerate().map(|(place, (_, stream, link))| Source {
            id: place.to_string(), kind: SourceKind::Link, name: stream.name.clone(), description: stream.words().map(str::to_owned),
            file: stream.file().map(str::to_owned), size: stream.size(), hashes: hashes(link), page: None,
        }).collect();
        // What was tried still tells the others apart.
        let used = streams.iter().enumerate().filter(|(_, (_, _, link))| tried.contains(link)).map(|(place, _)| place.to_string()).collect();
        let sources = Sources { groups: vec![SourceGroup { state: LoadState::Ready, items, ..SourceGroup::default() }], ..Sources::default() };
        let film = title.map(|title| WantedFile::of(title, title.video.as_deref(), None));
        let taste = SourceTaste { film, is_kept: true, cap, ..SourceTaste::new(SourceAim::Compatibility) };
        let ranked = SourceChooser::ranked(&sources, screen, &taste, &used);
        let best = ranked.iter().find(|choice| SourceChooser::is_easy(choice))?;
        let (raw, stream, link) = streams.get(best.id().parse::<usize>().ok()?)?;
        let mut saved = self.saved.clone();
        saved.insert("stream".into(), (*raw).clone());
        Some(FoundSource { saved: serde_json::to_string(&saved).ok(), summary: Some(best.facts.described.clone()), size: best.facts.size, ..found(stream, link) })
    }
}

/// The torrents that a link says it is from, as the core reads them.
fn hashes(link: &Url) -> Vec<String> {
    link.path().split(|letter: char| !letter.is_ascii_alphanumeric()).filter(|part| part.len() == 40 && part.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_lowercase).collect()
}

fn found(stream: &Stream, link: &Url) -> FoundSource {
    let headers = stream.behavior_hints.as_ref().and_then(|hints| hints.proxy_headers.as_ref()).and_then(|headers| headers.request.clone()).unwrap_or_default();
    FoundSource { url: link.clone(), headers, file: stream.file().map(str::to_owned), size: stream.size(), saved: None, summary: None }
}

/// Letters, digits and these stay as they are.
pub(super) fn encoded(text: &str, plain: &[u8]) -> String {
    let mut encoded = String::with_capacity(text.len() + 8);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || plain.contains(&byte) { encoded.push(byte as char) } else { encoded.push_str(&format!("%{byte:02X}")) }
    }
    encoded
}
