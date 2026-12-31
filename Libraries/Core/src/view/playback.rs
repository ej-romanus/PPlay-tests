//! What plays, and a link that is asked for again.

use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Playback<'a> {
    pub(super) source: String,
    pub(super) kind: Kind,
    /// For a link. What the add-on wants sent along is in `headers`.
    pub(super) url: Option<&'a Url>,
    pub(super) headers: Vec<(&'a str, &'a str)>,
    /// For a torrent.
    pub(super) torrent: Option<Torrent<'a>>,
    pub(super) name: Option<&'a str>,
    /// The episode's title, for a series.
    pub(super) episode_name: Option<&'a str>,
    pub(super) season: Option<u32>,
    pub(super) episode: Option<u32>,
    /// Where to start, in seconds. It moves along while the film plays.
    pub(super) start: f64,
    pub(super) subtitles: Vec<Subtitle<'a>>,
    /// Add-ons are still looking for more subtitles.
    pub(super) seeks_subtitles: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Torrent<'a> {
    pub(super) hash: String,
    /// The number of the file, or `null` for the largest video.
    pub(super) file: Option<u16>,
    pub(super) trackers: Vec<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Subtitle<'a> {
    pub(super) url: &'a Url,
    pub(super) language: &'a str,
    pub(super) label: Option<&'a str>,
    /// The add-on that found it. `null` if it came with the source.
    pub(super) addon: Option<&'a str>,
}

pub(super) fn playback(app: &App) -> Option<Playback<'_>> {
    let player = &app.player;
    let meta = player.meta_item.as_ref().and_then(|item| ready(&item.content));
    let kept = player.library_item.as_ref();
    Some(describe(app, player.selected.as_ref()?, meta, kept, &player.subtitles))
}

pub(super) fn describe<'a>(
    app: &'a App,
    selected: &'a player::Selected,
    meta: Option<&'a MetaItem>,
    kept: Option<&'a LibraryItem>,
    subtitles: &'a [ResourceLoadable<Vec<Subtitles>>],
) -> Playback<'a> {
    let request = selected.stream_request.as_ref();
    let stream = &selected.stream;
    let hints = &stream.behavior_hints;
    let video = request.map(|request| request.path.id.as_str());
    // The core asks for the title again, but the one on screen already has the names.
    let on_screen =
        chosen_title(app).filter(|it| Some(&it.request) == selected.meta_request.as_ref());
    let meta = meta.or_else(|| on_screen.and_then(|item| ready(&item.content)));
    let episode = meta.and_then(|meta| meta.videos.iter().find(|it| Some(it.id.as_str()) == video));
    let numbers = episode.and_then(|episode| episode.series_info.as_ref());

    let mut seen = HashSet::new();
    let seeks_subtitles =
        subtitles.iter().any(|list| matches!(list.content, None | Some(Loadable::Loading)));
    let found = subtitles.iter().flat_map(|list| {
        let addon = addon_at(&app.ctx, &list.request.base);
        let name = addon.map_or("", |addon| addon.manifest.name.as_str());
        ready(&list.content).into_iter().flatten().map(move |it| (it, Some(name)))
    });
    let subtitles = stream.subtitles.iter().map(|it| (it, None)).chain(found);
    let subtitles = subtitles.filter(|(it, _): &(&Subtitles, _)| seen.insert(&it.url));
    let subtitles = subtitles.map(|(it, addon)| Subtitle {
        url: &it.url,
        language: &it.lang,
        label: it.label.as_deref(),
        addon,
    });

    let headers = hints.proxy_headers.iter().flat_map(|headers| &headers.request);
    let mut headers: Vec<_> =
        headers.map(|(name, value)| (name.as_str(), value.as_str())).collect();
    headers.sort_unstable();

    Playback {
        source: request.map(|it| source_id(&it.base, stream)).unwrap_or_default(),
        kind: kind(stream),
        url: match &stream.source {
            StreamSource::Url { url } => Some(url),
            _ => None,
        },
        headers,
        torrent: match &stream.source {
            StreamSource::Torrent { info_hash, file_idx, announce, .. } => Some(Torrent {
                hash: hex(info_hash),
                file: *file_idx,
                trackers: announce.iter().filter_map(|it| tracker(it)).collect(),
            }),
            _ => None,
        },
        name: meta.map(|meta| meta.preview.name.as_str()).or(kept.map(|kept| kept.name.as_str())),
        episode_name: episode.map(|it| it.title.as_str()).filter(|title| !title.is_empty()),
        season: numbers.map(|it| it.season),
        episode: numbers.map(|it| it.episode),
        start: kept
            .filter(|kept| kept.state.video_id.as_deref() == video && !in_credits(kept))
            .map_or(0.0, |kept| kept.state.time_offset as f64 / 1000.0),
        subtitles: subtitles.collect(),
        seeks_subtitles,
    }
}

/// Everything that is needed to keep a source on the device and play it from there.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Resolved<'a> {
    #[serde(flatten)]
    pub(super) playback: Playback<'a>,
    pub(super) file: Option<&'a str>,
    pub(super) size: Option<u64>,
    /// Where the add-ons answer with more subtitles for it.
    pub(super) more_subtitles: Vec<String>,
    /// For the command `PlaySaved`.
    pub(super) saved: String,
}

/// Add-ons can say anything. No film has a million gigabytes, and the app adds sizes up in 64 bits, where too much would stop it.
pub(super) fn size(stream: &Stream) -> Option<u64> {
    stream.behavior_hints.video_size.filter(|size| *size < 1 << 50)
}

pub(crate) fn write_resolved(app: &App, found: Option<&(String, player::Selected)>) -> Vec<u8> {
    json(&found.map(|(_, selected)| Resolved {
        playback: describe(app, selected, None, None, &[]),
        file: selected.stream.behavior_hints.filename.as_deref(),
        size: size(&selected.stream),
        more_subtitles: selected.subtitles_path.iter().flat_map(|path| ask(app, path)).collect(),
        saved: serde_json::to_string(selected).unwrap_or_default(),
    }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Renewed<'a> {
    /// As it was called when it began to play.
    pub(super) source: &'a str,
    /// `ready` with the same file at an address of now, or `empty` if there is none.
    pub(super) state: State,
    pub(super) playback: Option<Playback<'a>>,
}

pub(crate) fn write_renewed(app: &App, renewed: Option<&core::Renewed>) -> Vec<u8> {
    json(&renewed.map(|core::Renewed { source, answer }| Renewed {
        source,
        state: match answer {
            None => State::Loading,
            Some(None) => State::Empty,
            Some(Some(_)) => State::Ready,
        },
        playback:
            answer.iter().flatten().map(|selected| describe(app, selected, None, None, &[])).next(),
    }))
}

/// The file of an earlier stream among newer ones, whose links can all have changed.
pub(crate) fn same_file(streams: Vec<Stream>, old: &Stream) -> Option<Stream> {
    let links = || streams.iter().filter(|stream| kind(stream) == Kind::Link);
    let name = |stream: &Stream| match &stream.source {
        StreamSource::Url { url } => url.path_segments()?.next_back().map(str::to_owned),
        _ => None,
    };
    let size = old.behavior_hints.video_size;
    let fits = |stream: &&Stream| {
        let found = stream.behavior_hints.video_size;
        found == size || found.is_none() || size.is_none()
    };
    let file = old.behavior_hints.filename.as_deref();
    let old_hashes = hashes(old);
    let mut alike = links().filter(fits).filter(|stream| {
        file.is_some_and(|file| stream.behavior_hints.filename.as_deref() == Some(file))
            || !old_hashes.is_empty() && hashes(stream) == old_hashes && name(stream) == name(old)
    });
    // It can be there in several qualities of service, or from several people.
    let is_called = |stream: &&Stream| stream.name == old.name;
    let found = links()
        .find(|stream| stream.source == old.source)
        .or_else(|| alike.clone().find(is_called))
        .or_else(|| alike.next())
        .or_else(|| {
            // Without the name of a file only the words are left, and those have to say enough.
            let told = file.is_none() && old.description.is_some();
            let mut alike = links()
                .filter(fits)
                .filter(is_called)
                .filter(|it| told && it.description == old.description);
            let only = alike.next();
            only.filter(|_| alike.next().is_none())
        });
    found.cloned()
}

pub(super) fn ask<'a>(app: &'a App, path: &'a ResourcePath) -> impl Iterator<Item = String> + 'a {
    let addons = app.ctx.profile.addons.iter();
    let addons = addons.filter(|addon| addon.manifest.is_resource_supported(path));
    addons.filter(|addon| can_be_asked(&addon.transport_url)).filter_map(|addon| {
        let mut url = addon.transport_url.clone();
        let file = format!("{}.json", path.id);
        url.path_segments_mut().ok()?.pop().extend([&path.resource, &path.r#type, &file]);
        Some(url.into())
    })
}

/// Whoever stopped there has seen it, and starts again from the beginning.
pub(super) fn in_credits(kept: &LibraryItem) -> bool {
    kept.state.time_offset as f64 > kept.state.duration as f64 * CREDITS_THRESHOLD_COEF
}

/// Add-ons mark trackers with "tracker:", next to other hints such as "dht:".
pub(super) fn tracker(source: &str) -> Option<&str> {
    match source.strip_prefix("tracker:") {
        Some(tracker) => Some(tracker),
        None => source.contains("://").then_some(source),
    }
}
