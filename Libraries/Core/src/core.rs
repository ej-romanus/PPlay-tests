//! The one running copy of the core, and how the app reaches it.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, SystemTime};

use futures::channel::mpsc::Receiver;
use futures::executor::block_on;
use futures::{try_join, FutureExt};
use serde::de::DeserializeOwned;
use stremio_core::constants::*;
use stremio_core::models::continue_watching_preview::ContinueWatchingPreview;
use stremio_core::models::ctx::Ctx;
use stremio_core::models::library_with_filters::LibraryWithFilters;
use stremio_core::models::player;
use stremio_core::runtime::msg::{Action, ActionCtx, Event};
use stremio_core::runtime::{Env, EnvError, Runtime, RuntimeAction, RuntimeEvent};
use stremio_core::types::api::AuthRequest;
use stremio_core::types::content_settings::ContentSettingsBucket;
use stremio_core::types::events::DismissedEventsBucket;
use stremio_core::types::library::LibraryBucket;
use stremio_core::types::notifications::NotificationsBucket;
use stremio_core::types::profile::Profile;
use stremio_core::types::search_history::SearchHistoryBucket;
use stremio_core::types::server_urls::ServerUrlsBucket;
use stremio_core::types::stream_presets::StreamPresetsBucket;
use stremio_core::types::streams::StreamsBucket;

use crate::command::Command;
use crate::env::PPlayEnv;
use crate::exec::Exec;
use crate::luggage::{self, Luggage};
use crate::model::{App, AppField};
use crate::net::{Answer, Request, Waiting};
use crate::notice::Notice;
use crate::origin::Origins;
use crate::storage::{Key, Storage};
use crate::trakt;
use crate::view::{self, View};

/// The app's side. Called from any thread, and must return at once: hand the work to a queue,
/// and don't call the core back from inside.
pub trait Listener: Send + Sync {
    /// One bit for each `View` that may have changed.
    fn changed(&self, views: u32);
    fn notice(&self, notice: &Notice);
    fn fetch(&self, id: u64, request: &Request);
}

/// What stremio-core reports but doesn't remember.
#[derive(Default)]
pub(crate) struct Health {
    library_failed: AtomicBool,
    /// All of the account's library came in since the start.
    library_whole: AtomicBool,
    library: Mutex<LibrarySync>,
    /// The viewer added or removed an add-on, and the account hasn't heard of it.
    addons_unsent: AtomicBool,
    pub(crate) origins: Origins,
}

/// How far the whole library is on its way in. Opening a title makes the core report the same
/// events for that title alone, and those say nothing about the rest.
#[derive(Default)]
enum LibrarySync {
    #[default]
    Idle,
    Comparing,
    Pulling(Vec<String>),
}

impl Health {
    pub(crate) fn library_failed(&self) -> bool {
        self.library_failed.load(Ordering::Relaxed)
    }

    pub(crate) fn has_whole_library(&self) -> bool {
        self.library_whole.load(Ordering::Relaxed)
    }

    /// It came with the sign-in.
    pub(crate) fn library_is_whole(&self) {
        self.library_whole.store(true, Ordering::Relaxed);
    }

    fn library_came(&self, failed: bool) {
        self.library_failed.store(failed, Ordering::Relaxed);
        self.library_whole.store(!failed, Ordering::Relaxed);
    }

    pub(crate) fn addons_unsent(&self) -> bool {
        self.addons_unsent.load(Ordering::Relaxed)
    }

    /// Call this before asking for the whole library.
    pub(crate) fn expect_library(&self) {
        *self.library.lock().unwrap_or_else(|held| held.into_inner()) = LibrarySync::Comparing;
    }

    fn update(&self, event: &Event, open_title: impl Fn() -> Option<String>) {
        let (event, failed) = match event {
            Event::Error { source, .. } => (source.as_ref(), true),
            event => (event, false),
        };
        let mut library = self.library.lock().unwrap_or_else(|held| held.into_inner());
        match (event, &*library) {
            (Event::UserLibraryMissing { .. }, _) if failed => {
                self.library_came(true);
            }
            (
                Event::LibrarySyncWithAPIPlanned { plan: (pull, push), .. },
                LibrarySync::Comparing,
            ) => {
                let is_title = push.is_empty()
                    && matches!(pull.as_slice(), [only] if Some(only) == open_title().as_ref());
                if !failed && is_title {
                    return;
                }
                if !failed && !pull.is_empty() {
                    *library = LibrarySync::Pulling(pull.clone());
                    return;
                }
                self.library_came(failed);
                *library = LibrarySync::Idle;
            }
            (Event::LibraryItemsPulledFromAPI { ids }, LibrarySync::Pulling(wanted))
                if ids == wanted =>
            {
                self.library_came(failed);
                *library = LibrarySync::Idle;
            }
            (Event::UserLoggedOut { .. }, _) => {
                self.library_failed.store(false, Ordering::Relaxed);
                self.library_whole.store(false, Ordering::Relaxed);
                *library = LibrarySync::Idle;
            }
            _ => {}
        }
    }
}

/// Whose add-ons still have to be sent. Kept, because the account's own list would otherwise undo
/// the change at the next start.
const ADDONS_UNSENT_KEY: &str = "pplay_addons_unsent";

/// Where the viewer was in another episode than the one that is opening. The core forgets that as
/// soon as it opens, and brings nothing back if it never plays.
pub(crate) struct OtherPlace {
    pub video: String,
    pub time: u64,
    pub duration: u64,
}

/// A source that was asked for once more.
pub(crate) struct Renewed {
    pub source: String,
    /// The same file with a new link, if the add-on still has it. `None` while it is asked.
    pub answer: Option<Option<player::Selected>>,
}

pub struct Core {
    pub(crate) app: Box<dyn Listener>,
    pub(crate) storage: Storage,
    pub(crate) exec: Exec,
    pub(crate) waiting: Waiting,
    pub(crate) health: Health,
    pub(crate) other_place: Mutex<Option<OtherPlace>>,
    /// The source that played last, by its id. On the Mac it can be played again from the small
    /// window while another title is open.
    pub(crate) last_played: Mutex<Option<(String, player::Selected)>>,
    /// The source that `Resolve` found last.
    pub(crate) resolved: Mutex<Option<(String, player::Selected)>>,
    pub(crate) renewed: Mutex<Option<Renewed>>,
    pub(crate) board_since: Mutex<Option<SystemTime>>,
    /// What the viewer had as a guest, until it is in their account or left behind.
    pub(crate) luggage: Mutex<Option<Luggage>>,
    runtime: OnceLock<Runtime<PPlayEnv, App>>,
    events: OnceLock<Mutex<Receiver<RuntimeEvent<PPlayEnv, App>>>>,
}

static RUNNING: RwLock<Option<Arc<Core>>> = RwLock::new(None);

impl Core {
    pub fn running() -> Option<Arc<Core>> {
        RUNNING.read().unwrap_or_else(|held| held.into_inner()).clone()
    }

    fn set_running(core: Option<Arc<Core>>) {
        *RUNNING.write().unwrap_or_else(|held| held.into_inner()) = core;
    }

    /// Reads what was saved and starts. Stops the copy that was running, if any.
    pub fn start(
        folder: &Path,
        key: Option<Key>,
        app: Box<dyn Listener>,
    ) -> Result<Arc<Core>, String> {
        Core::stop(Duration::from_secs(5));
        let core = Arc::new(Core {
            app,
            storage: Storage::open(folder, key).map_err(|error| error.to_string())?,
            exec: Exec::new().map_err(|error| error.to_string())?,
            waiting: Waiting::default(),
            health: Health::default(),
            other_place: Mutex::default(),
            last_played: Mutex::default(),
            resolved: Mutex::default(),
            renewed: Mutex::default(),
            board_since: Mutex::default(),
            luggage: Mutex::default(),
            runtime: OnceLock::new(),
            events: OnceLock::new(),
        });
        // stremio-core reads its storage through this.
        Core::set_running(Some(core.clone()));
        match block_on(load()) {
            Ok((ctx, addons_unsent, luggage)) => {
                *core.luggage.lock().unwrap_or_else(|held| held.into_inner()) = luggage;
                core.health.addons_unsent.store(addons_unsent, Ordering::Relaxed);
                let (runtime, events) = begin(ctx);
                let _ = core.events.set(Mutex::new(events));
                let _ = core.runtime.set(runtime);
                core.announce();
                Ok(core)
            }
            Err(error) => {
                Core::set_running(None);
                Err(error.message())
            }
        }
    }

    pub fn stop(limit: Duration) {
        if let Some(core) = Core::running() {
            core.settle(limit);
            Core::set_running(None);
        }
    }

    /// Waits until nothing is running or being saved. False if time ran out first.
    pub fn settle(&self, limit: Duration) -> bool {
        self.exec.settle(limit)
    }

    pub fn answer(&self, id: u64, answer: Answer) {
        self.waiting.answer(id, answer);
    }

    /// Runs a command. An error means the command made no sense, such as a source that is
    /// no longer on screen. What goes wrong later arrives as a `Notice` or in a view.
    pub fn send(&self, command: Command) -> Result<(), String> {
        let shows = command.shows();
        let result = command.run(self);
        self.announce();
        if shows != 0 {
            self.app.changed(shows);
        }
        result
    }

    pub fn view(&self, view: View) -> Vec<u8> {
        if view == View::Resolved {
            let found = self.resolved.lock().unwrap_or_else(|held| held.into_inner()).clone();
            return self.read(|app| view::write_resolved(app, found.as_ref()));
        }
        if view == View::Account {
            let offer = luggage::offer(self);
            return self.read(|app| view::write_account(app, &self.health, offer));
        }
        if view == View::Renewed {
            let renewed = self.renewed.lock().unwrap_or_else(|held| held.into_inner());
            return self.read(|app| view::write_renewed(app, renewed.as_ref()));
        }
        self.read(|app| view::write(view, app, &self.health))
    }

    pub(crate) fn read<T>(&self, look: impl FnOnce(&App) -> T) -> T {
        let runtime = self.runtime.get().expect("started");
        look(&runtime.model().expect("the core is intact"))
    }

    pub(crate) fn dispatch(&self, field: impl Into<Option<AppField>>, action: Action) {
        let runtime = self.runtime.get().expect("started");
        runtime.dispatch(RuntimeAction { field: field.into(), action });
    }

    /// Tells the app what changed. Whoever caused a change calls this right after.
    pub(crate) fn announce(&self) {
        let Some(events) = self.events.get() else { return };
        let mut notices = vec![];
        {
            // Held until the app has heard, so that whoever comes next can count on that.
            let mut changed = 0;
            let mut events = events.lock().unwrap_or_else(|held| held.into_inner());
            while let Ok(event) = events.try_recv() {
                match event {
                    RuntimeEvent::NewState(fields) => {
                        changed =
                            fields.iter().map(View::showing).fold(changed, |all, one| all | one);
                    }
                    RuntimeEvent::CoreEvent(event) => {
                        self.health.update(&event, || {
                            self.read(|app| Some(app.title.library_item.as_ref()?.id.clone()))
                        });
                        self.keep_track_of_addons(&event);
                        trakt::pass_on(self, &event);
                        changed |= view::shown_by(&event);
                        if luggage::hear(self, &event) {
                            changed |= View::Account.bit();
                        }
                        notices.extend(Notice::about(&event));
                    }
                }
            }
            if changed & View::SignInCode.bit() != 0 {
                self.sign_in_if_approved();
            }
            if changed != 0 {
                self.app.changed(changed);
            }
        }
        for notice in &notices {
            self.app.notice(notice);
        }
        luggage::carry(self);
    }

    fn keep_track_of_addons(&self, event: &Event) {
        let uid = match event {
            Event::AddonInstalled { .. } | Event::AddonUninstalled { .. } => {
                self.read(|app| app.ctx.profile.uid())
            }
            Event::AddonsPushedToAPI { .. } | Event::UserLoggedOut { .. } => None,
            _ => return,
        };
        let unsent = uid.is_some();
        if self.health.addons_unsent.swap(unsent, Ordering::Relaxed) != unsent {
            let save = PPlayEnv::set_storage(ADDONS_UNSENT_KEY, uid.as_ref());
            // If this can't be saved, neither can the add-ons, and that gives a notice.
            self.exec.save(save.map(|_| ()));
        }
    }

    /// Finishes signing in once the code was approved on another device. The key it brings
    /// stays in here.
    fn sign_in_if_approved(&self) {
        let key = self.read(|app| {
            let key = app.link.data.as_ref()?.ready()?;
            Some(key.auth_key.clone())
        });
        if let Some(token) = key {
            self.dispatch(AppField::Link, Action::Unload);
            luggage::pack(self, false);
            let request = AuthRequest::LoginWithToken { token };
            self.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::Authenticate(request)));
        }
    }
}

async fn stored<T>(key: &'static str) -> Result<Option<T>, EnvError>
where
    T: DeserializeOwned + Send + 'static,
{
    PPlayEnv::get_storage(key).await
}

/// What was saved, whether the account still has to hear about its add-ons, and what is still to be
/// brought into it.
async fn load() -> Result<(Ctx, bool, Option<Luggage>), EnvError> {
    PPlayEnv::migrate_storage_schema().await?;
    let (
        profile,
        recent,
        other,
        streams,
        content,
        presets,
        servers,
        notifications,
        searches,
        events,
    ) = try_join!(
        stored::<Profile>(PROFILE_STORAGE_KEY),
        stored::<LibraryBucket>(LIBRARY_RECENT_STORAGE_KEY),
        stored::<LibraryBucket>(LIBRARY_STORAGE_KEY),
        stored(STREAMS_STORAGE_KEY),
        stored(CONTENT_SETTINGS_STORAGE_KEY),
        stored(STREAM_PRESETS_STORAGE_KEY),
        stored(STREAMING_SERVER_URLS_STORAGE_KEY),
        stored::<NotificationsBucket>(NOTIFICATIONS_STORAGE_KEY),
        stored(SEARCH_HISTORY_STORAGE_KEY),
        stored(DISMISSED_EVENTS_STORAGE_KEY),
    )?;
    let profile = profile.unwrap_or_default();
    let uid = profile.uid();
    let addons_unsent = uid.is_some() && stored(ADDONS_UNSENT_KEY).await? == uid;
    // The rest is worth more than this, whatever is wrong with it.
    let luggage = luggage::unpack(stored(luggage::KEY).await.unwrap_or_default(), &uid);
    let mut library = LibraryBucket::new(uid.clone(), vec![]);
    for bucket in [recent, other].into_iter().flatten() {
        library.merge_bucket(bucket);
    }
    let ctx = Ctx::new(
        profile,
        library,
        streams.unwrap_or_else(|| StreamsBucket::new(uid.clone())),
        content.unwrap_or_else(|| ContentSettingsBucket::new(uid.clone())),
        presets.unwrap_or_else(|| StreamPresetsBucket::new(uid.clone())),
        servers.unwrap_or_else(|| ServerUrlsBucket::new::<PPlayEnv>(uid.clone())),
        notifications.unwrap_or_else(|| NotificationsBucket::new::<PPlayEnv>(uid.clone(), vec![])),
        searches.unwrap_or_else(|| SearchHistoryBucket::new(uid.clone())),
        events.unwrap_or_else(|| DismissedEventsBucket::new(uid.clone())),
    );
    Ok((ctx, addons_unsent, luggage))
}

type Begun = (Runtime<PPlayEnv, App>, Receiver<RuntimeEvent<PPlayEnv, App>>);

fn begin(ctx: Ctx) -> Begun {
    let (continue_watching, mut effects) =
        ContinueWatchingPreview::new(&ctx.library, &ctx.notifications);
    let (library, more) = LibraryWithFilters::new(&ctx.library, &ctx.notifications);
    effects = effects.join(more);
    let app = App {
        ctx,
        link: Default::default(),
        continue_watching,
        board: Default::default(),
        library,
        title: Default::default(),
        addon: Default::default(),
        player: Default::default(),
        about: Default::default(),
        search: Default::default(),
        discover: Default::default(),
        calendar: Default::default(),
        following: Default::default(),
        shop: Default::default(),
        arrivals: Default::default(),
    };
    Runtime::new(app, effects.into_iter().collect(), 1000)
}
