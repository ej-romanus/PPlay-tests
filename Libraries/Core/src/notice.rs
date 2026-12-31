//! What went wrong in the background, for the app to mention.

use serde::Serialize;
use stremio_core::models::ctx::{CtxError, OtherError};
use stremio_core::runtime::msg::Event;
use stremio_core::types::api::AuthRequest;

use crate::view::explain;

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub kind: NoticeKind,
    /// The reason, from the account service or the network. English only.
    pub message: String,
    /// Why the viewer couldn't be signed in, for the app to say in its own words. `None` for what isn't
    /// known here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    NoAccount,
    WrongPassword,
    EmailTaken,
    /// The account service wasn't reached, or its answer made no sense.
    Unreached,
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
    /// The account service ended the session, such as after a changed password. The viewer is a guest now.
    SignedOut,
    Other,
}

/// What the account service answers once a session is over.
const NO_SESSION: u64 = 1;

impl Notice {
    pub(crate) fn about(event: &Event) -> Option<Notice> {
        let Event::Error { error, source } = event else { return None };
        // Everything that is asked at once is refused then. One of them ends the session here too, and that says it.
        if matches!(error, CtxError::API(error) if error.code == NO_SESSION) {
            match source.as_ref() {
                Event::UserPulledFromAPI { .. } => {
                    let (kind, message) = (NoticeKind::SignedOut, String::new());
                    return Some(Notice { kind, message, reason: None });
                }
                Event::AddonsPulledFromAPI { .. }
                | Event::AddonsPushedToAPI { .. }
                | Event::LibrarySyncWithAPIPlanned { .. }
                | Event::LibraryItemsPulledFromAPI { .. }
                | Event::LibraryItemsPushedToAPI { .. } => return None,
                _ => {}
            }
        }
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
        let reason = match source.as_ref() {
            Event::UserAuthenticated { auth_request } => why(error, auth_request),
            _ => None,
        };
        Some(Notice { kind, message, reason })
    }
}

/// The account service explains itself in sentences of its own, which can change, so only a word of them has to fit.
fn why(error: &CtxError, request: &AuthRequest) -> Option<Reason> {
    let message = match error {
        CtxError::API(error) => error.message.to_lowercase(),
        CtxError::Env(_) => return Some(Reason::Unreached),
        CtxError::Other(_) => return None,
    };
    let says = |words: &[&str]| words.iter().any(|word| message.contains(word));
    match request {
        AuthRequest::Register { .. } => says(&["already", "exists"]).then_some(Reason::EmailTaken),
        AuthRequest::Login { .. } if says(&["not found", "no user"]) => Some(Reason::NoAccount),
        // It can also be "passphrase".
        AuthRequest::Login { .. } if says(&["pass"]) => Some(Reason::WrongPassword),
        _ => None,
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

#[cfg(test)]
mod tests {
    use super::*;
    use stremio_core::runtime::EnvError;
    use stremio_core::types::api::APIError;
    use stremio_core::types::profile::GDPRConsent;

    #[test]
    fn a_refused_sign_in_has_a_reason() {
        let (email, password) = ("a@b.c".to_owned(), "secret".to_owned());
        let login = AuthRequest::Login {
            email: email.clone(),
            password: password.clone(),
            facebook: false,
        };
        let gdpr_consent = GDPRConsent { tos: true, privacy: true, marketing: false, from: None };
        let register = AuthRequest::Register { email, password, gdpr_consent };
        let said = |message: &str| CtxError::API(APIError { message: message.to_owned(), code: 9 });
        for (request, message, reason) in [
            (&login, "User not found", Some(Reason::NoAccount)),
            (&login, "Wrong password", Some(Reason::WrongPassword)),
            (&login, "wrong passphrase", Some(Reason::WrongPassword)),
            (&login, "Try again next week", None),
            (&login, "", None),
            (&register, "Email already registered", Some(Reason::EmailTaken)),
            (&register, "User exists", Some(Reason::EmailTaken)),
            // Not the one of an account that is there.
            (&register, "The password is too short", None),
        ] {
            assert_eq!(why(&said(message), request), reason, "{message}");
        }
        let lost = CtxError::Env(EnvError::Fetch("The connection was lost".to_owned()));
        assert_eq!(why(&lost, &login), Some(Reason::Unreached));
    }
}
