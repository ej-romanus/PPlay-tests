//! A trailer on YouTube that can play inside the app.

use crate::core::Url;
use pplay_base::{Signal, kept_enum};
use std::time::Duration;

/// A trailer on YouTube that can play inside the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trailer {
    /// YouTube's own.
    pub id: String,
    /// Its page there.
    pub page: Url,
    pub name: String,
}

/// Which app it is, as YouTube gets to know it.
const APP: &str = "com.pplay.app";

impl Trailer {
    /// `None` for a page elsewhere, which opens in the browser.
    pub fn of(page: &Url, name: &str) -> Option<Trailer> {
        let host = page.host_str()?.to_lowercase();
        let id = match host.strip_prefix("www.").or_else(|| host.strip_prefix("m.")).unwrap_or(&host) {
            "youtu.be" => page.path_segments()?.rfind(|part| !part.is_empty())?.to_owned(),
            "youtube.com" => page.query_pairs().find(|(name, _)| name == "v")?.1.into_owned(),
            _ => return None,
        };
        let is_whole = (6..=20).contains(&id.len()) && id.bytes().all(|letter| letter.is_ascii_alphanumeric() || letter == b'_' || letter == b'-');
        is_whole.then(|| Trailer { id, page: page.clone(), name: name.to_owned() })
    }

    /// YouTube's player alone.
    pub fn player(&self) -> Option<Url> { Url::parse(&format!("https://www.youtube.com/embed/{}?autoplay=1&playsinline=1&rel=0", self.id)).ok() }

    /// What is asked for it with. It only plays for an app that says which one it is, as its rules for apps ask.
    pub fn header() -> (&'static str, String) { ("Referer", format!("https://{APP}")) }

    /// The page's own parts may load what they need. The page itself stays the player.
    /// - `is_page`: the page itself wants to go there, and not a part of it.
    pub fn may_go(to: &Url, is_page: bool) -> bool { !is_page || to.path().starts_with("/embed/") }
}

kept_enum!(pub enum TrailerStep { Loading = "loading", Shown = "shown", Failed = "failed" });

/// Why a page didn't come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrailerFault {
    /// Something else was asked for in its place.
    Cancelled,
    /// `Trailer::may_go` said no.
    KeptIn,
    Other,
}

/// How far YouTube's player is.
pub struct TrailerState {
    pub step: Signal<TrailerStep>,
    /// How often the viewer tried again.
    pub round: Signal<i64>,
}

impl Default for TrailerState { fn default() -> TrailerState { TrailerState { step: Signal::new(TrailerStep::Loading), round: Signal::new(0) } } }

impl TrailerState {
    /// After this long nothing comes any more.
    pub const PATIENCE: Duration = Duration::from_secs(15);

    pub fn try_again(&self) {
        self.step.set(TrailerStep::Loading);
        self.round.update(|round| *round += 1);
    }

    /// The time for it is up.
    pub fn waited(&self) { if self.step.peek() == TrailerStep::Loading { self.step.set(TrailerStep::Failed) } }

    pub fn came(&self) { self.step.set(TrailerStep::Shown) }
    pub fn fail(&self, fault: TrailerFault) { if TrailerState::is_lost(fault) { self.step.set(TrailerStep::Failed) } }

    /// Whether the player is gone, or was only told not to go somewhere else.
    pub fn is_lost(fault: TrailerFault) -> bool { fault == TrailerFault::Other }
}
