//! What the app sees: small views of the core's state, written straight to JSON.
//!
//! Each `View` is one part of a screen, so a change redraws only that part. `App/Core/CoreViews.swift`
//! mirrors the structs below; change both together.

mod account;
mod addons;
mod playback;
mod sources;
mod title;
mod titles;

use std::collections::{BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::io;

use chrono::{DateTime, Days, Months, NaiveDate, Utc};
use serde::Serialize;
use stremio_core::constants::{
    CREDITS_THRESHOLD_COEF, GENRES_LINK_CATEGORY, IMDB_LINK_CATEGORY, META_RESOURCE_NAME,
    OFFICIAL_ADDONS, SEARCH_EXTRA_NAME, STREAMING_SERVER_URL, STREAM_RESOURCE_NAME,
    SUBTITLES_RESOURCE_NAME,
};
use stremio_core::models::catalog_with_filters::Selectable;
use stremio_core::models::catalogs_with_extra::CatalogsWithExtra;
use stremio_core::models::common::{Loadable, ResourceError, ResourceLoadable};
use stremio_core::models::continue_watching_preview::Item;
use stremio_core::models::ctx::{Ctx, CtxStatus};
use stremio_core::models::library_with_filters::Sort;
use stremio_core::models::player;
use stremio_core::runtime::msg::Event;
use stremio_core::runtime::EnvError;
use stremio_core::types::addon::{Descriptor, Manifest, ResourcePath, ResourceRequest};
use stremio_core::types::library::LibraryItem;
use stremio_core::types::notifications::NotificationsBucket;
use stremio_core::types::resource::{
    MetaItem, MetaItemPreview, PosterShape, Stream, StreamSource, Subtitles,
};
use stremio_watched_bitfield::BitField8;
use url::Url;

use crate::core::{self, Health};
use crate::env::can_be_asked;
use crate::model::{AboutTitle, App, AppField};

pub(crate) use account::write_account;
use account::*;
use addons::*;
pub(crate) use addons::{addon_at, find_shelf};
use playback::*;
pub(crate) use playback::{same_file, write_renewed, write_resolved};
use sources::*;
pub(crate) use sources::{find_source, kind, Kind};
use title::*;
pub(crate) use title::{chosen_title, described, kept_id};
use titles::*;
pub(crate) use titles::{find_catalogue, searched};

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
            // The library says too how many new episodes there are.
            AppField::ContinueWatching => View::ContinueWatching.bit() | View::Library.bit(),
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
            AppField::Arrivals => 0,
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
        View::Account => write_account(app, health, None),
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
