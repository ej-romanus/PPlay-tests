//! What the app can ask for. Things on screen are named by the ids the views gave out, and the
//! full objects are looked up here.

use std::collections::BTreeSet;
use std::fmt;
use std::num::NonZeroUsize;
use std::sync::MutexGuard;
use std::time::{Duration, SystemTime};

use chrono::Utc;
use serde::Deserialize;
use stremio_core::constants::{
    META_RESOURCE_NAME, SEARCH_EXTRA_NAME, STREAM_RESOURCE_NAME, SUBTITLES_RESOURCE_NAME,
};
use stremio_core::models::common::Loadable;
use stremio_core::models::library_with_filters::{LibraryRequest, LibraryRequestPage, Sort};
use stremio_core::models::{
    addon_details, calendar, catalog_with_filters, catalogs_with_extra, library_with_filters,
    meta_details, player,
};
use stremio_core::runtime::msg::{
    Action, ActionCatalogWithFilters, ActionCatalogsWithExtra, ActionCtx, ActionLibraryWithFilters,
    ActionLink, ActionLoad, ActionMetaDetails, ActionPlayer,
};
use stremio_core::runtime::Env;
use stremio_core::types::addon::{ExtraValue, ResourcePath, ResourceResponse};
use stremio_core::types::api::AuthRequest;
use stremio_core::types::player::VideoParams;
use stremio_core::types::profile::GDPRConsent;
use stremio_core::types::resource::{
    MetaItem, MetaItemBehaviorHints, MetaItemPreview, PosterShape, Stream, StreamSource, Video,
};
use url::Url;

use crate::core::{Core, OtherPlace, Renewed};
use crate::env::{afresh, can_be_asked, PPlayEnv};
use crate::luggage;
use crate::model::{About, App, AppField, Described};
use crate::trakt;
use crate::view::{self, Kind, View};

/// Written as Swift writes an enum: `{"play": {"source": "…"}}`, and `{"closePlayer": {}}`.
#[derive(Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Command {
    // Account
    SignIn {
        email: String,
        password: String,
    },
    /// Makes a new account and signs in to it. The viewer has agreed to the terms and the privacy
    /// policy of the account service.
    SignUp {
        email: String,
        password: String,
    },
    /// Asks for a code to approve on another device, for accounts without a password.
    RequestCode {},
    /// Asks whether the code was approved. Signs in if so.
    CheckCode {},
    CancelCode {},
    /// Brings what the viewer had as a guest into the account, or leaves it behind. The view
    /// `Account` says how much that is, for as long as nobody has answered.
    BringLuggage {},
    LeaveLuggage {},
    SignOut {},
    /// Asks the account whether it is connected to Trakt by now, and nothing else.
    AskAboutTrakt {},
    /// Adds what Trakt offers as an add-on, once the account is connected to it.
    AddTraktLists {},
    LeaveTrakt {},
    /// Brings add-ons, library and new episodes up to date with the account. Loads the board
    /// again too, if part of it failed or it is old.
    Refresh {},
    /// Only the library, so that what was watched on another device a moment ago is here. It asks
    /// the account two small questions at most.
    Sync {},

    // Lists
    OpenBoard {},
    /// Loads the rows from one place in the board to another, both included.
    ShowRows {
        from: usize,
        to: usize,
    },
    OpenLibrary {
        r#type: Option<String>,
        sort: Option<Sort>,
    },
    MoreOfLibrary {},
    /// All that is left of it in one step, to search in it or to pick from it.
    WholeLibrary {},
    ForgetProgress {
        id: String,
    },
    /// Without an id, the title that is open. An add-on can know that by another id than it was
    /// opened with.
    RemoveFromLibrary {
        id: Option<String>,
    },
    /// Several at once, so that the views change once and not for each of them.
    RemoveManyFromLibrary {
        ids: Vec<String>,
    },
    /// Searches every add-on. An empty text forgets the search.
    Search {
        text: String,
    },
    CloseSearch {},
    /// By the id of a choice in Discover or of a row, or without one the first catalogue there is.
    OpenDiscover {
        choice: Option<String>,
    },
    MoreOfDiscover {},
    CloseDiscover {},
    /// Without both, the month it is now.
    OpenCalendar {
        year: Option<i32>,
        month: Option<u32>,
    },
    CloseCalendar {},
    /// Asks for more about these titles, instead of the ones before, without opening them. An id
    /// counts once, and only the first 24 do.
    Describe {
        titles: Vec<Described>,
    },
    /// Loads a series with its episodes beside the open title, because it goes on where that one
    /// ends. The answer is the view `Following`. Without an id it is forgotten.
    Follow {
        r#type: String,
        id: Option<String>,
    },

    // A title
    /// Without a video, a film's sources load and a series waits for an episode.
    OpenTitle {
        r#type: String,
        id: String,
        video: Option<String>,
    },
    CloseTitle {},
    /// Without an id, the title that is open, or else one of those that `Describe` asked for.
    AddToLibrary {
        id: Option<String>,
    },
    /// Puts a title of any list into the library, without asking for its details first.
    KeepTitle {
        title: Listed,
    },
    KeepTitles {
        titles: Vec<Listed>,
    },
    /// Films of any list, which stay out of the library if they aren't in there.
    MarkFilms {
        titles: Vec<Listed>,
        watched: bool,
    },
    /// The whole title, one video, or one season.
    SetWatched {
        watched: bool,
        video: Option<String>,
        season: Option<u32>,
    },
    /// An episode, and those before it. Specials only count among themselves.
    WatchedUpTo {
        video: String,
    },

    // Add-ons
    FindAddon {
        url: String,
    },
    ForgetAddon {},
    /// Shows a list of add-ons that can be added, by the id of one of those in the view `Shop`, or
    /// without one the longest. Also to try again.
    OpenShop {
        list: Option<String>,
    },
    CloseShop {},
    /// Adds the one that was found.
    InstallAddon {},
    RemoveAddon {
        url: Url,
    },

    // Playback, in seconds
    Play {
        source: String,
    },
    /// Finds out where a source comes from without playing it. The answer is the view `Resolved`.
    Resolve {
        source: String,
    },
    /// Plays a source that is no longer on screen, from what `Resolved` said about it. For downloads.
    PlaySaved {
        source: String,
        saved: String,
    },
    /// Asks the add-on of the source that played last for it once more, because some links run out.
    /// The answer is the view `Renewed`.
    Renew {
        source: String,
    },
    Played {
        position: f64,
        length: f64,
    },
    Skipped {
        position: f64,
        length: f64,
    },
    Paused {
        paused: bool,
    },
    Ended {},
    /// Keeps the position from before the failure.
    Failed {},
    ClosePlayer {},
}

/// What a list says of a title. The app has lists of its own, which the core doesn't know.
#[derive(Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Listed {
    pub r#type: String,
    pub id: String,
    pub name: String,
    pub poster: Option<String>,
    #[serde(default)]
    pub shape: PosterShape,
}

impl Listed {
    /// What an add-on said about it, if it was described, or else what the list knows.
    fn preview(self, app: &App) -> MetaItemPreview {
        if let Some(title) = view::described(app, &self.id) {
            return title.preview.clone();
        }
        let is_film = self.r#type == "movie";
        MetaItemPreview {
            poster: self.poster.and_then(|poster| Url::parse(&poster).ok()),
            poster_shape: self.shape,
            behavior_hints: MetaItemBehaviorHints {
                default_video_id: is_film.then(|| self.id.clone()),
                has_scheduled_videos: !is_film,
                ..Default::default()
            },
            id: self.id,
            r#type: self.r#type,
            name: self.name,
            background: None,
            logo: None,
            description: None,
            release_info: None,
            runtime: None,
            released: None,
            links: vec![],
            trailer_streams: vec![],
        }
    }
}

/// Leaves the contents out: they can be a password or an add-on's key.
impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Command")
    }
}

const GONE: &str = "That is no longer on screen";

impl Command {
    /// Views that change without the core saying so.
    pub(crate) fn shows(&self) -> u32 {
        match self {
            Command::SignIn { .. }
            | Command::SignUp { .. }
            | Command::BringLuggage {}
            | Command::LeaveLuggage {} => View::Account.bit(),
            Command::RemoveAddon { .. } | Command::InstallAddon {} => View::AddonFound.bit(),
            Command::Resolve { .. } => View::Resolved.bit(),
            Command::Renew { .. } => View::Renewed.bit(),
            _ => 0,
        }
    }

    pub(crate) fn run(self, core: &Core) -> Result<(), String> {
        match self {
            Command::SignIn { email, password } => {
                luggage::pack(core, false);
                let request = AuthRequest::Login { email, password, facebook: false };
                core.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::Authenticate(request)));
            }
            Command::SignUp { email, password } => {
                luggage::pack(core, true);
                // Nobody asked for advertising.
                let from = Some("pplay".to_owned());
                let gdpr_consent = GDPRConsent { tos: true, privacy: true, marketing: false, from };
                let request = AuthRequest::Register { email, password, gdpr_consent };
                core.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::Authenticate(request)));
            }
            Command::RequestCode {} => {
                core.dispatch(AppField::Link, Action::Load(ActionLoad::Link))
            }
            Command::CheckCode {} => {
                core.dispatch(AppField::Link, Action::Link(ActionLink::ReadData));
            }
            Command::CancelCode {} => core.dispatch(AppField::Link, Action::Unload),
            Command::BringLuggage {} => luggage::bring(core),
            Command::LeaveLuggage {} => luggage::leave(core),
            Command::SignOut {} => {
                *last_played(core) = None;
                *core.resolved.lock().unwrap_or_else(|held| held.into_inner()) = None;
                core.dispatch(None, Action::Ctx(ActionCtx::Logout));
            }
            Command::AskAboutTrakt {} => {
                if core.read(|app| app.ctx.profile.auth.is_some()) {
                    let ask = ActionCtx::PullUserFromAPI { token: None };
                    core.dispatch(AppField::Ctx, Action::Ctx(ask));
                }
            }
            Command::AddTraktLists {} => {
                let wants = |app: &App| {
                    trakt::is_connected(&app.ctx.profile) && !trakt::has_lists(&app.ctx.profile)
                };
                if core.read(wants) {
                    core.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::InstallTraktAddon));
                }
            }
            Command::LeaveTrakt {} => {
                core.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::LogoutTrakt));
            }
            Command::Refresh {} => {
                reload_board(core);
                reload_finds(core);
                let titles = |app: &App| -> Vec<_> {
                    app.about.titles.iter().map(|title| title.asked.clone()).collect()
                };
                core.dispatch(AppField::About, About::load(core.read(titles), true));
                if core.read(|app| app.ctx.profile.auth.is_some()) {
                    let ask = |action| core.dispatch(AppField::Ctx, Action::Ctx(action));
                    ask(ActionCtx::PullUserFromAPI { token: None });
                    // What the account has would undo a change that never reached it.
                    ask(match core.health.addons_unsent() {
                        true => ActionCtx::PushAddonsToAPI,
                        false => ActionCtx::PullAddonsFromAPI,
                    });
                    core.health.expect_library();
                    ask(ActionCtx::SyncLibraryWithAPI);
                }
                core.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::PullNotifications));
            }
            Command::Sync {} => {
                if core.read(|app| app.ctx.profile.auth.is_some()) {
                    core.health.expect_library();
                    core.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::SyncLibraryWithAPI));
                }
            }

            Command::OpenBoard {} => {
                board_since(core).get_or_insert_with(SystemTime::now);
                open_board(core);
            }
            Command::ShowRows { from, to } => show_rows(core, from, to),
            Command::OpenLibrary { r#type, sort } => {
                let sort = sort.unwrap_or_default();
                open_library(core, LibraryRequest { r#type, sort, page: Default::default() });
            }
            Command::MoreOfLibrary {} => {
                let load = ActionLibraryWithFilters::LoadNextPage;
                core.dispatch(AppField::Library, Action::LibraryWithFilters(load));
            }
            Command::WholeLibrary {} => {
                // A page holds everything up to its end, so that one far behind holds it all.
                const LAST: NonZeroUsize = NonZeroUsize::new(10_000).unwrap();
                let shown = core.read(|app| Some(app.library.selected.as_ref()?.request.clone()));
                if let Some(mut request) = shown {
                    request.page = LibraryRequestPage(LAST);
                    open_library(core, request);
                }
            }
            Command::ForgetProgress { id } => {
                core.dispatch(None, Action::Ctx(ActionCtx::DismissNotificationItem(id.clone())));
                core.dispatch(None, Action::Ctx(ActionCtx::RewindLibraryItem(id)));
            }
            Command::RemoveFromLibrary { id } => {
                let open = || core.read(|app| Some(open_title(app)?.preview.id.clone()));
                let id = match id {
                    Some(id) => core.read(|app| view::kept_id(app, &id).to_owned()),
                    None => open().ok_or(GONE)?,
                };
                core.dispatch(None, Action::Ctx(ActionCtx::RemoveFromLibrary(id)));
            }
            Command::RemoveManyFromLibrary { ids } => {
                for id in ids {
                    let id = core.read(|app| view::kept_id(app, &id).to_owned());
                    core.dispatch(None, Action::Ctx(ActionCtx::RemoveFromLibrary(id)));
                }
            }
            Command::Search { text } => search(core, text.trim()),
            Command::CloseSearch {} => search(core, ""),
            Command::OpenDiscover { choice } => {
                let request = match choice {
                    Some(id) => Some(core.read(|app| view::find_catalogue(app, &id)).ok_or(GONE)?),
                    None => None,
                };
                let selected = request.map(|request| catalog_with_filters::Selected { request });
                let load = ActionLoad::CatalogWithFilters(selected);
                core.dispatch(AppField::Discover, Action::Load(load));
            }
            Command::MoreOfDiscover {} => {
                let load = ActionCatalogWithFilters::LoadNextPage;
                core.dispatch(AppField::Discover, Action::CatalogWithFilters(load));
            }
            Command::CloseDiscover {} => core.dispatch(AppField::Discover, Action::Unload),
            Command::OpenCalendar { year, month } => {
                let selected = match (year, month) {
                    (Some(year), Some(month @ 1..=12)) => Some(calendar::Selected { month, year }),
                    (None, None) => None,
                    _ => return Err("There is no such month".to_owned()),
                };
                open_calendar(core, selected);
            }
            Command::CloseCalendar {} => core.dispatch(AppField::Calendar, Action::Unload),
            Command::Describe { titles } => {
                core.dispatch(AppField::About, About::load(titles, false));
            }
            Command::Follow { r#type, id } => {
                let title = id.map(|id| Described { r#type, id, video: None });
                let load = About::load(title.into_iter().collect(), true);
                core.dispatch(AppField::Following, load);
            }

            Command::OpenTitle { r#type, id, video } => {
                if core.read(|app| failed_before(app, &r#type, &id, video.as_deref())) {
                    // Otherwise the core keeps the failure.
                    core.dispatch(AppField::Title, Action::Unload);
                }
                let path = |resource, id: &str| ResourcePath::without_extra(resource, &r#type, id);
                let selected = meta_details::Selected {
                    meta_path: path(META_RESOURCE_NAME, &id),
                    stream_path: video.map(|video| path(STREAM_RESOURCE_NAME, &video)),
                    guess_stream: true,
                };
                let load = ActionLoad::MetaDetails(selected);
                core.dispatch(AppField::Title, Action::Load(load));
            }
            Command::CloseTitle {} => core.dispatch(AppField::Title, Action::Unload),
            Command::AddToLibrary { id } => {
                let item = core.read(|app| {
                    let title = match &id {
                        Some(id) => view::described(app, id),
                        None => open_title(app),
                    };
                    Some(title?.preview.clone())
                });
                let item = item.ok_or(GONE)?;
                core.dispatch(None, Action::Ctx(ActionCtx::AddToLibrary(item)));
            }
            Command::KeepTitle { title } => keep(core, title),
            Command::KeepTitles { titles } => {
                titles.into_iter().for_each(|title| keep(core, title));
            }
            Command::MarkFilms { titles, watched } => {
                for title in titles {
                    let meta_item = core.read(|app| title.preview(app));
                    let mark = ActionCtx::MetaItemMarkAsWatched { meta_item, is_watched: watched };
                    core.dispatch(None, Action::Ctx(mark));
                }
            }
            Command::WatchedUpTo { video } => {
                let marks = core.read(|app| marks_up_to(open_title(app)?, &video)).ok_or(GONE)?;
                for mark in marks {
                    core.dispatch(AppField::Title, Action::MetaDetails(mark));
                }
            }
            Command::SetWatched { watched, video, season } => {
                let whole = video.is_none() && season.is_none();
                let mut marks = match video {
                    Some(id) => {
                        let video = core.read(|app| {
                            let videos = &open_title(app)?.videos;
                            videos.iter().find(|video| video.id == id).cloned()
                        });
                        vec![ActionMetaDetails::MarkVideoAsWatched(video.ok_or(GONE)?, watched)]
                    }
                    None => core.read(|app| marks(open_title(app), season, watched)),
                };
                if whole {
                    // By itself this leaves the episodes as they are.
                    marks.push(ActionMetaDetails::MarkAsWatched(watched));
                }
                for mark in marks {
                    core.dispatch(AppField::Title, Action::MetaDetails(mark));
                }
            }

            Command::FindAddon { url } => {
                let transport_url = addon_address(&url).ok_or("That is not an add-on's address")?;
                let load = ActionLoad::AddonDetails(addon_details::Selected { transport_url });
                core.dispatch(AppField::Addon, Action::Load(load));
            }
            Command::ForgetAddon {} => core.dispatch(AppField::Addon, Action::Unload),
            Command::OpenShop { list } => {
                let request = core.read(|app| view::find_shelf(app, list.as_deref()));
                let selected = catalog_with_filters::Selected { request: request.ok_or(GONE)? };
                let load = ActionLoad::CatalogWithFilters(Some(selected));
                core.dispatch(AppField::Shop, Action::Load(load));
            }
            Command::CloseShop {} => core.dispatch(AppField::Shop, Action::Unload),
            Command::InstallAddon {} => {
                let addon = core.read(|app| match &app.addon.remote_addon.as_ref()?.content {
                    Loadable::Ready(addon) => Some(addon.clone()),
                    _ => None,
                });
                let addon = addon.ok_or(GONE)?;
                core.dispatch(None, Action::Ctx(ActionCtx::InstallAddon(addon)));
            }
            Command::RemoveAddon { url } => {
                let addon = core.read(|app| view::addon_at(&app.ctx, &url).cloned());
                let addon = addon.ok_or(GONE)?;
                core.dispatch(None, Action::Ctx(ActionCtx::UninstallAddon(addon)));
            }

            Command::Play { source } => {
                let selected = core.read(|app| select(app, &source));
                let selected = selected
                    .or_else(|| {
                        let last = last_played(core);
                        last.as_ref().filter(|(id, _)| *id == source).map(|(_, last)| last.clone())
                    })
                    .ok_or(GONE)?;
                play(core, source, selected)?;
            }
            Command::Resolve { source } => {
                let selected = core.read(|app| select(app, &source));
                let found = selected.map(|selected| (source, selected));
                let is_found = found.is_some();
                *core.resolved.lock().unwrap_or_else(|held| held.into_inner()) = found;
                is_found.then_some(()).ok_or(GONE)?;
            }
            Command::PlaySaved { source, saved } => {
                let selected = serde_json::from_str(&saved).map_err(|error| error.to_string())?;
                play(core, source, selected)?;
            }
            Command::Renew { source } => renew(core, source)?,
            Command::Played { position, length } => {
                let (time, duration) = (milliseconds(position), milliseconds(length));
                let device = DEVICE.to_owned();
                tell_player(core, ActionPlayer::TimeChanged { time, duration, device });
                // The core only ever moves forward here, but a film can start before its last place.
                let kept =
                    core.read(|app| Some(app.player.library_item.as_ref()?.state.time_offset));
                if kept.is_some_and(|kept| kept.saturating_sub(time) > 1000) {
                    skip(core, time, duration);
                }
            }
            Command::Skipped { position, length } => {
                skip(core, milliseconds(position), milliseconds(length));
            }
            Command::Paused { paused } => tell_player(core, ActionPlayer::PausedChanged { paused }),
            Command::Ended {} => tell_player(core, ActionPlayer::Ended),
            Command::Failed {} => tell_player(core, ActionPlayer::PlaybackFailed),
            Command::ClosePlayer {} => {
                bring_back_other_place(core);
                core.dispatch(AppField::Player, Action::Unload);
            }
        }
        Ok(())
    }
}

const DEVICE: &str = "ios";

fn select(app: &App, source: &str) -> Option<player::Selected> {
    let (request, stream) = view::find_source(app, source)?;
    let title = view::chosen_title(app)?;
    let path = &request.path;
    Some(player::Selected {
        stream: stream.clone(),
        stream_request: Some(request.clone()),
        meta_request: Some(title.request.clone()),
        subtitles_path: Some(ResourcePath::without_extra(
            SUBTITLES_RESOURCE_NAME,
            &path.r#type,
            &path.id,
        )),
    })
}

fn play(core: &Core, source: String, selected: player::Selected) -> Result<(), String> {
    if !matches!(view::kind(&selected.stream), Kind::Link | Kind::Torrent) {
        return Err("PPlay can't play this source".to_owned());
    }
    *last_played(core) = Some((source, selected.clone()));
    *other_place(core) = core.read(|app| place_in_another_video(app, &selected));
    let unknown = video_params(&selected.stream);
    let load = ActionLoad::Player(Box::new(selected));
    core.dispatch(None, Action::Load(load));
    if unknown.is_some() {
        tell_player(core, ActionPlayer::VideoParamsChanged { video_params: unknown });
    }
    Ok(())
}

fn renew(core: &Core, source: String) -> Result<(), String> {
    let last = last_played(core).clone().filter(|(id, _)| *id == source);
    let (_, selected) = last.ok_or(GONE)?;
    let request = selected.stream_request.clone().ok_or(GONE)?;
    let running = Core::running().ok_or(GONE)?;
    let set = |core: &Core, renewed| {
        *core.renewed.lock().unwrap_or_else(|held| held.into_inner()) = Some(renewed);
    };
    set(core, Renewed { source: source.clone(), answer: None });
    let answer = afresh(|| PPlayEnv::addon_transport(&request.base).resource(&request.path));
    core.exec.run(async move {
        let streams = match answer.await {
            Ok(ResourceResponse::Streams { streams }) => streams,
            _ => vec![],
        };
        let found = view::same_file(streams, &selected.stream);
        let found = found.map(|stream| player::Selected { stream, ..selected });
        if let Some(selected) = &found {
            // If it plays once more after its end, it needs the new link too.
            let mut last = last_played(&running);
            if let Some((_, old)) = last.as_mut().filter(|(id, _)| *id == source) {
                *old = selected.clone();
            }
        }
        set(&running, Renewed { source, answer: Some(found) });
        running.app.changed(View::Renewed.bit());
    });
    Ok(())
}

fn tell_player(core: &Core, action: ActionPlayer) {
    core.dispatch(AppField::Player, Action::Player(action));
}

fn skip(core: &Core, time: u64, duration: u64) {
    tell_player(core, ActionPlayer::Seek { time, duration, device: DEVICE.to_owned() });
    // The core keeps a skip to itself for minutes, and forgets it when any add-on answers in the
    // meantime. Hearing about a pause makes it save.
    if let Some(paused) = core.read(|app| app.player.paused) {
        tell_player(core, ActionPlayer::PausedChanged { paused });
    }
}

/// The core asks add-ons for subtitles only once it knows something about the file.
fn video_params(stream: &Stream) -> Option<VideoParams> {
    let hints = &stream.behavior_hints;
    if hints.video_hash.is_some() || hints.video_size.is_some() || hints.filename.is_some() {
        return None;
    }
    let filename = match &stream.source {
        StreamSource::Url { url } => url.path_segments().and_then(|mut parts| parts.next_back()),
        _ => None,
    };
    let filename = filename.filter(|name| name.contains('.')).map(str::to_owned);
    let (hash, size, fps_milli, embedded_subtitle_signature) = Default::default();
    Some(VideoParams { hash, size, filename, fps_milli, embedded_subtitle_signature })
}

fn last_played(core: &Core) -> MutexGuard<'_, Option<(String, player::Selected)>> {
    core.last_played.lock().unwrap_or_else(|held| held.into_inner())
}

fn other_place(core: &Core) -> MutexGuard<'_, Option<OtherPlace>> {
    core.other_place.lock().unwrap_or_else(|held| held.into_inner())
}

fn place_in_another_video(app: &App, selected: &player::Selected) -> Option<OtherPlace> {
    let title = &selected.meta_request.as_ref()?.path.id;
    let state = &app.ctx.library.items.get(title)?.state;
    let video = state.video_id.clone()?;
    let opens = &selected.stream_request.as_ref()?.path.id;
    let (time, duration) = (state.time_offset, state.duration);
    (video != *opens && time > 1).then_some(OtherPlace { video, time, duration })
}

/// For a source that never played.
fn bring_back_other_place(core: &Core) {
    let Some(OtherPlace { video, time, duration }) = other_place(core).take() else { return };
    let never_played = core.read(|app| {
        let kept = app.player.library_item.as_ref();
        kept.is_some_and(|kept| kept.state.video_id.as_ref() == Some(&video))
    });
    if never_played {
        // The first can make the core save, which moves the place away once more.
        for _ in 0..2 {
            let device = DEVICE.to_owned();
            tell_player(core, ActionPlayer::Seek { time, duration, device });
        }
    }
}

/// Marks the episodes of one season, or of all. The core's own way to mark a season also takes the
/// ones that aren't out yet, and then they would never come next.
fn marks(title: Option<&MetaItem>, season: Option<u32>, watched: bool) -> Vec<ActionMetaDetails> {
    let videos = title.map(|title| title.videos.as_slice()).unwrap_or_default();
    let season_of = |video: &Video| video.series_info.as_ref().map(|it| it.season);
    let now = Utc::now();
    let is_out = |video: &Video| video.released.is_none_or(|released| released <= now);
    let one = |video: &Video| ActionMetaDetails::MarkVideoAsWatched(video.clone(), watched);
    let mut marks = vec![];
    let seasons: BTreeSet<_> = videos.iter().map(season_of).collect();
    for number in seasons.into_iter().filter(|it| season.is_none() || *it == season) {
        let episodes = videos.iter().filter(|video| season_of(video) == number);
        match number {
            Some(number) if !watched || episodes.clone().all(is_out) => {
                marks.push(ActionMetaDetails::MarkSeasonAsWatched(number, watched));
            }
            _ => marks.extend(episodes.filter(|video| !watched || is_out(video)).map(one)),
        }
    }
    marks
}

/// Marks an episode and those before it that aren't marked yet. `None` for one that isn't there.
fn marks_up_to(title: &MetaItem, id: &str) -> Option<Vec<ActionMetaDetails>> {
    let last = title.videos.iter().find(|video| video.id == id)?;
    // Without numbers the order of the list is all there is.
    let Some(info) = &last.series_info else {
        let before = title.videos.iter().take_while(|video| video.id != id);
        return Some(
            before
                .chain([last])
                .map(|video| ActionMetaDetails::MarkVideoAsWatched(video.clone(), true))
                .collect(),
        );
    };
    let seasons: BTreeSet<_> = title
        .videos
        .iter()
        .filter_map(|video| video.series_info.as_ref())
        .map(|it| it.season)
        .collect();
    let earlier = seasons.into_iter().filter(|season| (1..info.season).contains(season));
    let mut all: Vec<_> =
        earlier.flat_map(|season| marks(Some(title), Some(season), true)).collect();
    let now = Utc::now();
    all.extend(
        title
            .videos
            .iter()
            .filter(|video| {
                video
                    .series_info
                    .as_ref()
                    .is_some_and(|it| it.season == info.season && it.episode <= info.episode)
            })
            .filter(|video| video.released.is_none_or(|released| released <= now))
            .map(|video| ActionMetaDetails::MarkVideoAsWatched(video.clone(), true)),
    );
    Some(all)
}

fn open_library(core: &Core, request: LibraryRequest) {
    let load = ActionLoad::LibraryWithFilters(library_with_filters::Selected { request });
    core.dispatch(AppField::Library, Action::Load(load));
}

fn keep(core: &Core, title: Listed) {
    let item = core.read(|app| title.preview(app));
    core.dispatch(None, Action::Ctx(ActionCtx::AddToLibrary(item)));
}

fn open_title(app: &App) -> Option<&MetaItem> {
    view::ready(&view::chosen_title(app)?.content)
}

/// Whether this title was open before and didn't load, or its sources didn't.
fn failed_before(app: &App, r#type: &str, id: &str, video: Option<&str>) -> bool {
    let title = &app.title;
    let Some(selected) = &title.selected else { return false };
    if selected.meta_path.id != id || selected.meta_path.r#type != r#type {
        return false;
    }
    let lost = view::chosen_title(app).is_some_and(|item| view::failed(&item.content));
    let shown = selected.stream_path.as_ref().map(|path| path.id.as_str());
    lost || shown == Some(video.unwrap_or(id))
        && title.streams.iter().any(|list| view::failed(&list.content))
}

/// Catalogues change once a day or less.
const BOARD_LASTS: Duration = Duration::from_secs(60 * 60);

fn board_since(core: &Core) -> MutexGuard<'_, Option<SystemTime>> {
    core.board_since.lock().unwrap_or_else(|held| held.into_inner())
}

fn open_board(core: &Core) {
    let selected = catalogs_with_extra::Selected { r#type: None, extra: vec![] };
    let load = ActionLoad::CatalogsWithExtra(selected);
    core.dispatch(AppField::Board, Action::Load(load));
}

fn show_rows(core: &Core, from: usize, to: usize) {
    let load = ActionCatalogsWithExtra::LoadRange(from..to);
    core.dispatch(AppField::Board, Action::CatalogsWithExtra(load));
}

/// The core keeps a row for as long as it runs, also one that failed.
fn reload_board(core: &Core) {
    let (rows, failed) = core.read(|app| {
        let rows = app.board.catalogs.iter().map(|pages| pages.first().map(|page| &page.content));
        let shown = |content: &Option<&view::Content<_>>| content.is_some_and(|it| it.is_some());
        let failed = rows.clone().flatten().any(view::failed);
        let rows: Vec<_> =
            rows.enumerate().filter(|(_, row)| shown(row)).map(|(place, _)| place).collect();
        (rows, failed)
    });
    let mut since = board_since(core);
    let age = since.and_then(|since| since.elapsed().ok());
    if since.is_none() || !failed && age.is_some_and(|age| age < BOARD_LASTS) {
        return;
    }
    *since = Some(SystemTime::now());
    core.dispatch(AppField::Board, Action::Unload);
    open_board(core);
    for row in rows {
        show_rows(core, row, row);
    }
}

fn search(core: &Core, text: &str) {
    if text.is_empty() {
        core.dispatch(AppField::Search, Action::Unload);
        // The core writes every search down, and PPlay has no use for that.
        core.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::ClearSearchHistory));
        return;
    }
    if core.read(search_failed) {
        core.dispatch(AppField::Search, Action::Unload);
    }
    let extra = vec![ExtraValue { name: SEARCH_EXTRA_NAME.to_owned(), value: text.to_owned() }];
    let selected = catalogs_with_extra::Selected { r#type: None, extra };
    core.dispatch(AppField::Search, Action::Load(ActionLoad::CatalogsWithExtra(selected)));
    let all = ActionCatalogsWithExtra::LoadRange(0..usize::MAX);
    core.dispatch(AppField::Search, Action::CatalogsWithExtra(all));
}

fn search_failed(app: &App) -> bool {
    app.search.catalogs.iter().flatten().any(|page| view::failed(&page.content))
}

fn open_calendar(core: &Core, selected: Option<calendar::Selected>) {
    if core.read(calendar_failed) {
        core.dispatch(AppField::Calendar, Action::Unload);
    }
    core.dispatch(AppField::Calendar, Action::Load(ActionLoad::Calendar(selected)));
}

fn calendar_failed(app: &App) -> bool {
    app.calendar.meta_items.iter().any(|list| view::failed(&list.content))
}

/// Tries what failed in the search, in Discover and in the calendar again.
fn reload_finds(core: &Core) {
    let text = |app: &App| view::searched(app).filter(|_| search_failed(app)).map(str::to_owned);
    if let Some(text) = core.read(text) {
        search(core, &text);
    }
    let discover = |app: &App| {
        let failed = app.discover.catalog.iter().any(|page| view::failed(&page.content));
        app.discover.selected.clone().filter(|_| failed)
    };
    if let Some(selected) = core.read(discover) {
        let load = ActionLoad::CatalogWithFilters(Some(selected));
        core.dispatch(AppField::Discover, Action::Load(load));
    }
    let month = |app: &App| app.calendar.selected.clone().filter(|_| calendar_failed(app));
    if let Some(month) = core.read(month) {
        open_calendar(core, Some(month));
    }
}

/// A length is 0 while it is unknown, and players report odd numbers while they open a film.
fn milliseconds(seconds: f64) -> u64 {
    (seconds.max(0.0) * 1000.0).round() as u64
}

/// Accepts what people copy: with or without https, or a link that opens the official app.
fn addon_address(text: &str) -> Option<Url> {
    let text = text.trim();
    let text = match text.split_once("://") {
        Some(("stremio", rest)) => format!("https://{rest}"),
        Some(_) => text.to_owned(),
        None => format!("https://{text}"),
    };
    let mut url = Url::parse(&text).ok()?;
    if !can_be_asked(&url)
        || !url.host_str()?.contains(['.', ':']) && url.host_str() != Some("localhost")
    {
        return None;
    }
    if !url.path().ends_with("/manifest.json") {
        let path = url.path().trim_end_matches('/').trim_end_matches("/configure");
        let path = format!("{path}/manifest.json");
        url.set_path(&path);
    }
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_people_copy_all_work() {
        let expected = "https://addon.example/key%3D1/manifest.json";
        for text in [
            "https://addon.example/key%3D1/manifest.json",
            " stremio://addon.example/key%3D1/manifest.json\n",
            "addon.example/key%3D1/manifest.json",
            "https://addon.example/key%3D1/",
            "https://addon.example/key%3D1",
            "https://addon.example/key%3D1/configure",
        ] {
            assert_eq!(addon_address(text).unwrap().as_str(), expected, "{text}");
        }
        let nearby = addon_address("http://192.168.1.5:7000/manifest.json").unwrap();
        assert_eq!(nearby.as_str(), "http://192.168.1.5:7000/manifest.json");
        for text in [
            "",
            "hello",
            "magnet:?xt=1",
            "ftp://addon.example/manifest.json",
            "\"addon.example/manifest.json\"",
            "https://{user}.addon.example/manifest.json",
        ] {
            assert!(addon_address(text).is_none(), "{text}");
        }
    }

    #[test]
    fn odd_times_become_sensible_ones() {
        assert_eq!(milliseconds(12.3456), 12_346);
        assert_eq!(milliseconds(-1.0), 0);
        assert_eq!(milliseconds(f64::NAN), 0);
    }

    #[test]
    fn a_password_never_shows_in_a_log() {
        let command = r#"{"signIn":{"email":"a@b.c","password":"secret"}}"#;
        let command: Command = serde_json::from_str(command).unwrap();
        assert_eq!(format!("{command:?}"), "Command");
    }
}
