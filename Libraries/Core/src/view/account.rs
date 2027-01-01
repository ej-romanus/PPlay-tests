//! Who is signed in, and the code to sign in with.

use super::*;
use crate::luggage::Offer;
use crate::trakt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Account<'a> {
    pub(super) state: AccountState,
    pub(super) email: Option<&'a str>,
    /// The account's add-ons didn't load, so these are the ones on this device. They can't be
    /// changed until the account's have loaded.
    pub(super) addons_failed: bool,
    /// The account's library didn't load, so this is what the device remembers.
    pub(super) library_failed: bool,
    /// What plays is kept on Trakt too.
    pub(super) has_trakt: bool,
    /// Where the viewer connects the account to Trakt.
    pub(super) trakt_page: Option<String>,
    /// What the viewer had here as a guest and the account doesn't have. They are asked whether it
    /// shall come along.
    pub(super) luggage: Option<Offer>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum AccountState {
    Guest,
    SigningIn,
    SignedIn,
}

/// - Parameter luggage: the model doesn't hold that.
pub(crate) fn write_account(app: &App, health: &Health, luggage: Option<Offer>) -> Vec<u8> {
    json(&account(app, health, luggage))
}

fn account<'a>(app: &'a App, health: &Health, luggage: Option<Offer>) -> Account<'a> {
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
        has_trakt: trakt::is_connected(&app.ctx.profile),
        trakt_page: trakt::page(&app.ctx.profile),
        luggage,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SignInCode<'a> {
    pub(super) state: State,
    pub(super) code: Option<&'a str>,
    /// Where the code is approved, with the code filled in.
    pub(super) link: Option<&'a str>,
}

pub(super) fn sign_in_code(app: &App) -> Option<SignInCode<'_>> {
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
