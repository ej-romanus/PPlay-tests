//! Who is signed in, or the way to sign in.

use std::time::Duration;

use pplay_base::sleep;

use crate::account::SignInPage;
use crate::prelude::*;

/// Who is signed in, or the way to sign in.
pub struct AccountPage { pub go_back: Option<Act> }

impl View for AccountPage {
    fn body(&self, _: &mut Cx) -> El {
        let (state, go_back) = (Core::shared().account.get().state, self.go_back.clone());
        let back = go_back.clone();
        let page = if state == AccountState::SignedIn { SignedInPage { go_back }.el() } else { SignInPage { leave: go_back.unwrap_or_else(|| Rc::new(|| {})) }.el() };
        page.on_change(state, move |_, now| if *now == AccountState::SignedIn && Places::shared().came_from().is_some() { if let Some(back) = &back { back() } })
    }
}

struct SignedInPage { go_back: Option<Act> }

impl View for SignedInPage {
    fn body(&self, cx: &mut Cx) -> El {
        let core = Core::shared();
        let (account, asks_to_sign_out, danger) = (core.account.get(), cx.state(|| false), cx.theme().danger());
        let sign_out = ThemeButton::new(ButtonLook::Quiet).fills().button(move || asks_to_sign_out.set(true), text(tr!("Sign out")).fg(danger));
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Account"), els![
            card(els![info_line(tr!("Signed in as"), account.email.clone().unwrap_or_default())]),
            account.addons_failed.then(|| problem(tr!("Your add-ons didn’t load"), tr!("These are the ones on this device. You can change them once your account’s have loaded."))),
            account.library_failed.then(|| problem(tr!("Your library didn’t load"), tr!("This is what the device remembers."))),
            card(els![row_line(tr!("Sync with your account")).icon(Icon::Refresh).opens(false).button(|| core.refresh())]),
            remark(tr!("Your add-ons, library and progress are the same in every app that uses this account.")),
            TraktCard {}.el(),
            sign_out.in_margins().dialog(asks_to_sign_out.bind(), || Dialog::new(tr!("Sign out?")).message(tr!("Your library stays in your account and leaves this device."))
                .button(tr!("Sign out"), ButtonRole::Destructive, || Core::shared().send(CoreCommand::SignOut {}))),
        ]) }.el()
    }
}

fn problem(title: String, words: String) -> El { message(Icon::Info, title, words).in_margins() }

/// Keeps what is watched on Trakt too. The account does that itself, once the viewer has connected the two in the browser.
struct TraktCard {}

impl View for TraktCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, is_connecting) = (Core::shared(), cx.state(|| false));
        let (account, connects) = (core.account.get(), is_connecting.get());
        let lines = if account.has_trakt {
            els![info_line("Trakt", tr!("Connected")), rule(), row_line(tr!("Disconnect Trakt")).icon(Icon::Close).opens(false).button(|| core.send(CoreCommand::LeaveTrakt {}))]
        } else {
            let connect = move || {
                let Some(page) = core.account.peek().trakt_page.clone() else { return };
                open_url(&page);
                is_connecting.set(true);
            };
            els![row_line(tr!("Connect Trakt")).icon(Icon::Stats).value(if connects { tr!("Waiting for you") } else { String::new() }).button(connect).disabled(account.trakt_page.is_none())]
        };
        // The browser doesn't say when it is done, so this asks.
        let wait = move || async move {
            if !is_connecting.peek() { return }
            for _ in 0..200 {
                sleep(Duration::from_secs(3)).await;
                if core.account.peek().has_trakt { core.send(CoreCommand::AddTraktLists {}); break }
                core.send(CoreCommand::AskAboutTrakt {});
            }
            is_connecting.set(false);
        };
        vstack(20.0, els![
            card(lines).task_id(connects, wait),
            remark(if account.has_trakt { tr!("What you watch is added to your history on Trakt. Its lists are among your add-ons.") }
                else if connects { tr!("Sign in to Trakt in the browser, and come back here.") }
                else { tr!("Keeps a history of what you watch on Trakt. Your account passes it on.") }),
        ]).align(H::Leading)
    }
}
