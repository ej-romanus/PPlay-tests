//! The made-up account and add-ons of scripts/demo, for looking at the screens. The launch argument `-demo http://127.0.0.1:7777` turns them on.

use super::{AccountState, Core, CoreCommand, CoreKey, CoreNetwork, Phase, Url};
use pplay_base::net::{self, Ask, Cache};
use pplay_base::{Settings, Signal, exec, places, shared, spawn};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Demo {
    /// The demo's viewer is signed in, or there is none. Before that only a guest's add-ons are there, and they have no sources.
    pub has_viewer: Signal<bool>,
}

shared!(Demo);

#[derive(Deserialize)]
struct Viewer { email: Option<String>, password: Option<String> }

impl Demo {
    fn new() -> Demo { Demo { has_viewer: Signal::new(Demo::server().is_none()) } }

    pub fn is_on() -> bool { Demo::server().is_some() || std::env::args().any(|argument| argument == "-demo") }

    pub fn folder() -> PathBuf { places::kept().join("Demo") }

    /// The demo server, or `None` without that argument.
    pub fn server() -> Option<&'static Url> {
        static SERVER: OnceLock<Option<Url>> = OnceLock::new();
        SERVER.get_or_init(|| {
            // Tests can't give the app arguments, only variables.
            let address = std::env::args().skip_while(|argument| argument != "-demo").nth(1).or_else(|| std::env::var("PPLAY_DEMO").ok())?;
            Url::parse(&address).ok().filter(|base| base.host_str().is_some())
        }).as_ref()
    }

    /// The core for -demo, or `None` without that argument. It keeps to a folder of its own, which `-demoReset YES` empties
    /// first. Whoever asks for it has it sign in with [`Demo::sign_in`].
    pub(super) fn core() -> Option<Core> {
        let base = Demo::server()?;
        net::send_all_to(Some(base.clone()));
        let folder = Demo::folder();
        if Settings::bool("demoReset").unwrap_or(false) { let _ = std::fs::remove_dir_all(&folder); }
        // By then it is the shared one.
        spawn(async {
            Demo::sign_in(Core::shared()).await;
            Demo::shared().has_viewer.set(true);
        });
        Some(Core::with(folder.join("Core"), CoreNetwork::plain(), || CoreKey::current().map_err(|problem| problem.to_string())))
    }

    /// Signs in by itself, unless the server is for a guest.
    pub async fn sign_in(core: &'static Core) {
        while core.phase.peek() == Phase::Starting { exec::millis(20).await }
        if core.phase.peek() != Phase::Ready || core.account.peek_with(|account| account.state != AccountState::Guest) { return }
        let Some(address) = Demo::server().and_then(|base| base.join("demo.json").ok()) else { return };
        let Ok(answer) = net::fetch(Ask::get(address).cache(Cache::Ignore)).await else { return };
        let Some(Viewer { email: Some(email), password: Some(password) }) = answer.json() else { return };
        core.send(CoreCommand::SignIn { email, password });
        // A minute at most, so that a page still opens when the server refuses.
        for _ in 0..1200 {
            if core.account.peek_with(|account| account.state == AccountState::SignedIn) { return }
            exec::millis(50).await;
        }
    }
}
