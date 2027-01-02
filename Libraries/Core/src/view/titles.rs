//! Lists of titles: Home, search, Discover, the calendar, the library and what was watched.

use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Poster<'a> {
    pub(super) id: &'a str,
    pub(super) r#type: &'a str,
    pub(super) name: &'a str,
    pub(super) poster: Option<&'a Url>,
    pub(super) shape: &'a PosterShape,
    pub(super) release: Option<&'a str>,
    /// The day it came out, such as `2026-03-08`.
    pub(super) day: Option<String>,
    pub(super) genres: Vec<&'a str>,
}

impl<'a> From<&'a MetaItemPreview> for Poster<'a> {
    fn from(item: &'a MetaItemPreview) -> Self {
        Poster {
            id: &item.id,
            r#type: &item.r#type,
            name: &item.name,
            poster: item.poster.as_ref(),
            shape: &item.poster_shape,
            release: item.release_info.as_deref(),
            day: item.released.map(|released| released.format("%Y-%m-%d").to_string()),
            genres: linked(item, GENRES_LINK_CATEGORY),
        }
    }
}

pub(super) fn linked<'a>(item: &'a MetaItemPreview, category: &str) -> Vec<&'a str> {
    let links = item.links.iter().filter(|it| it.category.eq_ignore_ascii_case(category));
    links.map(|it| it.name.as_str()).collect()
}

/// A title the viewer has a history with.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Kept<'a> {
    pub(super) id: &'a str,
    pub(super) r#type: &'a str,
    pub(super) name: &'a str,
    pub(super) poster: Option<&'a Url>,
    pub(super) shape: &'a PosterShape,
    /// The film or episode they were last at.
    pub(super) video: Option<&'a str>,
    pub(super) season: Option<u32>,
    pub(super) episode: Option<u32>,
    /// How much of it they have seen, from 0 to 1.
    pub(super) progress: f64,
    /// What is left of it, in seconds, once its length is known.
    pub(super) left: Option<f64>,
    pub(super) watched: bool,
    /// Something of it was seen and something is left. Of a series marked episode by episode the core
    /// only knows that some are.
    pub(super) begun: bool,
    /// How often it was watched to its end. For a series, how many episodes.
    pub(super) times: u32,
    /// When it came into the library, in seconds since 1970.
    pub(super) added: Option<i64>,
    /// Episodes that came out since.
    pub(super) new_episodes: usize,
    /// A few seconds of a film or of a first episode. It may have been opened by mistake.
    pub(super) barely_begun: bool,
}

pub(super) fn kept(item: &LibraryItem, new_episodes: usize) -> Kept<'_> {
    let video = item.state.video_id.as_deref();
    let (season, episode) = video.map(season_and_episode).unwrap_or_default();
    Kept {
        id: &item.id,
        r#type: &item.r#type,
        name: &item.name,
        poster: item.poster.as_ref(),
        shape: &item.poster_shape,
        video,
        season,
        episode,
        progress: (item.progress() / 100.0).clamp(0.0, 1.0),
        left: left(item),
        watched: item.watched(),
        begun: item.state.time_offset > 0 || (!item.watched() && item.state.watched.is_some()),
        times: item.state.times_watched,
        added: item.ctime.map(|added| added.timestamp()),
        new_episodes,
        barely_begun: is_barely_begun(item),
    }
}

/// The episodes of a series that came out since the viewer was last at it.
fn news(app: &App, id: &str) -> usize {
    app.ctx.notifications.items.get(id).map_or(0, |episodes| episodes.len())
}

/// Where the core puts a viewer who hasn't started the next episode, in milliseconds. The length
/// it keeps is still that of the episode before.
pub(super) const NOT_STARTED: u64 = 1;

pub(super) fn left(item: &LibraryItem) -> Option<f64> {
    let state = &item.state;
    let known = state.duration > 0 && state.time_offset != NOT_STARTED;
    known.then(|| state.duration.saturating_sub(state.time_offset) as f64 / 1000.0)
}

fn is_barely_begun(item: &LibraryItem) -> bool {
    const LONGEST: u64 = 60_000;
    let state = &item.state;
    let place = state.video_id.as_deref().map(season_and_episode).unwrap_or_default();
    let is_first = item.r#type == "movie" || matches!(place, (None | Some(1), Some(1)));
    is_first && (NOT_STARTED + 1..LONGEST).contains(&state.time_offset) && item.progress() < 3.0
}

/// How many episodes of it are marked as watched, by playing them or by hand. A mark that was taken back leaves
/// an empty list behind, so that there is one says nothing.
fn marked(item: &LibraryItem) -> usize {
    let field = item.state.watched.as_ref().map(ToString::to_string).unwrap_or_default();
    // Such as "tt0903747:2:5:12:eJz7DwABAQEA": the last one, how many there are up to it, and a bit for each.
    let bits = field.rsplit(':').next().unwrap_or_default().to_owned();
    let bits = BitField8::try_from((bits, None)).unwrap_or_else(|_| BitField8::new(0));
    (0..bits.length).filter(|place| bits.get(*place)).count()
}

/// Episode ids end in the season and the episode, as in "tt0903747:2:5". Sites for anime have every season
/// by itself, so what stands before the episode in "kitsu:7442:5" is the title's own number.
pub(super) fn season_and_episode(video: &str) -> (Option<u32>, Option<u32>) {
    let mut parts = video.rsplitn(3, ':');
    let mut number = || parts.next()?.parse().ok();
    let (episode, season) = (number(), number());
    match (parts.next(), season, episode) {
        (Some(title), Some(season), Some(episode)) => {
            let is_title = title.contains(|it: char| it.is_ascii_digit());
            (is_title.then_some(season), Some(episode))
        }
        _ => (None, None),
    }
}

pub(super) fn continue_watching(app: &App) -> Vec<Kept<'_>> {
    let items = in_order(&app.continue_watching.items, &app.ctx.notifications, Utc::now());
    items.into_iter().map(|item| kept(&item.library_item, item.notifications)).collect()
}

/// The core has whatever got a new episode first, also a series that the viewer gave up years ago. Here that only
/// counts for those who are up to date with it, or were there lately.
fn in_order<'a>(
    items: &'a [Item],
    news: &NotificationsBucket,
    now: DateTime<Utc>,
) -> Vec<&'a Item> {
    let lately = now - Days::new(60);
    let when = |item: &LibraryItem| {
        let state = &item.state;
        let news = news.items.get(&item.id);
        let Some(news) = news.and_then(|it| it.values().map(|it| it.video_released).max()) else {
            return item.mtime;
        };
        let is_current = state.time_offset == 0 || state.last_watched.is_some_and(|it| it > lately);
        if is_current {
            news
        } else {
            state.last_watched.unwrap_or(item.mtime)
        }
    };
    let mut items: Vec<_> = items.iter().collect();
    items.sort_by_key(|item| std::cmp::Reverse(when(&item.library_item)));
    // What was opened by mistake is never the first thing that one sees, and isn't lost either.
    if items.len() > 1 && is_barely_begun(&items[0].library_item) {
        items.swap(0, 1);
    }
    items
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Row<'a> {
    /// Stays the same from launch to launch, so the app can keep an order of its own by it.
    pub(super) id: String,
    pub(super) name: &'a str,
    pub(super) r#type: &'a str,
    pub(super) addon: &'a str,
    /// `waiting` until the row is asked for with `showRows`.
    pub(super) state: State,
    pub(super) problem: Option<String>,
    pub(super) items: Vec<Poster<'a>>,
}

/// Always in the core's order and complete, because `showRows` counts in it.
pub(super) fn board(app: &App) -> Vec<Row<'_>> {
    rows(&app.ctx, &app.board).map(|(_, row)| row).collect()
}

pub(super) fn rows<'a>(
    ctx: &'a Ctx,
    lists: &'a CatalogsWithExtra,
) -> impl Iterator<Item = (&'a ResourceRequest, Row<'a>)> {
    let mut ids = HashSet::new();
    lists.catalogs.iter().filter_map(|pages| pages.first()).map(move |page| {
        let request = &page.request;
        let addon = addon_at(ctx, &request.base);
        let (state, problem) = match &page.content {
            None => (State::Waiting, None),
            content => state(content),
        };
        let items = ready(&page.content).map(Vec::as_slice).unwrap_or_default();
        let mut id = row_id(request, addon);
        // The same add-on can be there twice, with other settings.
        while !ids.insert(id.clone()) {
            id.push('+');
        }
        let row = Row {
            id,
            name: catalogue_name(request, addon),
            r#type: &request.path.r#type,
            addon: addon.map_or("", |addon| &addon.manifest.name),
            state,
            problem,
            items: items.iter().take(POSTERS_IN_ROW).map(Poster::from).collect(),
        };
        (request, row)
    })
}

pub(super) fn catalogue_name<'a>(
    request: &'a ResourceRequest,
    addon: Option<&'a Descriptor>,
) -> &'a str {
    let path = &request.path;
    let mut catalogs = addon.into_iter().flat_map(|addon| &addon.manifest.catalogs);
    let catalog = catalogs.find(|it| it.id == path.id && it.r#type == path.r#type);
    catalog.and_then(|it| it.name.as_deref()).unwrap_or(&path.id)
}

/// Goes by the add-on's own id, because its address changes with its settings and can hold a key.
pub(super) fn row_id(request: &ResourceRequest, addon: Option<&Descriptor>) -> String {
    let addon = addon.map_or("", |addon| &addon.manifest.id);
    format!("{addon}/{}/{}", request.path.r#type, request.path.id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Search<'a> {
    pub(super) text: &'a str,
    /// Of all rows together: `loading` until one has something, `empty` if none does.
    pub(super) state: State,
    pub(super) problem: Option<String>,
    /// Without those that found nothing.
    pub(super) rows: Vec<Row<'a>>,
}

pub(super) fn search(app: &App) -> Option<Search<'_>> {
    let text = searched(app)?;
    let mut rows: Vec<_> = rows(&app.ctx, &app.search).map(|(_, row)| row).collect();
    let (mut state, mut problem) =
        together(rows.iter().map(|row| (row.state, row.problem.clone())));
    // One that has nothing is an answer, whatever became of the others.
    if state == State::Failed && rows.iter().any(|row| row.state == State::Empty) {
        (state, problem) = (State::Empty, None);
    }
    rows.retain(|row| row.state != State::Empty);
    Some(Search { text, state, problem, rows })
}

pub(crate) fn searched(app: &App) -> Option<&str> {
    let mut extra = app.search.selected.as_ref()?.extra.iter();
    Some(extra.find(|it| it.name == SEARCH_EXTRA_NAME)?.value.as_str())
}

/// What to say of several answers at once.
pub(super) fn together(
    answers: impl Iterator<Item = (State, Option<String>)>,
) -> (State, Option<String>) {
    let mut all = (State::Empty, None);
    for (state, problem) in answers {
        match state {
            State::Ready => return (State::Ready, None),
            State::Loading | State::Waiting => all = (State::Loading, None),
            State::Failed if all.0 == State::Empty => all = (State::Failed, problem),
            State::Failed | State::Empty => {}
        }
    }
    all
}

/// One catalogue at a time, with everything in it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Discover<'a> {
    pub(super) types: Vec<Choice<'a>>,
    pub(super) catalogues: Vec<Choice<'a>>,
    pub(super) filters: Vec<Filter<'a>>,
    pub(super) state: State,
    pub(super) problem: Option<String>,
    pub(super) items: Vec<Poster<'a>>,
    pub(super) has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Choice<'a> {
    pub(super) id: String,
    /// Empty for "all of them".
    pub(super) name: &'a str,
    pub(super) addon: Option<&'a str>,
    pub(super) selected: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Filter<'a> {
    pub(super) name: &'a str,
    pub(super) options: Vec<Choice<'a>>,
}

pub(super) fn discover(app: &App) -> Option<Discover<'_>> {
    let Selectable { types, catalogs, extra, next_page } = &app.discover.selectable;
    app.discover.selected.as_ref()?;
    let types = types.iter().map(|it| Choice {
        id: choice_id(&it.request),
        name: &it.r#type,
        addon: None,
        selected: it.selected,
    });
    let catalogues = catalogs.iter().filter(|it| !it.is_epg_guide).map(|it| Choice {
        id: choice_id(&it.request),
        name: &it.catalog,
        addon: addon_at(&app.ctx, &it.request.base).map(|addon| addon.manifest.name.as_str()),
        selected: it.selected,
    });
    let filters = extra.iter().map(|filter| {
        let options = filter.options.iter().map(|it| Choice {
            id: choice_id(&it.request),
            name: it.value.as_deref().unwrap_or_default(),
            addon: None,
            selected: it.selected,
        });
        Filter { name: &filter.name, options: options.collect() }
    });
    let pages = &app.discover.catalog;
    let (state, problem) = pages.first().map_or((State::Empty, None), |it| state(&it.content));
    // Pages can overlap, and the screen needs every id to be different.
    let mut seen = HashSet::new();
    let items = pages.iter().filter_map(|page| ready(&page.content)).flatten();
    let items = items.filter(|item| seen.insert(&item.id)).map(Poster::from).collect();
    Some(Discover {
        types: types.collect(),
        catalogues: catalogues.collect(),
        filters: filters.collect(),
        state,
        problem,
        items,
        has_more: next_page.is_some(),
    })
}

pub(super) fn choice_id(request: &ResourceRequest) -> String {
    fingerprint(|out| {
        let _ = serde_json::to_writer(out, request);
    })
}

/// By the id of a choice, or of a row on Home or in the search.
pub(crate) fn find_catalogue(app: &App, id: &str) -> Option<ResourceRequest> {
    let Selectable { types, catalogs, extra, .. } = &app.discover.selectable;
    let choices = types.iter().map(|it| &it.request);
    let choices = choices.chain(catalogs.iter().map(|it| &it.request));
    let options = extra.iter().flat_map(|it| &it.options);
    let choice = choices.chain(options.map(|it| &it.request)).find(|it| choice_id(it) == id);
    let row = || {
        let mut rows = rows(&app.ctx, &app.board).chain(rows(&app.ctx, &app.search));
        rows.find(|(_, row)| row.id == id).map(|(request, _)| request)
    };
    choice.or_else(row).cloned()
}

/// The episodes that come out in a month, of the series in the library.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Calendar<'a> {
    pub(super) year: i32,
    pub(super) month: u32,
    pub(super) state: State,
    pub(super) problem: Option<String>,
    /// By date, with a day more on both sides, because the viewer's day is not the core's.
    pub(super) episodes: Vec<Coming<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Coming<'a> {
    pub(super) id: &'a str,
    /// The id of the series.
    pub(super) title: &'a str,
    pub(super) r#type: &'a str,
    pub(super) name: &'a str,
    pub(super) poster: Option<&'a Url>,
    pub(super) episode_name: Option<&'a str>,
    pub(super) season: Option<u32>,
    pub(super) episode: Option<u32>,
    /// In seconds since 1970.
    pub(super) released: i64,
}

pub(super) fn calendar(app: &App) -> Option<Calendar<'_>> {
    let shown = app.calendar.selected.as_ref()?;
    let first = NaiveDate::from_ymd_opt(shown.year, shown.month, 1)?;
    let start = |day: NaiveDate| Some(day.and_hms_opt(0, 0, 0)?.and_utc());
    let from: DateTime<Utc> = start(first - Days::new(1))?;
    let to = start(first + Months::new(1) + Days::new(1))?;
    let lists = &app.calendar.meta_items;
    let (state, problem) = together(lists.iter().map(|list| state(&list.content)));
    let mut seen = HashSet::new();
    let mut episodes: Vec<_> = lists
        .iter()
        .filter_map(|list| ready(&list.content))
        .flatten()
        .flat_map(|item| item.videos.iter().map(move |video| (&item.preview, video)))
        .filter_map(|(item, video)| {
            let released = video.released.filter(|it| (from..to).contains(it))?;
            let place = video.series_info.as_ref();
            seen.insert(&video.id).then(|| Coming {
                id: &video.id,
                title: &item.id,
                r#type: &item.r#type,
                name: &item.name,
                poster: item.poster.as_ref(),
                episode_name: Some(video.title.as_str()).filter(|title| !title.is_empty()),
                season: place.map(|it| it.season),
                episode: place.map(|it| it.episode),
                released: released.timestamp(),
            })
        })
        .collect();
    episodes.sort_by_key(|episode| episode.released);
    Some(Calendar { year: shown.year, month: shown.month, state, problem, episodes })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Library<'a> {
    /// `null` for every type.
    pub(super) r#type: Option<&'a str>,
    pub(super) types: Vec<Option<&'a str>>,
    pub(super) sort: Option<&'a Sort>,
    pub(super) sorts: Vec<&'a Sort>,
    pub(super) items: Vec<Kept<'a>>,
    pub(super) more: bool,
}

pub(super) fn library(app: &App) -> Library<'_> {
    let library = &app.library;
    let request = library.selected.as_ref().map(|selected| &selected.request);
    Library {
        r#type: request.and_then(|request| request.r#type.as_deref()),
        types: library.selectable.types.iter().map(|it| it.r#type.as_deref()).collect(),
        sort: request.map(|request| &request.sort),
        sorts: library.selectable.sorts.iter().map(|it| &it.sort).collect(),
        items: library.catalog.iter().map(|item| kept(item, news(app, &item.id))).collect(),
        more: library.selectable.next_page.is_some(),
    }
}

fn has_begun(item: &LibraryItem) -> bool {
    item.watched() || item.state.time_offset > 0 || marked(item) > 0
}

/// The ids of what the viewer has watched or begun, in the library or not. Always in the same order,
/// so that nothing seems to change while a film plays.
pub(super) fn seen(app: &App) -> BTreeSet<&str> {
    let items = app.ctx.library.items.values();
    let items = items.filter(|item| has_begun(item));
    items.map(|item| item.id.as_str()).collect()
}

/// The ids of what is in the library.
pub(super) fn saved(app: &App) -> BTreeSet<&str> {
    let items = app.ctx.library.items.values().filter(|item| !item.removed);
    items.map(|item| item.id.as_str()).collect()
}

/// The ids of the films that the viewer has watched to their end.
pub(super) fn watched(app: &App) -> BTreeSet<&str> {
    let items = app.ctx.library.items.values();
    let items = items.filter(|item| item.r#type == "movie" && item.watched());
    items.map(|item| item.id.as_str()).collect()
}

/// The newest titles in the library that the viewer hasn't begun.
pub(super) fn to_watch(app: &App) -> Vec<Kept<'_>> {
    const MOST: usize = 30;
    let items = app.ctx.library.items.values();
    let mut items: Vec<_> = items
        .filter(|item| !item.removed && !item.temp && item.r#type != "other" && !has_begun(item))
        .collect();
    // Those of the same moment always in the same order.
    items.sort_by(|one, other| (other.ctime, &one.id).cmp(&(one.ctime, &other.id)));
    items.into_iter().take(MOST).map(|item| kept(item, 0)).collect()
}

/// Every title the viewer has kept or begun, the last one they did something with first, to search in.
pub(super) fn known(app: &App) -> Vec<Kept<'_>> {
    let items = app.ctx.library.items.values();
    let mut items: Vec<_> = items
        .filter(|item| {
            let is_kept = !item.removed && !item.temp;
            item.r#type != "other" && (is_kept || has_begun(item))
        })
        .collect();
    items.sort_by(|one, other| (other.mtime, &one.id).cmp(&(one.mtime, &other.id)));
    items.into_iter().map(|item| kept(item, news(app, &item.id))).collect()
}

/// What the viewer has watched, in the library or not.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Past<'a> {
    /// In all, as far as the account knows.
    pub(super) seconds: f64,
    pub(super) films: usize,
    /// Those of which at least an episode was watched.
    pub(super) series: usize,
    /// What took most of the time.
    pub(super) most: Vec<PastTitle<'a>>,
    /// The last ones first.
    pub(super) titles: Vec<PastTitle<'a>>,
    /// All that says something about what the viewer likes: also series of which only episodes are marked, and
    /// films they saw a good part of. The last ones first.
    pub(super) taste: Vec<PastTitle<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PastTitle<'a> {
    pub(super) title: Kept<'a>,
    pub(super) seconds: f64,
    /// When it was last watched, in seconds since 1970.
    pub(super) last: Option<i64>,
    /// How many of a series are marked as watched.
    pub(super) episodes: usize,
}

pub(super) fn past(app: &App) -> Past<'_> {
    const MOST: usize = 12;
    const LISTED: usize = 2_000;
    let items = app.ctx.library.items.values();
    let mut items: Vec<_> = items.filter(|it| it.watched() && it.r#type != "other").collect();
    let time = |item: &&LibraryItem| item.state.overall_time_watched;
    let count = |r#type: &str| items.iter().filter(|it| it.r#type == r#type).count();
    let (films, series) = (count("movie"), count("series"));
    let all = app.ctx.library.items.values().map(|it| it.state.overall_time_watched);
    let seconds = all.fold(0, u64::saturating_add) as f64 / 1000.0;
    items.sort_by(|one, other| (time(other), &one.id).cmp(&(time(one), &other.id)));
    let most = items.iter().filter(|it| time(it) > 0).take(MOST).copied().map(past_title).collect();
    let last_first = |one: &&LibraryItem, other: &&LibraryItem| {
        (other.state.last_watched, &one.id).cmp(&(one.state.last_watched, &other.id))
    };
    items.sort_by(last_first);
    let titles = items.into_iter().take(LISTED).map(past_title).collect();
    let mut taste: Vec<_> =
        app.ctx.library.items.values().filter(|it| says_something(it)).collect();
    taste.sort_by(last_first);
    let taste = taste.into_iter().take(LISTED).map(past_title).collect();
    Past { seconds, films, series, most, titles, taste }
}

fn says_something(item: &LibraryItem) -> bool {
    match item.r#type.as_str() {
        "other" => false,
        "movie" => item.watched() || item.progress() > 25.0,
        _ => item.watched() || marked(item) > 0,
    }
}

pub(super) fn past_title(item: &LibraryItem) -> PastTitle<'_> {
    PastTitle {
        title: kept(item, 0),
        seconds: item.state.overall_time_watched as f64 / 1000.0,
        last: item.state.last_watched.map(|last| last.timestamp()),
        episodes: marked(item),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(id: &str, kind: &str, video: &str, at: u64, day: &str, news: usize) -> Item {
        let library_item = serde_json::from_value(json!({
            "_id": id, "name": id, "type": kind, "removed": false, "temp": false, "_ctime": day, "_mtime": day,
            "state": {
                "lastWatched": day, "timeWatched": at, "timeOffset": at, "overallTimeWatched": at, "timesWatched": 0,
                "flaggedWatched": 0, "duration": 5_400_000, "video_id": video, "watched": null, "noNotif": false,
            },
        }));
        Item { library_item: library_item.unwrap(), notifications: news }
    }

    fn news(all: &[(&str, &str)]) -> NotificationsBucket {
        let items = all.iter().map(|(id, day)| {
            let one = json!({ "metaId": id, "videoId": "v", "videoReleased": day });
            (id.to_string(), json!({ "v": one }))
        });
        let items: serde_json::Map<_, _> = items.collect();
        serde_json::from_value(json!({ "items": items, "created": "2026-01-01T00:00:00Z" }))
            .unwrap()
    }

    fn ids(items: &[Item], news: &NotificationsBucket) -> Vec<String> {
        let now = "2026-12-30T12:00:00Z".parse().unwrap();
        in_order(items, news, now).iter().map(|item| item.library_item.id.clone()).collect()
    }

    #[test]
    fn a_new_episode_only_brings_back_what_someone_still_watches() {
        let items = [
            item("dropped", "series", "dropped:3:4", 900_000, "2024-12-01T00:00:00Z", 2),
            item("yesterday", "movie", "yesterday", 900_000, "2026-12-29T20:00:00Z", 0),
            item("current", "series", "current:2:9", 0, "2026-09-01T00:00:00Z", 1),
            item("mistake", "movie", "mistake", 20_000, "2026-12-30T11:00:00Z", 0),
        ];
        let news =
            news(&[("dropped", "2026-12-30T09:00:00Z"), ("current", "2026-12-30T08:00:00Z")]);
        assert_eq!(ids(&items, &news), ["current", "mistake", "yesterday", "dropped"]);
        // In the middle of a season, but lately.
        let items = [
            items[1].clone(),
            item("still", "series", "still:3:4", 900_000, "2026-12-01T00:00:00Z", 1),
        ];
        assert_eq!(
            ids(&items, &super::tests::news(&[("still", "2026-12-30T09:00:00Z")])),
            ["still", "yesterday"]
        );
        assert_eq!(ids(&items[..1], &news), ["yesterday"]);
    }

    #[test]
    fn only_the_start_of_something_new_can_be_a_mistake() {
        let begun = |kind: &str, video: &str, at: u64| {
            is_barely_begun(&item("a", kind, video, at, "2026-12-30T00:00:00Z", 0).library_item)
        };
        assert!(begun("movie", "tt1", 20_000) && begun("series", "tt1:1:1", 20_000));
        assert!(begun("series", "kitsu:12:1", 20_000));
        assert!(!begun("movie", "tt1", 90_000) && !begun("series", "tt1:2:1", 20_000));
        // The next episode, which nobody has started.
        assert!(!begun("series", "tt1:1:1", NOT_STARTED) && !begun("movie", "tt1", 0));
    }
}
