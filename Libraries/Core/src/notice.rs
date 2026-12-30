//! What went wrong in the background, for the app to mention.

use serde::Serialize;
use stremio_core::models::ctx::{CtxError, OtherError};
use stremio_core::runtime::msg::Event;

use crate::view::explain;

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub kind: NoticeKind,
    /// The reason, from the account service or the network. English only.
    pub message: String,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NoticeKind {
    SignInFailed,
    AddonsNotLoaded,
    AddonNotChanged,
    /// It changed on this device only. The next refresh tries again.
    AddonsNotSent,
    LibraryNotLoaded,
    ProgressNotSent,
    NotStored,
    Other,
}

impl Notice {
    pub(crate) fn about(event: &Event) -> Option<Notice> {
        let Event::Error { error, source } = event else { return None };
        let kind = match source.as_ref() {
            Event::UserAuthenticated { .. } => NoticeKind::SignInFailed,
            Event::AddonsPulledFromAPI { .. } | Event::UserAddonsLocked { .. } => {
                NoticeKind::AddonsNotLoaded
            }
            Event::AddonInstalled { .. }
            | Event::AddonUninstalled { .. }
            | Event::TraktAddonFetched { .. }
            | Event::AddonUpgraded { .. } => NoticeKind::AddonNotChanged,
            Event::AddonsPushedToAPI { .. } => NoticeKind::AddonsNotSent,
            Event::LibrarySyncWithAPIPlanned { .. }
            | Event::LibraryItemsPulledFromAPI { .. }
            | Event::UserLibraryMissing { .. } => NoticeKind::LibraryNotLoaded,
            Event::LibraryItemsPushedToAPI { .. } => NoticeKind::ProgressNotSent,
            Event::ProfilePushedToStorage { .. }
            | Event::LibraryItemsPushedToStorage { .. }
            | Event::StreamsPushedToStorage { .. } => NoticeKind::NotStored,
            _ => NoticeKind::Other,
        };
        // A guest has no account to ask, which is not a problem to report.
        if matches!(error, CtxError::Other(OtherError::UserNotLoggedIn)) {
            return None;
        }
        match source.as_ref() {
            // Signing out worked here, whatever the account service thinks of it.
            Event::SessionDeleted { .. } => return None,
            // Asked for at every start, and nothing is missing without it.
            Event::UserPulledFromAPI { .. } if matches!(error, CtxError::Env(_)) => return None,
            _ => {}
        }
        let message = match error {
            CtxError::API(error) => error.message.clone(),
            CtxError::Env(error) => explain(error),
            CtxError::Other(error) => plain(error),
        };
        Some(Notice { kind, message })
    }
}

/// The core's own words are for developers.
fn plain(error: &OtherError) -> String {
    match error {
        OtherError::AddonAlreadyInstalled => "It is already there.",
        OtherError::AddonNotInstalled => "It is no longer there.",
        OtherError::AddonIsProtected => "It belongs to every account and can't be changed.",
        OtherError::AddonConfigurationRequired => "It has to be set up on its own page first.",
        OtherError::UserAddonsAreLocked => {
            "The add-ons in your account haven't loaded yet. Try again once you are connected."
        }
        OtherError::LibraryItemNotFound => "It is no longer in your library.",
        error => return error.message(),
    }
    .to_owned()
}
