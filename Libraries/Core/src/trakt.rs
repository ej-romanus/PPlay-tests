//! Tells Trakt what plays, for those who connected it to their account.
//!
//! The account service holds the connection to Trakt and passes on to it what the core says about
//! playback. The service's own apps say it among their statistics. PPlay keeps none, so it sends
//! these few events alone, and only for accounts with Trakt.

use std::sync::atomic::{AtomicU64, Ordering};

use futures::FutureExt;
use serde_json::{json, Value};
use stremio_core::runtime::msg::Event;
use stremio_core::runtime::Env;
use stremio_core::types::api::{fetch_api, APIRequest, APIResult, SuccessResponse};
use stremio_core::types::profile::Profile;

use crate::core::Core;
use crate::env::PPlayEnv;

static NUMBER: AtomicU64 = AtomicU64::new(1);

pub(crate) fn is_connected(profile: &Profile) -> bool {
    profile.has_trakt::<PPlayEnv>()
}

/// What Trakt offers as an add-on is there already.
pub(crate) fn has_lists(profile: &Profile) -> bool {
    let is_trakt = |url: &str| url.starts_with("https://www.strem.io/trakt/addon/");
    profile.addons.iter().any(|addon| is_trakt(addon.transport_url.as_str()))
}

/// Where the viewer lets Trakt and the account know each other.
pub(crate) fn page(profile: &Profile) -> Option<String> {
    Some(format!("https://www.strem.io/trakt/auth/{}", profile.uid()?))
}

/// What the account service is told, if this event is one for Trakt.
fn message(event: &Event) -> Option<Value> {
    let (name, player) = match event {
        // The first time. After a pause it is the next one.
        Event::PlayerPlaying { context, .. } => ("playerPlaying", context),
        Event::TraktPlaying { context } => ("traktPlaying", context),
        Event::TraktPaused { context } => ("traktPaused", context),
        _ => return None,
    };
    // Nothing had been opened, so there is nothing to say about it.
    player.id.as_ref()?;
    let mut message = json!({
        "eventName": name,
        "eventTime": PPlayEnv::now().timestamp_millis(),
        "eventNumber": NUMBER.fetch_add(1, Ordering::Relaxed),
        "app": { "appType": "pplay" },
        "player": player,
    });
    if let Event::PlayerPlaying { load_time, .. } = event {
        message["loadTime"] = json!(load_time);
    }
    Some(message)
}

/// Sends it at once and only once: later it would no longer be true.
pub(crate) fn pass_on(core: &Core, event: &Event) {
    let Some(message) = message(event) else { return };
    let key = core.read(|app| {
        let profile = &app.ctx.profile;
        is_connected(profile).then(|| profile.auth_key().cloned()).flatten()
    });
    let Some(auth_key) = key else { return };
    let request = APIRequest::Events { auth_key, events: vec![message] };
    let sent = fetch_api::<PPlayEnv, _, _, APIResult<SuccessResponse>>(&request);
    core.exec.run(sent.map(|_| ()));
}
