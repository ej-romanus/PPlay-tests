//! What the app sees: small views of the core's state, written straight to JSON.
//!
//! Each `View` is one part of a screen, so a change redraws only that part. `App/Core/CoreViews.swift`
//! mirrors the structs below; change both together.

use std::collections::{BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::io;

use chrono::{DateTime, Days, Months, NaiveDate, Utc};
use serde::Serialize;
use stremio_core::constants::{
    CREDITS_THRESHOLD_COEF, GENRES_LINK_CATEGORY, IMDB_LINK_CATEGORY, META_RESOURCE_NAME,
    SEARCH_EXTRA_NAME, STREAMING_SERVER_URL, STREAM_RESOURCE_NAME, SUBTITLES_RESOURCE_NAME,
};
use stremio_core::models::catalog_with_filters::Selectable;
use stremio_core::models::catalogs_with_extra::CatalogsWithExtra;
use stremio_core::models::common::{Loadable, ResourceError, ResourceLoadable};
use stremio_core::models::ctx::{Ctx, CtxStatus};
use stremio_core::models::library_with_filters::Sort;
use stremio_core::models::player;
use stremio_core::runtime::msg::Event;
use stremio_core::runtime::EnvError;
use stremio_core::types::addon::{Descriptor, Manifest, ResourcePath, ResourceRequest};
use stremio_core::types::library::LibraryItem;
use stremio_core::types::resource::{
    MetaItem, MetaItemPreview, PosterShape, Stream, StreamSource, Subtitles,
};
use url::Url;

use crate::core::{self, Health};
use crate::env::can_be_asked;
use crate::model::{AboutTitle, App, AppField};

const ADDONS_RESOURCE_NAME: &str = "addon_catalog";

/// Enough to fill a row and scroll it for a while. The whole catalogue is a screen of its own.
const POSTERS_IN_ROW: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum View {
    Account,
    SignInCode,
    ContinueWatching,
    Board,
    Library,
    Title,
    Sources,
    Addons,
    AddonFound,
    Playback,
    About,
    Search,
    Discover,
    Calendar,
    Resolved,
    Seen,
    Following,
    Renewed,
    Shop,
    Saved,
    Watched,
    ToWatch,
    /// Never announced as changed, because it goes through the whole library. Whoever shows it reads it.
    Past,
    /// Nor is this one.
    Known,
}

impl View {
    pub const ALL: [View; 24] = [
        View::Account,
        View::SignInCode,
        View::ContinueWatching,
        View::Board,
        View::Library,
        View::Title,
        View::Sources,
        View::Addons,
        View::AddonFound,
        View::Playback,
        View::About,
        View::Search,
        View::Discover,
        View::Calendar,
        View::Resolved,
        View::Seen,
        View::Following,
        View::Renewed,
        View::Shop,
        View::Saved,
        View::Watched,
        View::ToWatch,
        View::Past,
        View::Known,
    ];

    pub const fn bit(self) -> u32 {
        1 << self as u32
    }

    pub fn from_number(number: u32) -> Option<View> {
        View::ALL.get(number as usize).copied()
    }

    /// The views that show a part of the model.
    pub(crate) fn showing(field: &AppField) -> u32 {
        match field {
            AppField::Ctx => {
                View::Account.bit()
                    | View::Addons.bit()
                    | View::About.bit()
                    | View::Seen.bit()
                    | View::Shop.bit()
                    | View::Saved.bit()
                    | View::Watched.bit()
                    | View::ToWatch.bit()
            }
            AppField::Link => View::SignInCode.bit(),
            AppField::ContinueWatching => View::ContinueWatching.bit(),
            AppField::Board => View::Board.bit(),
            AppField::Library => View::Library.bit(),
            AppField::Title => View::Title.bit() | View::Sources.bit(),
            AppField::Addon => View::AddonFound.bit(),
            AppField::Player => View::Playback.bit(),
            AppField::About => View::About.bit(),
            AppField::Search => View::Search.bit(),
            AppField::Discover => View::Discover.bit(),
            AppField::Calendar => View::Calendar.bit(),
            AppField::Following => View::Following.bit(),
            AppField::Shop => View::Shop.bit(),
        }
    }
}

/// Signing in changes the account without the core saying that its state changed.
pub(crate) fn shown_by(event: &Event) -> u32 {
    let event = match event {
        Event::Error { source, .. } => source,
        event => event,
    };
    match event {
        Event::UserAuthenticated { .. }
        | Event::UserAddonsLocked { .. }
        | Event::UserLibraryMissing { .. }
        | Event::LibrarySyncWithAPIPlanned { .. }
        | Event::LibraryItemsPulledFromAPI { .. } => View::Account.bit(),
        _ => 0,
    }
}

pub(crate) fn write(view: View, app: &App, health: &Health) -> Vec<u8> {
    match view {
        View::Account => json(&account(app, health)),
        View::SignInCode => json(&sign_in_code(app)),
        View::ContinueWatching => json(&continue_watching(app)),
        View::Board => json(&board(app)),
        View::Library => json(&library(app)),
        View::Title => json(&title(app, health)),
        View::Sources => json(&sources(app)),
        View::Addons => json(&addons(app)),
        View::AddonFound => json(&addon_found(app)),
        View::Playback => json(&playback(app)),
        View::About => json(&about(app)),
        View::Search => json(&search(app)),
        View::Discover => json(&discover(app)),
        View::Calendar => json(&calendar(app)),
        View::Seen => json(&seen(app)),
        // `Core::view` writes these, because the model doesn't hold them.
        View::Resolved | View::Renewed => json(&()),
        View::Following => json(&following(app, health)),
        View::Shop => json(&shop(app)),
        View::Saved => json(&saved(app)),
        View::Watched => json(&watched(app)),
        View::ToWatch => json(&to_watch(app)),
        View::Past => json(&past(app)),
        View::Known => json(&known(app)),
    }
}

fn json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec())
}

// Loading

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
enum State {
    Waiting,
    Loading,
    Ready,
    Empty,
    Failed,
}

pub(crate) type Content<T> = Option<Loadable<T, ResourceError>>;

pub(crate) fn failed<T>(content: &Content<T>) -> bool {
    state(content).0 == State::Failed
}

fn state<T>(content: &Content<T>) -> (State, Option<String>) {
    match content {
        None | Some(Loadable::Loading) => (State::Loading, None),
        Some(Loadable::Ready(_)) => (State::Ready, None),
        Some(Loadable::Err(ResourceError::EmptyContent)) => (State::Empty, None),
        Some(Loadable::Err(ResourceError::Env(error))) => (State::Failed, Some(explain(error))),
        Some(Loadable::Err(ResourceError::UnexpectedResponse(message))) => {
            (State::Failed, Some(message.clone()))
        }
    }
}

pub(crate) fn ready<T>(content: &Content<T>) -> Option<&T> {
    content.as_ref()?.ready()
}

/// The message without the core's own prefix, which means nothing to a viewer.
pub(crate) fn explain(error: &EnvError) -> String {
    match error {
        EnvError::Fetch(message) | EnvError::AddonTransport(message) => message.clone(),
        EnvError::Serde(_) => "The answer makes no sense".to_owned(),
        error => error.message(),
    }
}

// Account

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Account<'a> {
    state: AccountState,
    email: Option<&'a str>,
    /// The account's add-ons didn't load, so these are the ones on this device. They can't be
    /// changed until the account's have loaded.
    addons_failed: bool,
    /// The account's library didn't load, so this is what the device remembers.
    library_failed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum AccountState {
    Guest,
    SigningIn,
    SignedIn,
}

fn account<'a>(app: &'a App, health: &Health) -> Account<'a> {
    let auth = app.ctx.profile.auth.as_ref();
    Account {
        state: match (&app.ctx.status, auth) {
            (CtxStatus::Loading(_), _) => AccountState::SigningIn,
            (CtxStatus::Ready, Some(_)) => AccountState::SignedIn,
            (CtxStatus::Ready, None) => AccountState::Guest,
        },
        email: auth.map(|auth| auth.user.email.as_str()),
        addons_failed: app.ctx.profile.addons_locked,
        library_failed: health.library_failed(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SignInCode<'a> {
    state: State,
    code: Option<&'a str>,
    /// Where the code is approved, with the code filled in.
    link: Option<&'a str>,
}

fn sign_in_code(app: &App) -> Option<SignInCode<'_>> {
    let code = app.link.code.as_ref()?;
    let ready = code.ready();
    Some(SignInCode {
        state: match code {
            Loadable::Loading => State::Loading,
            Loadable::Ready(_) => State::Ready,
            Loadable::Err(_) => State::Failed,
        },
        code: ready.map(|code| code.code.as_str()),
        link: ready.map(|code| code.link.as_str()),
    })
}

// Lists of titles

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Poster<'a> {
    id: &'a str,
    r#type: &'a str,
    name: &'a str,
    poster: Option<&'a Url>,
    shape: &'a PosterShape,
    release: Option<&'a str>,
    /// The day it came out, such as `2026-03-08`.
    day: Option<String>,
    genres: Vec<&'a str>,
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

fn linked<'a>(item: &'a MetaItemPreview, category: &str) -> Vec<&'a str> {
    let links = item.links.iter().filter(|it| it.category.eq_ignore_ascii_case(category));
    links.map(|it| it.name.as_str()).collect()
}

/// A title the viewer has a history with.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Kept<'a> {
    id: &'a str,
    r#type: &'a str,
    name: &'a str,
    poster: Option<&'a Url>,
    shape: &'a PosterShape,
    /// The film or episode they were last at.
    video: Option<&'a str>,
    season: Option<u32>,
    episode: Option<u32>,
    /// How much of it they have seen, from 0 to 1.
    progress: f64,
    /// What is left of it, in seconds, once its length is known.
    left: Option<f64>,
    watched: bool,
    /// Episodes that came out since.
    new_episodes: usize,
}

fn kept(item: &LibraryItem, new_episodes: usize) -> Kept<'_> {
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
        new_episodes,
    }
}

/// Where the core puts a viewer who hasn't started the next episode, in milliseconds. The length
/// it keeps is still that of the episode before.
const NOT_STARTED: u64 = 1;

fn left(item: &LibraryItem) -> Option<f64> {
    let state = &item.state;
    let known = state.duration > 0 && state.time_offset != NOT_STARTED;
    known.then(|| state.duration.saturating_sub(state.time_offset) as f64 / 1000.0)
}

/// Episode ids end in the season and the episode, as in "tt0903747:2:5". Sites for anime have every season
/// by itself, so what stands before the episode in "kitsu:7442:5" is the title's own number.
fn season_and_episode(video: &str) -> (Option<u32>, Option<u32>) {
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

fn continue_watching(app: &App) -> Vec<Kept<'_>> {
    let items = app.continue_watching.items.iter();
    items.map(|item| kept(&item.library_item, item.notifications)).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row<'a> {
    /// Stays the same from launch to launch, so the app can keep an order of its own by it.
    id: String,
    name: &'a str,
    r#type: &'a str,
    addon: &'a str,
    /// `waiting` until the row is asked for with `showRows`.
    state: State,
    problem: Option<String>,
    items: Vec<Poster<'a>>,
}

/// Always in the core's order and complete, because `showRows` counts in it.
fn board(app: &App) -> Vec<Row<'_>> {
    rows(&app.ctx, &app.board).map(|(_, row)| row).collect()
}

fn rows<'a>(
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

fn catalogue_name<'a>(request: &'a ResourceRequest, addon: Option<&'a Descriptor>) -> &'a str {
    let path = &request.path;
    let mut catalogs = addon.into_iter().flat_map(|addon| &addon.manifest.catalogs);
    let catalog = catalogs.find(|it| it.id == path.id && it.r#type == path.r#type);
    catalog.and_then(|it| it.name.as_deref()).unwrap_or(&path.id)
}

/// Goes by the add-on's own id, because its address changes with its settings and can hold a key.
fn row_id(request: &ResourceRequest, addon: Option<&Descriptor>) -> String {
    let addon = addon.map_or("", |addon| &addon.manifest.id);
    format!("{addon}/{}/{}", request.path.r#type, request.path.id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Search<'a> {
    text: &'a str,
    /// Of all rows together: `loading` until one has something, `empty` if none does.
    state: State,
    problem: Option<String>,
    /// Without those that found nothing.
    rows: Vec<Row<'a>>,
}

fn search(app: &App) -> Option<Search<'_>> {
    let text = searched(app)?;
    let mut rows: Vec<_> = rows(&app.ctx, &app.search).map(|(_, row)| row).collect();
    let (state, problem) = together(rows.iter().map(|row| (row.state, row.problem.clone())));
    rows.retain(|row| row.state != State::Empty);
    Some(Search { text, state, problem, rows })
}

pub(crate) fn searched(app: &App) -> Option<&str> {
    let mut extra = app.search.selected.as_ref()?.extra.iter();
    Some(extra.find(|it| it.name == SEARCH_EXTRA_NAME)?.value.as_str())
}

/// What to say of several answers at once.
fn together(answers: impl Iterator<Item = (State, Option<String>)>) -> (State, Option<String>) {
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
struct Discover<'a> {
    types: Vec<Choice<'a>>,
    catalogues: Vec<Choice<'a>>,
    filters: Vec<Filter<'a>>,
    state: State,
    problem: Option<String>,
    items: Vec<Poster<'a>>,
    has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Choice<'a> {
    id: String,
    /// Empty for "all of them".
    name: &'a str,
    addon: Option<&'a str>,
    selected: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Filter<'a> {
    name: &'a str,
    options: Vec<Choice<'a>>,
}

fn discover(app: &App) -> Option<Discover<'_>> {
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

fn choice_id(request: &ResourceRequest) -> String {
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
struct Calendar<'a> {
    year: i32,
    month: u32,
    state: State,
    problem: Option<String>,
    /// By date, with a day more on both sides, because the viewer's day is not the core's.
    episodes: Vec<Coming<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Coming<'a> {
    id: &'a str,
    /// The id of the series.
    title: &'a str,
    r#type: &'a str,
    name: &'a str,
    poster: Option<&'a Url>,
    episode_name: Option<&'a str>,
    season: Option<u32>,
    episode: Option<u32>,
    /// In seconds since 1970.
    released: i64,
}

fn calendar(app: &App) -> Option<Calendar<'_>> {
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
struct Library<'a> {
    /// `null` for every type.
    r#type: Option<&'a str>,
    types: Vec<Option<&'a str>>,
    sort: Option<&'a Sort>,
    sorts: Vec<&'a Sort>,
    items: Vec<Kept<'a>>,
    more: bool,
}

fn library(app: &App) -> Library<'_> {
    let library = &app.library;
    let request = library.selected.as_ref().map(|selected| &selected.request);
    Library {
        r#type: request.and_then(|request| request.r#type.as_deref()),
        types: library.selectable.types.iter().map(|it| it.r#type.as_deref()).collect(),
        sort: request.map(|request| &request.sort),
        sorts: library.selectable.sorts.iter().map(|it| &it.sort).collect(),
        items: library.catalog.iter().map(|item| kept(item, 0)).collect(),
        more: library.selectable.next_page.is_some(),
    }
}

/// The ids of what the viewer has watched or begun, in the library or not. Always in the same order,
/// so that nothing seems to change while a film plays.
fn seen(app: &App) -> BTreeSet<&str> {
    let items = app.ctx.library.items.values();
    let items = items.filter(|item| item.watched() || item.state.time_offset > 0);
    items.map(|item| item.id.as_str()).collect()
}

/// The ids of what is in the library.
fn saved(app: &App) -> BTreeSet<&str> {
    let items = app.ctx.library.items.values().filter(|item| !item.removed);
    items.map(|item| item.id.as_str()).collect()
}

/// The ids of the films that the viewer has watched to their end.
fn watched(app: &App) -> BTreeSet<&str> {
    let items = app.ctx.library.items.values();
    let items = items.filter(|item| item.r#type == "movie" && item.watched());
    items.map(|item| item.id.as_str()).collect()
}

/// The newest titles in the library that the viewer hasn't begun.
fn to_watch(app: &App) -> Vec<Kept<'_>> {
    const MOST: usize = 30;
    let items = app.ctx.library.items.values();
    let mut items: Vec<_> = items
        .filter(|item| {
            let state = &item.state;
            let has_begun = item.watched() || state.time_offset > 0 || state.watched.is_some();
            !item.removed && !item.temp && item.r#type != "other" && !has_begun
        })
        .collect();
    // Those of the same moment always in the same order.
    items.sort_by(|one, other| (other.ctime, &one.id).cmp(&(one.ctime, &other.id)));
    items.into_iter().take(MOST).map(|item| kept(item, 0)).collect()
}

/// Every title the viewer has kept or begun, the last one they did something with first, to search in.
fn known(app: &App) -> Vec<Kept<'_>> {
    let items = app.ctx.library.items.values();
    let mut items: Vec<_> = items
        .filter(|item| {
            let is_kept = !item.removed && !item.temp;
            item.r#type != "other" && (is_kept || item.watched() || item.state.time_offset > 0)
        })
        .collect();
    items.sort_by(|one, other| (other.mtime, &one.id).cmp(&(one.mtime, &other.id)));
    items.into_iter().map(|item| kept(item, 0)).collect()
}

/// What the viewer has watched, in the library or not.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Past<'a> {
    /// In all, as far as the account knows.
    seconds: f64,
    films: usize,
    /// Those of which at least an episode was watched.
    series: usize,
    /// What took most of the time.
    most: Vec<PastTitle<'a>>,
    /// The last ones first.
    titles: Vec<PastTitle<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PastTitle<'a> {
    title: Kept<'a>,
    seconds: f64,
    /// When it was last watched, in seconds since 1970.
    last: Option<i64>,
}

fn past(app: &App) -> Past<'_> {
    const MOST: usize = 12;
    const LISTED: usize = 400;
    let items = app.ctx.library.items.values();
    let mut items: Vec<_> = items.filter(|it| it.watched() && it.r#type != "other").collect();
    let time = |item: &&LibraryItem| item.state.overall_time_watched;
    let count = |r#type: &str| items.iter().filter(|it| it.r#type == r#type).count();
    let (films, series) = (count("movie"), count("series"));
    let all = app.ctx.library.items.values().map(|it| it.state.overall_time_watched);
    let seconds = all.fold(0, u64::saturating_add) as f64 / 1000.0;
    items.sort_by(|one, other| (time(other), &one.id).cmp(&(time(one), &other.id)));
    let most = items.iter().filter(|it| time(it) > 0).take(MOST).copied().map(past_title).collect();
    items.sort_by(|one, other| {
        (other.state.last_watched, &one.id).cmp(&(one.state.last_watched, &other.id))
    });
    let titles = items.into_iter().take(LISTED).map(past_title).collect();
    Past { seconds, films, series, most, titles }
}

fn past_title(item: &LibraryItem) -> PastTitle<'_> {
    PastTitle {
        title: kept(item, 0),
        seconds: item.state.overall_time_watched as f64 / 1000.0,
        last: item.state.last_watched.map(|last| last.timestamp()),
    }
}

// A title

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Title<'a> {
    id: &'a str,
    r#type: &'a str,
    state: State,
    problem: Option<String>,
    /// Known once `state` is `ready`.
    details: Option<Details<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Details<'a> {
    name: &'a str,
    poster: Option<&'a Url>,
    shape: &'a PosterShape,
    background: Option<&'a Url>,
    logo: Option<&'a Url>,
    description: Option<&'a str>,
    release: Option<&'a str>,
    /// When it came out or will.
    released: Option<i64>,
    runtime: Option<&'a str>,
    rating: Option<&'a str>,
    genres: Vec<&'a str>,
    cast: Vec<&'a str>,
    directors: Vec<&'a str>,
    /// Where it was made, in English and the main country first. Empty if no add-on says it.
    countries: Vec<String>,
    in_library: bool,
    watched: bool,
    /// The film or episode the viewer was last at, and how far into it, from 0 to 1.
    last_video: Option<&'a str>,
    progress: f64,
    /// What is left of it, in seconds, once its length is known.
    left: Option<f64>,
    /// What its sources are asked for when there is no episode to choose.
    default_video: Option<&'a str>,
    /// A page with its trailer.
    trailer: Option<Url>,
    videos: Vec<Episode<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Episode<'a> {
    id: &'a str,
    title: &'a str,
    season: Option<u32>,
    episode: Option<u32>,
    /// In seconds since 1970.
    released: Option<i64>,
    overview: Option<&'a str>,
    thumbnail: Option<&'a str>,
    watched: bool,
    upcoming: bool,
}

/// Several add-ons can describe a title. The first that answered wins, in the viewer's order.
pub(crate) fn chosen_title(app: &App) -> Option<&ResourceLoadable<MetaItem>> {
    chosen(&app.title.meta_items)
}

fn chosen(found: &[ResourceLoadable<MetaItem>]) -> Option<&ResourceLoadable<MetaItem>> {
    found
        .iter()
        .find(|item| ready(&item.content).is_some())
        .or_else(|| found.iter().find(|item| !matches!(item.content, Some(Loadable::Err(_)))))
        .or_else(|| found.first())
}

fn title<'a>(app: &'a App, health: &Health) -> Option<Title<'a>> {
    let path = &app.title.selected.as_ref()?.meta_path;
    Some(shown_title(app, health, &path.r#type, &path.id, chosen_title(app)))
}

/// Written like the open title, but nothing is known of what was watched in it.
fn following<'a>(app: &'a App, health: &Health) -> Option<Title<'a>> {
    let title = app.following.titles.first()?;
    let asked = &title.asked;
    Some(shown_title(app, health, &asked.r#type, &asked.id, chosen(&title.answers)))
}

fn shown_title<'a>(
    app: &'a App,
    health: &Health,
    r#type: &'a str,
    id: &'a str,
    chosen: Option<&'a ResourceLoadable<MetaItem>>,
) -> Title<'a> {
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
        details: chosen
            .and_then(|item| ready(&item.content))
            .map(|item| details(app, health, item)),
    }
}

fn details<'a>(app: &'a App, health: &Health, item: &'a MetaItem) -> Details<'a> {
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

// More about a few titles

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct About<'a> {
    /// As it was asked for, which an add-on can answer with another one.
    id: &'a str,
    r#type: &'a str,
    state: State,
    // Known once `state` is `ready`.
    name: Option<&'a str>,
    poster: Option<&'a Url>,
    background: Option<&'a Url>,
    logo: Option<&'a Url>,
    description: Option<&'a str>,
    release: Option<&'a str>,
    runtime: Option<&'a str>,
    rating: Option<&'a str>,
    genres: Vec<&'a str>,
    /// How many a series has, without the specials.
    seasons: Option<usize>,
    in_library: bool,
    /// The episode that was asked for with it.
    video: Option<AboutVideo<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AboutVideo<'a> {
    id: &'a str,
    title: &'a str,
    season: Option<u32>,
    episode: Option<u32>,
    thumbnail: Option<&'a str>,
}

/// In the order they were asked for.
fn about(app: &App) -> Vec<About<'_>> {
    app.about.titles.iter().map(|title| about_title(app, title)).collect()
}

fn about_title<'a>(app: &'a App, title: &'a AboutTitle) -> About<'a> {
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

fn described_item(title: &AboutTitle) -> Option<&MetaItem> {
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

// Sources

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sources<'a> {
    /// The film or episode these are for.
    video: &'a str,
    groups: Vec<Group<'a>>,
    /// The source the viewer used before, or its match for the next episode.
    last: Option<String>,
    /// Whether there is such a source isn't known yet.
    last_waits: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Group<'a> {
    /// The add-on's address, which tells apart two copies of the same add-on.
    id: &'a Url,
    addon: &'a str,
    state: State,
    problem: Option<String>,
    items: Vec<Source<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Source<'a> {
    id: String,
    kind: Kind,
    name: Option<&'a str>,
    description: Option<&'a str>,
    file: Option<&'a str>,
    size: Option<u64>,
    /// The torrents it is from, as far as it says.
    hashes: Vec<String>,
    /// The page to open, for a source that plays elsewhere.
    page: Option<Url>,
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

fn page(stream: &Stream) -> Option<Url> {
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
fn hashes(stream: &Stream) -> Vec<String> {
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The same for the same source, however often the lists are loaded again.
fn source_id(addon: &Url, stream: &Stream) -> String {
    fingerprint(|out| {
        out.text(addon.as_str());
        let _ = serde_json::to_writer(&mut *out, &stream.source);
        out.text(stream.name.as_deref().unwrap_or_default());
        out.text(stream.description.as_deref().unwrap_or_default());
    })
}

/// Sources that come with the title itself, if it has any, or else the add-ons' answers.
fn source_lists(app: &App) -> &[ResourceLoadable<Vec<Stream>>] {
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

fn sources(app: &App) -> Option<Sources<'_>> {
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

// Add-ons

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Addon<'a> {
    /// The address it was added from. It can hold a key, so it is never logged.
    url: &'a Url,
    name: &'a str,
    version: String,
    description: Option<&'a str>,
    logo: Option<&'a Url>,
    types: &'a [String],
    /// Comes with the account and can't be removed.
    fixed: bool,
    /// Has settings on a page of its own.
    configurable: bool,
    /// Does nothing until those settings are filled in.
    must_configure: bool,
    gives: Vec<Gift>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Gift {
    Rows,
    Details,
    Sources,
    Subtitles,
}

fn gives(about: &Manifest) -> Vec<Gift> {
    let offers = |name: &str| about.resources.iter().any(|resource| resource.name() == name);
    // As the board counts them: a catalogue that has to be asked something is no row, such as one
    // that only answers searches.
    let has_rows = about.catalogs.iter().any(|catalog| catalog.is_extra_supported(&[]));
    let gifts = [
        (has_rows, Gift::Rows),
        (offers(META_RESOURCE_NAME), Gift::Details),
        (offers(STREAM_RESOURCE_NAME), Gift::Sources),
        (offers(SUBTITLES_RESOURCE_NAME), Gift::Subtitles),
    ];
    gifts.into_iter().filter(|(given, _)| *given).map(|(_, gift)| gift).collect()
}

impl<'a> From<&'a Descriptor> for Addon<'a> {
    fn from(addon: &'a Descriptor) -> Self {
        let about = &addon.manifest;
        Addon {
            url: &addon.transport_url,
            name: &about.name,
            version: about.version.to_string(),
            description: about.description.as_deref(),
            logo: about.logo.as_ref(),
            types: &about.types,
            fixed: addon.flags.protected,
            configurable: about.behavior_hints.configurable,
            must_configure: about.behavior_hints.configuration_required,
            gives: gives(about),
        }
    }
}

pub(crate) fn addon_at<'a>(ctx: &'a Ctx, url: &Url) -> Option<&'a Descriptor> {
    ctx.profile.addons.iter().find(|addon| addon.transport_url == *url)
}

fn addons(app: &App) -> Vec<Addon<'_>> {
    app.ctx.profile.addons.iter().map(Addon::from).collect()
}

/// An add-on looked up by its address, before it is added.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AddonFound<'a> {
    url: &'a Url,
    state: State,
    problem: Option<String>,
    addon: Option<Addon<'a>>,
    installed: bool,
}

fn addon_found(app: &App) -> Option<AddonFound<'_>> {
    let url = &app.addon.selected.as_ref()?.transport_url;
    let content = app.addon.remote_addon.as_ref().map(|addon| &addon.content);
    let (state, problem) = match content {
        None | Some(Loadable::Loading) => (State::Loading, None),
        Some(Loadable::Ready(_)) => (State::Ready, None),
        Some(Loadable::Err(error)) => (State::Failed, Some(explain(error))),
    };
    Some(AddonFound {
        url,
        state,
        problem,
        addon: content.and_then(|content| content.ready()).map(Addon::from),
        installed: addon_at(&app.ctx, url).is_some(),
    })
}

/// Add-ons that can be added, one list at a time.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Shop<'a> {
    lists: Vec<Choice<'a>>,
    state: State,
    problem: Option<String>,
    items: Vec<ShopItem<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShopItem<'a> {
    addon: Addon<'a>,
    installed: bool,
}

/// The longest list there is, and what it holds of every type.
const COMMUNITY: &str = "community";
const EVERY_TYPE: &str = "all";

/// The lists of add-ons that the viewer's own add-ons have. One is mostly there once for each type,
/// and then only the one with every type counts.
fn shelves(app: &App) -> Vec<(&str, &Descriptor, ResourceRequest)> {
    let lists = app
        .ctx
        .profile
        .addons
        .iter()
        .flat_map(|addon| addon.manifest.addon_catalogs.iter().map(move |list| (addon, list)));
    let mut lists: Vec<_> = lists.filter(|(_, list)| list.is_extra_supported(&[])).collect();
    lists.sort_by_key(|(_, list)| (list.id != COMMUNITY, list.r#type != EVERY_TYPE));
    let mut seen = HashSet::new();
    lists.retain(|(addon, list)| seen.insert((&addon.transport_url, &list.id)));
    let shelves = lists.into_iter().map(|(addon, list)| {
        let path = ResourcePath::without_extra(ADDONS_RESOURCE_NAME, &list.r#type, &list.id);
        let request = ResourceRequest { base: addon.transport_url.clone(), path };
        (list.name.as_deref().unwrap_or(&list.id), addon, request)
    });
    shelves.collect()
}

pub(crate) fn find_shelf(app: &App, id: Option<&str>) -> Option<ResourceRequest> {
    let mut shelves = shelves(app).into_iter().map(|(_, _, request)| request);
    shelves.find(|request| id.is_none_or(|id| choice_id(request) == id))
}

fn shop(app: &App) -> Option<Shop<'_>> {
    let selected = &app.shop.selected.as_ref()?.request;
    let lists = shelves(app).into_iter().map(|(name, addon, request)| Choice {
        id: choice_id(&request),
        name,
        addon: Some(addon.manifest.name.as_str()),
        selected: request == *selected,
    });
    let pages = &app.shop.catalog;
    let (state, problem) = pages.first().map_or((State::Empty, None), |it| state(&it.content));
    let mut seen = HashSet::new();
    let items = pages.iter().filter_map(|page| ready(&page.content)).flatten();
    let items = items.filter(|addon| {
        !addon.manifest.behavior_hints.adult
            && can_be_asked(&addon.transport_url)
            && addon.transport_url.origin() != STREAMING_SERVER_URL.origin()
            && seen.insert(&addon.transport_url)
    });
    let items = items.map(|addon| ShopItem {
        addon: addon.into(),
        installed: addon_at(&app.ctx, &addon.transport_url).is_some(),
    });
    Some(Shop { lists: lists.collect(), state, problem, items: items.collect() })
}

// Playback

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Playback<'a> {
    source: String,
    kind: Kind,
    /// For a link. What the add-on wants sent along is in `headers`.
    url: Option<&'a Url>,
    headers: Vec<(&'a str, &'a str)>,
    /// For a torrent.
    torrent: Option<Torrent<'a>>,
    name: Option<&'a str>,
    /// The episode's title, for a series.
    episode_name: Option<&'a str>,
    season: Option<u32>,
    episode: Option<u32>,
    /// Where to start, in seconds. It moves along while the film plays.
    start: f64,
    subtitles: Vec<Subtitle<'a>>,
    /// Add-ons are still looking for more subtitles.
    seeks_subtitles: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Torrent<'a> {
    hash: String,
    /// The number of the file, or `null` for the largest video.
    file: Option<u16>,
    trackers: Vec<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Subtitle<'a> {
    url: &'a Url,
    language: &'a str,
    label: Option<&'a str>,
    /// The add-on that found it. `null` if it came with the source.
    addon: Option<&'a str>,
}

fn playback(app: &App) -> Option<Playback<'_>> {
    let player = &app.player;
    let meta = player.meta_item.as_ref().and_then(|item| ready(&item.content));
    let kept = player.library_item.as_ref();
    Some(describe(app, player.selected.as_ref()?, meta, kept, &player.subtitles))
}

fn describe<'a>(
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
struct Resolved<'a> {
    #[serde(flatten)]
    playback: Playback<'a>,
    file: Option<&'a str>,
    size: Option<u64>,
    /// Where the add-ons answer with more subtitles for it.
    more_subtitles: Vec<String>,
    /// For the command `PlaySaved`.
    saved: String,
}

/// Add-ons can say anything. No film has a million gigabytes, and the app adds sizes up in 64 bits, where too much would stop it.
fn size(stream: &Stream) -> Option<u64> {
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
struct Renewed<'a> {
    /// As it was called when it began to play.
    source: &'a str,
    /// `ready` with the same file at an address of now, or `empty` if there is none.
    state: State,
    playback: Option<Playback<'a>>,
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

fn ask<'a>(app: &'a App, path: &'a ResourcePath) -> impl Iterator<Item = String> + 'a {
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
fn in_credits(kept: &LibraryItem) -> bool {
    kept.state.time_offset as f64 > kept.state.duration as f64 * CREDITS_THRESHOLD_COEF
}

/// Add-ons mark trackers with "tracker:", next to other hints such as "dht:".
fn tracker(source: &str) -> Option<&str> {
    match source.strip_prefix("tracker:") {
        Some(tracker) => Some(tracker),
        None => source.contains("://").then_some(source),
    }
}

// Ids

struct Fingerprint(DefaultHasher);

impl Fingerprint {
    fn text(&mut self, text: &str) {
        self.0.write(text.as_bytes());
        self.0.write_u8(0xff);
    }
}

impl io::Write for Fingerprint {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn fingerprint(describe: impl FnOnce(&mut Fingerprint)) -> String {
    let mut out = Fingerprint(DefaultHasher::new());
    describe(&mut out);
    format!("{:016x}", out.0.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn stream(value: Value) -> Stream {
        serde_json::from_value(value).unwrap()
    }

    fn found(now: &[Value], old: Value) -> Option<Value> {
        let found = same_file(now.iter().cloned().map(stream).collect(), &stream(old))?;
        serde_json::to_value(found).unwrap().get("url").cloned()
    }

    #[test]
    fn an_episode_says_its_season_only_where_there_are_seasons() {
        assert_eq!(season_and_episode("tt0903747:2:5"), (Some(2), Some(5)));
        assert_eq!(season_and_episode("tmdb:1396:2:5"), (Some(2), Some(5)));
        assert_eq!(season_and_episode("kitsu:7442:5"), (None, Some(5)));
        for other in ["tt0903747", "kitsu:7442", "a1:b:5", "a1:2:b", ""] {
            assert_eq!(season_and_episode(other), (None, None), "{other}");
        }
    }

    #[test]
    fn the_same_file_is_known_by_its_name_size_or_hash() {
        let link = |url: &str, name: &str, file: Option<&str>, size: Option<u64>| {
            json!({ "url": url, "name": name, "description": "Words",
                    "behaviorHints": { "filename": file, "videoSize": size } })
        };
        let old = || link("https://a.example/1", "4K", Some("a.mkv"), Some(5));
        let other = link("https://a.example/2", "4K", Some("b.mkv"), Some(5));
        let dearer = link("https://a.example/3", "HD", Some("a.mkv"), Some(5));
        let new = link("https://a.example/4", "4K", Some("a.mkv"), None);
        let larger = link("https://a.example/5", "4K", Some("a.mkv"), Some(6));
        assert_eq!(
            found(&[other.clone(), dearer.clone(), new.clone()], old()),
            Some(json!("https://a.example/4"))
        );
        assert_eq!(found(&[other.clone(), dearer], old()), Some(json!("https://a.example/3")));
        assert_eq!(found(&[new, old()], old()), Some(json!("https://a.example/1")));
        assert_eq!(found(&[other, larger], old()), None);

        let hash = "0123456789abcdef0123456789abcdef01234567";
        let inside = |key: &str, file: &str| json!({ "url": format!("https://a.example/{key}/{hash}/{file}"), "name": key });
        let list = [inside("new", "2.mkv"), inside("new", "1.mkv")];
        assert_eq!(found(&list, inside("old", "1.mkv")), Some(list[1]["url"].clone()));
    }

    #[test]
    fn words_alone_have_to_be_clear() {
        let link =
            |url: &str, words: &str| json!({ "url": url, "name": "4K", "description": words });
        let old = || link("https://a.example/1", "A. 5 GB");
        let (new, other) =
            (link("https://a.example/2", "A. 5 GB"), link("https://a.example/3", "B. 5 GB"));
        assert_eq!(found(&[other.clone(), new.clone()], old()), Some(json!("https://a.example/2")));
        assert_eq!(found(&[new.clone(), link("https://a.example/4", "A. 5 GB")], old()), None);
        assert_eq!(found(&[other], old()), None);
        let bare = json!({ "url": "https://a.example/5", "name": "4K" });
        assert_eq!(found(&[json!({ "url": "https://a.example/6", "name": "4K" })], bare), None);
    }

    #[test]
    fn a_size_no_film_has_is_none() {
        let sized = |size: u64| -> Stream {
            let hints = serde_json::json!({ "videoSize": size });
            let stream =
                serde_json::json!({ "url": "https://a.example/f.mkv", "behaviorHints": hints });
            serde_json::from_value(stream).unwrap()
        };
        assert_eq!(size(&sized(90_000_000_000)), Some(90_000_000_000));
        assert_eq!(size(&sized(i64::MAX as u64)), None);
        assert_eq!(size(&sized(u64::MAX)), None);
    }
}
