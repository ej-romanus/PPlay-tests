//! Where a title can be played from.

use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Sources<'a> {
    /// The film or episode these are for.
    pub(super) video: &'a str,
    pub(super) groups: Vec<Group<'a>>,
    /// The source the viewer used before, or its match for the next episode.
    pub(super) last: Option<String>,
    /// Whether there is such a source isn't known yet.
    pub(super) last_waits: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Group<'a> {
    /// The add-on's address, which tells apart two copies of the same add-on.
    pub(super) id: &'a Url,
    pub(super) addon: &'a str,
    pub(super) state: State,
    pub(super) problem: Option<String>,
    pub(super) items: Vec<Source<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Source<'a> {
    pub(super) id: String,
    pub(super) kind: Kind,
    pub(super) name: Option<&'a str>,
    pub(super) description: Option<&'a str>,
    pub(super) file: Option<&'a str>,
    pub(super) size: Option<u64>,
    /// The torrents it is from, as far as it says.
    pub(super) hashes: Vec<String>,
    /// The page to open, for a source that plays elsewhere.
    pub(super) page: Option<Url>,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Kind {
    Link,
    Torrent,
    /// Opens in another app or in the browser.
    Page,
    /// Needs a server PPlay doesn't have, such as an archive.
    Unsupported,
}

pub(crate) fn kind(stream: &Stream) -> Kind {
    match &stream.source {
        StreamSource::Url { url } if matches!(url.scheme(), "http" | "https" | "rtmp" | "rtsp") => {
            Kind::Link
        }
        StreamSource::Torrent { .. } => Kind::Torrent,
        StreamSource::YouTube { .. } | StreamSource::PlayerFrame { .. } => Kind::Page,
        StreamSource::External { external_url: Some(_), .. } => Kind::Page,
        _ => Kind::Unsupported,
    }
}

pub(super) fn page(stream: &Stream) -> Option<Url> {
    match &stream.source {
        StreamSource::YouTube { yt_id } => {
            Url::parse_with_params("https://www.youtube.com/watch", [("v", yt_id)]).ok()
        }
        StreamSource::PlayerFrame { player_frame_url } => Some(player_frame_url.clone()),
        StreamSource::External { external_url, .. } => external_url.clone(),
        _ => None,
    }
}

/// The hash of a torrent, or the ones in a link: a service that fetched a torrent mostly has its hash in the path. Nothing
/// else of a link is told, because it can hold a key.
pub(super) fn hashes(stream: &Stream) -> Vec<String> {
    match &stream.source {
        StreamSource::Torrent { info_hash, .. } => vec![hex(info_hash)],
        StreamSource::Url { url } => {
            let group = stream.behavior_hints.binge_group.as_deref().unwrap_or_default();
            let words = [url.path(), group].into_iter();
            let words = words.flat_map(|text| text.split(|one: char| !one.is_ascii_alphanumeric()));
            let mut found: Vec<_> = words
                .filter(|word| {
                    word.len() == 40 && word.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
                .map(str::to_ascii_lowercase)
                .collect();
            found.dedup();
            found
        }
        _ => Vec::new(),
    }
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The same for the same source, however often the lists are loaded again.
pub(super) fn source_id(addon: &Url, stream: &Stream) -> String {
    fingerprint(|out| {
        out.text(addon.as_str());
        let _ = serde_json::to_writer(&mut *out, &stream.source);
        out.text(stream.name.as_deref().unwrap_or_default());
        out.text(stream.description.as_deref().unwrap_or_default());
    })
}

/// Sources that come with the title itself, if it has any, or else the add-ons' answers.
pub(super) fn source_lists(app: &App) -> &[ResourceLoadable<Vec<Stream>>] {
    match app.title.meta_streams.as_slice() {
        [] => &app.title.streams,
        own => own,
    }
}

/// The source with this id and the request that brought it.
pub(crate) fn find_source<'a>(app: &'a App, id: &str) -> Option<(&'a ResourceRequest, &'a Stream)> {
    source_lists(app).iter().find_map(|list| {
        let mut streams = ready(&list.content)?.iter();
        let stream = streams.find(|stream| source_id(&list.request.base, stream) == id)?;
        Some((&list.request, stream))
    })
}

pub(super) fn sources(app: &App) -> Option<Sources<'_>> {
    let video = &app.title.selected.as_ref()?.stream_path.as_ref()?.id;
    // Stremio's own "Local Files" add-on lives on the server that PPlay doesn't have, so it would fail
    // under every title.
    let reachable = source_lists(app).iter().filter(|list| {
        list.request.base.origin() != STREAMING_SERVER_URL.origin()
            || ready(&list.content).is_some()
    });
    let groups = reachable.map(|list| {
        let base = &list.request.base;
        let (state, problem) = state(&list.content);
        let streams = ready(&list.content).map(Vec::as_slice).unwrap_or_default();
        // An add-on can list a source twice. The screen needs every id to be different.
        let mut seen = HashSet::new();
        let items = streams.iter().filter_map(|stream| {
            let id = source_id(base, stream);
            seen.insert(id.clone()).then(|| Source {
                id,
                kind: kind(stream),
                name: stream.name.as_deref(),
                description: stream.description.as_deref(),
                file: stream.behavior_hints.filename.as_deref(),
                size: size(stream),
                hashes: hashes(stream),
                page: page(stream),
            })
        });
        Group {
            id: base,
            addon: addon_at(&app.ctx, base).map_or("", |addon| &addon.manifest.name),
            state,
            problem,
            items: items.collect(),
        }
    });
    let last = app.title.last_used_stream.as_ref().and_then(|last| {
        let stream = ready(&last.content)?.as_ref()?;
        Some(source_id(&last.request.base, stream))
    });
    let last_waits = match &app.title.last_used_stream {
        Some(last) => matches!(last.content, Some(Loadable::Loading)),
        None => chosen_title(app).is_some_and(|item| state(&item.content).0 == State::Loading),
    };
    Some(Sources { video, groups: groups.collect(), last, last_waits })
}
