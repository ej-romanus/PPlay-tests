//! What a guest set up, on its way into the account that they sign in to.
//!
//! The core puts the account's add-ons and library in the place of the guest's. So they are packed
//! before that, and brought in once everything the account has is here.

use std::sync::MutexGuard;

use futures::FutureExt;
use serde::{Deserialize, Serialize};
use stremio_core::constants::OFFICIAL_ADDONS;
use stremio_core::runtime::msg::{Action, ActionCtx, Event};
use stremio_core::runtime::Env;
use stremio_core::types::addon::Descriptor;
use stremio_core::types::library::LibraryItem;
use stremio_core::types::profile::UID;

use crate::core::Core;
use crate::env::PPlayEnv;
use crate::model::{App, AppField, Arrivals};
use crate::view;

/// Kept, so that quitting before the viewer has answered loses nothing.
pub(crate) const KEY: &str = "pplay_luggage";

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Luggage {
    addons: Vec<Descriptor>,
    items: Vec<LibraryItem>,
    /// Whose account it goes into. `None` until they are signed in.
    owner: UID,
    /// The viewer said yes, or the account is new and there is nothing to ask.
    is_wanted: bool,
    /// An add-on is on its way to the account. The next one waits, because each time the whole list
    /// is sent, and the one that arrives last counts.
    #[serde(skip)]
    is_sending: bool,
}

/// How much of it the account doesn't have.
#[derive(Serialize, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    addons: usize,
    titles: usize,
}

fn held(core: &Core) -> MutexGuard<'_, Option<Luggage>> {
    core.luggage.lock().unwrap_or_else(|held| held.into_inner())
}

fn save(core: &Core, luggage: Option<&Luggage>) {
    // If this can't be saved, neither can what it goes into, and that gives a notice.
    core.exec.save(PPlayEnv::set_storage(KEY, luggage).map(|_| ()));
}

fn forget(core: &Core) -> bool {
    let was_there = held(core).take().is_some();
    if was_there {
        save(core, None);
    }
    was_there
}

/// What was left from the last time. A guest still has everything, so there it is only a copy.
pub(crate) fn unpack(luggage: Option<Luggage>, uid: &UID) -> Option<Luggage> {
    let mut luggage = luggage?;
    // PPlay can have been stopped right after signing in.
    luggage.owner = luggage.owner.or_else(|| uid.clone());
    (uid.is_some() && luggage.owner == *uid).then_some(luggage)
}

/// Call this before signing in.
pub(crate) fn pack(core: &Core, is_new: bool) {
    let packed = core.read(|app| {
        let profile = &app.ctx.profile;
        if profile.auth.is_some() {
            return None;
        }
        let is_own = |addon: &&Descriptor| {
            !OFFICIAL_ADDONS.iter().any(|one| one.transport_url == addon.transport_url)
        };
        let addons: Vec<_> = profile.addons.iter().filter(is_own).cloned().collect();
        let is_theirs = |item: &&LibraryItem| !item.removed || item.temp && has_begun(item);
        let items: Vec<_> = app.ctx.library.items.values().filter(is_theirs).cloned().collect();
        let is_empty = addons.is_empty() && items.is_empty();
        let luggage = Luggage { addons, items, owner: None, is_wanted: is_new, is_sending: false };
        (!is_empty).then_some(luggage)
    });
    match packed {
        Some(packed) => {
            save(core, Some(&packed));
            *held(core) = Some(packed);
        }
        None => _ = forget(core),
    }
}

/// - Returns: whether the account has to be shown again.
pub(crate) fn hear(core: &Core, event: &Event) -> bool {
    let (event, failed) = match event {
        Event::Error { source, .. } => (source.as_ref(), true),
        event => (event, false),
    };
    match event {
        // They are still a guest, with everything they had.
        Event::UserAuthenticated { .. } if failed => forget(core),
        Event::UserLoggedOut { .. } => forget(core),
        // The last thing that is said about a sign-in.
        Event::UserLibraryMissing { .. } => {
            let mut luggage = held(core);
            let Some(luggage) = luggage.as_mut().filter(|it| it.owner.is_none()) else {
                return false;
            };
            luggage.owner = core.read(|app| app.ctx.profile.uid());
            save(core, Some(luggage));
            if !failed {
                core.health.library_is_whole();
            }
            true
        }
        // It is there, or it was refused before anything was sent.
        Event::AddonsPushedToAPI { .. } => arrived(core),
        Event::AddonInstalled { .. } if failed => arrived(core),
        _ => false,
    }
}

fn arrived(core: &Core) -> bool {
    held(core).iter_mut().for_each(|luggage| luggage.is_sending = false);
    false
}

/// The viewer's answer.
pub(crate) fn bring(core: &Core) {
    if let Some(luggage) = held(core).as_mut() {
        luggage.is_wanted = true;
        save(core, Some(luggage));
    }
}

pub(crate) fn leave(core: &Core) {
    forget(core);
}

/// What the viewer is asked about. `None` when there is nothing to ask, or not yet.
pub(crate) fn offer(core: &Core) -> Option<Offer> {
    let luggage = held(core);
    let luggage = luggage.as_ref().filter(|luggage| !luggage.is_wanted)?;
    core.read(|app| {
        let offer = luggage.offer(app);
        (is_ready(core, app, luggage) && offer.addons + offer.titles > 0).then_some(offer)
    })
}

/// Before both are here, the account's own would be overwritten.
fn is_ready(core: &Core, app: &App, luggage: &Luggage) -> bool {
    let profile = &app.ctx.profile;
    luggage.owner.is_some()
        && luggage.owner == profile.uid()
        && !profile.addons_locked
        && core.health.has_whole_library()
}

enum Next {
    Titles(Vec<LibraryItem>),
    Addon(Box<Descriptor>),
}

/// Brings in what is wanted, one step at a time. Call this after every change.
pub(crate) fn carry(core: &Core) {
    let next = {
        let mut held = held(core);
        let Some(luggage) = held.as_mut().filter(|luggage| !luggage.is_sending) else { return };
        let next = core.read(|app| {
            if !is_ready(core, app, luggage) {
                return None;
            }
            if !luggage.is_wanted {
                let offer = luggage.offer(app);
                return (offer.addons + offer.titles == 0).then_some(None);
            }
            let items: Vec<_> = luggage.items.drain(..).filter_map(|it| joined(app, it)).collect();
            if !items.is_empty() {
                return Some(Some(Next::Titles(items)));
            }
            luggage.addons.retain(|addon| view::addon_at(&app.ctx, &addon.transport_url).is_none());
            let next = (!luggage.addons.is_empty()).then(|| luggage.addons.remove(0));
            Some(next.map(|addon| Next::Addon(Box::new(addon))))
        });
        let Some(next) = next else { return };
        luggage.is_sending = matches!(next, Some(Next::Addon(_)));
        if next.is_none() {
            *held = None;
        }
        save(core, held.as_ref());
        next
    };
    match next {
        None => return core.app.changed(view::View::Account.bit()),
        Some(Next::Titles(items)) => {
            core.dispatch(AppField::Arrivals, Arrivals::load(items));
            // The account gets them all at once.
            core.health.expect_library();
            core.dispatch(AppField::Ctx, Action::Ctx(ActionCtx::SyncLibraryWithAPI));
        }
        Some(Next::Addon(addon)) => {
            core.dispatch(None, Action::Ctx(ActionCtx::InstallAddon(*addon)));
        }
    }
    core.announce();
}

impl Luggage {
    fn offer(&self, app: &App) -> Offer {
        let is_new = |addon: &&Descriptor| view::addon_at(&app.ctx, &addon.transport_url).is_none();
        let items = self.items.iter().filter(|item| joined(app, (*item).clone()).is_some());
        Offer { addons: self.addons.iter().filter(is_new).count(), titles: items.count() }
    }
}

fn has_begun(item: &LibraryItem) -> bool {
    item.state.time_offset > 0 || item.state.times_watched > 0
}

/// A guest's title as the account keeps it from now on. `None` if that has it already, and nobody was
/// further since.
fn joined(app: &App, ours: LibraryItem) -> Option<LibraryItem> {
    let Some(theirs) = app.ctx.library.items.get(&ours.id) else {
        return Some(LibraryItem { mtime: PPlayEnv::now(), ..ours });
    };
    // What was only added counts as watched at that moment.
    let is_newer = has_begun(&ours) && ours.state.last_watched > theirs.state.last_watched;
    if !is_newer && (!theirs.removed || ours.removed) {
        return None;
    }
    let mut item = theirs.clone();
    item.removed = theirs.removed && ours.removed;
    item.temp = item.removed;
    item.mtime = PPlayEnv::now();
    let state = &mut item.state;
    if is_newer {
        state.last_watched = ours.state.last_watched;
        state.time_offset = ours.state.time_offset;
        state.duration = ours.state.duration;
        state.video_id = ours.state.video_id;
        state.time_watched = ours.state.time_watched;
        state.flagged_watched = ours.state.flagged_watched;
    }
    // The account knows which episodes were watched over the years.
    state.watched = state.watched.take().or(ours.state.watched);
    state.times_watched = state.times_watched.max(ours.state.times_watched);
    state.overall_time_watched =
        state.overall_time_watched.saturating_add(ours.state.overall_time_watched);
    Some(item)
}
