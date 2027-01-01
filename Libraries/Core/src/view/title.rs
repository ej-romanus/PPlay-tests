//! One title with everything about it, and a little about a few others.

use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Title<'a> {
    pub(super) id: &'a str,
    pub(super) r#type: &'a str,
    pub(super) state: State,
    pub(super) problem: Option<String>,
    /// No add-on that comes before the one that `details` are from still has to answer, so they stay.
    pub(super) settled: bool,
    /// Known once `state` is `ready`.
    pub(super) details: Option<Details<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Details<'a> {
    pub(super) name: &'a str,
    pub(super) poster: Option<&'a Url>,
    pub(super) shape: &'a PosterShape,
    pub(super) background: Option<&'a Url>,
    pub(super) logo: Option<&'a Url>,
    pub(super) description: Option<&'a str>,
    pub(super) release: Option<&'a str>,
    /// When it came out or will.
    pub(super) released: Option<i64>,
    pub(super) runtime: Option<&'a str>,
    pub(super) rating: Option<&'a str>,
    pub(super) genres: Vec<&'a str>,
    pub(super) cast: Vec<&'a str>,
    pub(super) directors: Vec<&'a str>,
    /// Where it was made, in English and the main country first. Empty if no add-on says it.
    pub(super) countries: Vec<String>,
    pub(super) in_library: bool,
    pub(super) watched: bool,
    /// The film or episode the viewer was last at, and how far into it, from 0 to 1.
    pub(super) last_video: Option<&'a str>,
    pub(super) progress: f64,
    /// What is left of it, in seconds, once its length is known.
    pub(super) left: Option<f64>,
    /// What its sources are asked for when there is no episode to choose.
    pub(super) default_video: Option<&'a str>,
    /// A page with its trailer.
    pub(super) trailer: Option<Url>,
    pub(super) videos: Vec<Episode<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Episode<'a> {
    pub(super) id: &'a str,
    pub(super) title: &'a str,
    pub(super) season: Option<u32>,
    pub(super) episode: Option<u32>,
    /// In seconds since 1970.
    pub(super) released: Option<i64>,
    pub(super) overview: Option<&'a str>,
    pub(super) thumbnail: Option<&'a str>,
    pub(super) watched: bool,
    pub(super) upcoming: bool,
}

/// Several add-ons can describe a title. The first that answered wins, in the viewer's order.
pub(crate) fn chosen_title(app: &App) -> Option<&ResourceLoadable<MetaItem>> {
    chosen(&app.title.meta_items)
}

pub(super) fn chosen(found: &[ResourceLoadable<MetaItem>]) -> Option<&ResourceLoadable<MetaItem>> {
    found
        .iter()
        .find(|item| ready(&item.content).is_some())
        .or_else(|| found.iter().find(|item| !matches!(item.content, Some(Loadable::Err(_)))))
        .or_else(|| found.first())
}

pub(super) fn title<'a>(app: &'a App, health: &Health) -> Option<Title<'a>> {
    let path = &app.title.selected.as_ref()?.meta_path;
    Some(shown_title(app, health, &path.r#type, &path.id, &app.title.meta_items))
}

/// Written like the open title, but nothing is known of what was watched in it.
pub(super) fn following<'a>(app: &'a App, health: &Health) -> Option<Title<'a>> {
    let title = app.following.titles.first()?;
    let asked = &title.asked;
    Some(shown_title(app, health, &asked.r#type, &asked.id, &title.answers))
}

pub(super) fn shown_title<'a>(
    app: &'a App,
    health: &Health,
    r#type: &'a str,
    id: &'a str,
    found: &'a [ResourceLoadable<MetaItem>],
) -> Title<'a> {
    let chosen = chosen(found);
    let (state, problem) = match chosen {
        Some(item) => state(&item.content),
        // No add-on knows this type of title.
        None => (State::Empty, None),
    };
    Title {
        id,
        r#type,
        state,
        problem,
        settled: found
            .iter()
            .take_while(|item| ready(&item.content).is_none())
            .all(|item| self::state(&item.content).0 != State::Loading),
        details: chosen
            .and_then(|item| ready(&item.content))
            .map(|item| details(app, health, item)),
    }
}

pub(super) fn details<'a>(app: &'a App, health: &Health, item: &'a MetaItem) -> Details<'a> {
    let about = &item.preview;
    let kept = app.ctx.library.items.get(&about.id);
    let now = Utc::now();
    let videos = item.videos.iter().map(|video| Episode {
        id: &video.id,
        title: &video.title,
        season: video.series_info.as_ref().map(|it| it.season),
        episode: video.series_info.as_ref().map(|it| it.episode),
        released: video.released.map(|released| released.timestamp()),
        overview: video.overview.as_deref(),
        thumbnail: video.thumbnail.as_deref(),
        watched: app.title.watched.as_ref().is_some_and(|it| it.get_video(&video.id)),
        upcoming: about.behavior_hints.has_scheduled_videos
            && video.released.is_some_and(|released| released > now),
    });
    Details {
        name: &about.name,
        poster: about.poster.as_ref(),
        shape: &about.poster_shape,
        background: about.background.as_ref(),
        logo: about.logo.as_ref(),
        description: about.description.as_deref(),
        release: about.release_info.as_deref(),
        released: about.released.map(|released| released.timestamp()),
        runtime: about.runtime.as_deref(),
        rating: linked(about, IMDB_LINK_CATEGORY).first().copied(),
        genres: linked(about, GENRES_LINK_CATEGORY),
        cast: linked(about, "Cast"),
        directors: linked(about, "Directors"),
        countries: health.origins.of(&about.id),
        in_library: kept.is_some_and(|kept| !kept.removed),
        watched: kept.is_some_and(LibraryItem::watched),
        last_video: kept.and_then(|kept| kept.state.video_id.as_deref()),
        progress: kept
            .filter(|kept| kept.state.time_offset != NOT_STARTED)
            .map_or(0.0, |kept| (kept.progress() / 100.0).clamp(0.0, 1.0)),
        left: kept.and_then(left),
        default_video: about
            .behavior_hints
            .default_video_id
            .as_deref()
            .or(item.videos.is_empty().then_some(about.id.as_str())),
        trailer: about.trailer_streams.iter().find_map(page),
        videos: videos.collect(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct About<'a> {
    /// As it was asked for, which an add-on can answer with another one.
    pub(super) id: &'a str,
    pub(super) r#type: &'a str,
    pub(super) state: State,
    // Known once `state` is `ready`.
    pub(super) name: Option<&'a str>,
    pub(super) poster: Option<&'a Url>,
    pub(super) background: Option<&'a Url>,
    pub(super) logo: Option<&'a Url>,
    pub(super) description: Option<&'a str>,
    pub(super) release: Option<&'a str>,
    pub(super) runtime: Option<&'a str>,
    pub(super) rating: Option<&'a str>,
    pub(super) genres: Vec<&'a str>,
    /// How many a series has, without the specials.
    pub(super) seasons: Option<usize>,
    pub(super) in_library: bool,
    /// The episode that was asked for with it.
    pub(super) video: Option<AboutVideo<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AboutVideo<'a> {
    pub(super) id: &'a str,
    pub(super) title: &'a str,
    pub(super) season: Option<u32>,
    pub(super) episode: Option<u32>,
    pub(super) thumbnail: Option<&'a str>,
}

/// In the order they were asked for.
pub(super) fn about(app: &App) -> Vec<About<'_>> {
    app.about.titles.iter().map(|title| about_title(app, title)).collect()
}

pub(super) fn about_title<'a>(app: &'a App, title: &'a AboutTitle) -> About<'a> {
    let asked = &title.asked;
    let state = match chosen(&title.answers) {
        Some(answer) => state(&answer.content).0,
        // No add-on knows this type of title.
        None => State::Empty,
    };
    let item = described_item(title);
    let about = item.map(|item| &item.preview);
    let videos = item.map(|item| item.videos.as_slice()).unwrap_or_default();
    let numbers = videos.iter().filter_map(|video| video.series_info.as_ref());
    let seasons: BTreeSet<_> = numbers.map(|it| it.season).filter(|season| *season > 0).collect();
    let is_film = asked.r#type == "movie";
    let video = videos.iter().find(|video| !is_film && Some(&video.id) == asked.video.as_ref());
    let kept = app.ctx.library.items.get(kept_id(app, &asked.id));
    About {
        id: &asked.id,
        r#type: &asked.r#type,
        state,
        name: about.map(|it| it.name.as_str()),
        poster: about.and_then(|it| it.poster.as_ref()),
        background: about.and_then(|it| it.background.as_ref()),
        logo: about.and_then(|it| it.logo.as_ref()),
        description: about.and_then(|it| it.description.as_deref()),
        release: about.and_then(|it| it.release_info.as_deref()),
        runtime: about.and_then(|it| it.runtime.as_deref()),
        rating: about.and_then(|it| linked(it, IMDB_LINK_CATEGORY).first().copied()),
        genres: about.map(|it| linked(it, GENRES_LINK_CATEGORY)).unwrap_or_default(),
        seasons: (!seasons.is_empty()).then_some(seasons.len()),
        in_library: kept.is_some_and(|kept| !kept.removed),
        video: video.map(|video| AboutVideo {
            id: &video.id,
            title: &video.title,
            season: video.series_info.as_ref().map(|it| it.season),
            episode: video.series_info.as_ref().map(|it| it.episode),
            thumbnail: video.thumbnail.as_deref(),
        }),
    }
}

pub(super) fn described_item(title: &AboutTitle) -> Option<&MetaItem> {
    ready(&chosen(&title.answers)?.content)
}

/// What an add-on said about one of the titles that were asked for, by the id it was asked with.
pub(crate) fn described<'a>(app: &'a App, id: &str) -> Option<&'a MetaItem> {
    described_item(app.about.titles.iter().find(|title| title.asked.id == id)?)
}

/// The library goes by the id that the add-on gave the title.
pub(crate) fn kept_id<'a>(app: &'a App, id: &'a str) -> &'a str {
    if app.ctx.library.items.contains_key(id) {
        return id;
    }
    described(app, id).map_or(id, |item| &item.preview.id)
}
