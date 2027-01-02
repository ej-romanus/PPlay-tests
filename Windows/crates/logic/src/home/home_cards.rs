//! What the viewer should know first, above the rows, and what is there instead of them.

use super::{EndlessRows, HomeKind, ShelfState};
use crate::core::Core;
use pplay_base::{Settings, tr};
use std::time::Duration;

/// The cards above the rows, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeCard {
    /// The account's add-ons didn't load. Its button asks again.
    AddonsFailed,
    /// A newer version. Its words belong to that.
    Update,
    /// Something goes on elsewhere. The same.
    Elsewhere,
    /// Its button leads to the downloads.
    Offline,
    /// Points to what nobody can guess. Its button leads to the tips, and it can be closed.
    Gestures,
}

impl HomeCard {
    pub fn all(state: ShelfState, can_play: bool, core: &Core) -> Vec<HomeCard> {
        let (is_offline, is_loading) = (core.is_offline.get(), state == ShelfState::Loading);
        // The card without a connection says enough.
        let has_failed = !can_play && !is_loading && !is_offline && core.account.with(|account| account.addons_failed);
        [
            (HomeCard::AddonsFailed, has_failed), (HomeCard::Update, !is_loading), (HomeCard::Elsewhere, !is_loading && can_play),
            (HomeCard::Offline, is_offline && state == ShelfState::Showing),
            (HomeCard::Gestures, state == ShelfState::Showing && GesturesCard::turn() == GesturesTurn::Due),
        ].into_iter().filter(|(_, is_there)| *is_there).map(|(card, _)| card).collect()
    }

    /// Its title, what stands below that, and its button. `None` for those that come from elsewhere.
    pub fn words(self) -> Option<[String; 3]> {
        match self {
            HomeCard::AddonsFailed => Some([tr!("Your add-ons didn’t load"), tr!("Films play again once your account answers."), tr!("Try again")]),
            HomeCard::Offline => Some([tr!("You’re offline"), tr!("These are the rows from last time."), tr!("Downloads")]),
            HomeCard::Gestures => Some([tr!("Good to know"), tr!("Space pauses, the arrows skip."), tr!("All tips")]),
            HomeCard::Update | HomeCard::Elsewhere => None,
        }
    }
}

/// For the first launch, when nothing can play yet.
pub struct StartCard;

impl StartCard {
    pub fn text(has_account: bool) -> String {
        if has_account { tr!("You can browse now. Films and series play once you add an add-on that has them.") }
        else { tr!("You can browse now. Films and series play once you add an add-on that has them, or sign in to bring yours.") }
    }

    /// The second button: a link of an add-on, or the account.
    pub fn other(has_account: bool) -> String { if has_account { tr!("I have a link") } else { tr!("Sign in") } }
}

/// Points to the gestures that nobody can guess, once, after the first film.
pub struct GesturesCard;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GesturesTurn {
    /// Nothing was watched here yet.
    Waiting = 0,
    Due = 1,
    Done = 2,
}

impl GesturesCard {
    pub const KEY: &'static str = "TipsCard";

    pub fn turn() -> GesturesTurn {
        match Settings::int(GesturesCard::KEY) { Some(0) => GesturesTurn::Waiting, Some(1) => GesturesTurn::Due, _ => GesturesTurn::Done }
    }

    /// The viewer closed it or went to the tips.
    pub fn end() { Settings::set(GesturesCard::KEY, GesturesTurn::Done as i64) }

    /// Call this once the core is ready. Whoever watched something with an earlier version knows their way.
    pub fn begin(has_watched: bool) {
        if !Settings::has(GesturesCard::KEY) { Settings::set(GesturesCard::KEY, if has_watched { GesturesTurn::Done } else { GesturesTurn::Waiting } as i64) }
    }

    /// A film was closed after so long.
    pub fn watched(time: Duration) {
        if GesturesCard::turn() == GesturesTurn::Waiting && time >= Duration::from_secs(120) { Settings::set(GesturesCard::KEY, GesturesTurn::Due as i64) }
    }
}

/// Why there is nothing on Home, and what helps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeLack {
    /// There is nothing of the kind that was chosen alone. An add-on helps.
    Missing(HomeKind),
    /// The downloads are there, and it can be tried again.
    Offline,
    /// It can be tried again.
    Failed,
    /// An add-on helps.
    Empty,
}

impl HomeLack {
    /// - `missing`: the kind that was chosen alone, when there is nothing of it.
    /// - `endless`: the rows that Home makes by itself, if it does.
    pub fn of(state: ShelfState, can_play: bool, missing: Option<HomeKind>, endless: Option<&EndlessRows>) -> Option<HomeLack> {
        match state {
            ShelfState::Loading => None,
            ShelfState::Showing => missing.map(HomeLack::Missing),
            ShelfState::Offline => Some(HomeLack::Offline),
            ShelfState::Failed => Some(HomeLack::Failed),
            // The card above says the same when nothing can play either. And where Home fills itself there is something to show.
            ShelfState::Empty => (can_play && endless.is_none_or(|endless| endless.rows().is_empty() && !endless.has_more())).then_some(HomeLack::Empty),
        }
    }

    /// Its title, and what stands below that.
    pub fn words(self) -> (String, String) {
        match self {
            HomeLack::Missing(HomeKind::Films) => (tr!("No films here yet"), tr!("None of your add-ons has rows of films for Home.")),
            HomeLack::Missing(HomeKind::Series) => (tr!("No series here yet"), tr!("None of your add-ons has rows of series for Home.")),
            HomeLack::Offline => (tr!("You’re offline"), tr!("Your rows come in as soon as you’re online again.")),
            HomeLack::Failed => (tr!("Home didn’t load"), tr!("None of your add-ons gave an answer. They may be busy, or your connection may be weak.")),
            HomeLack::Empty => (tr!("Nothing to show yet"), tr!("None of your add-ons has rows of films or series for Home.")),
        }
    }
}
