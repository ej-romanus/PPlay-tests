//! From when the app starts until it ends. Ported from `App/Mac/PPlayMac.swift`.

use std::cell::Cell;
use std::time::Duration;

use pplay_ui::host::{First, Host, Show};
use pplay_window::{Button, Event, Kind, Opening, Window};

use crate::prelude::*;
use crate::shell::{StartView, get_link};

use super::films::film_hears;
#[cfg(windows)]
use super::films::prepare_films;

/// What `pplay.exe` does.
pub fn run() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    Settings::with_arguments(&arguments);
    #[cfg(debug_assertions)]
    if let Some(folder) = super::demo_pictures::asked_pictures(&arguments) { return super::demo_pictures::take_pictures(&folder) }
    // What Explorer or another app asks for comes without a dash before it.
    let links: Vec<String> = arguments.iter().enumerate().filter(|(at, one)| !one.starts_with('-') && (*at == 0 || !arguments[at - 1].starts_with('-'))).map(|(_, one)| one.clone()).collect();
    let name = if cfg!(debug_assertions) { "PPlay Debug" } else { "PPlay" };
    if !pplay_window::claim(name, &links) { return }
    pplay_window::run(move || {
        prepare();
        if let Err(problem) = open_window() { log::error!("no window: {problem}"); return pplay_window::quit() }
        Core::shared().start();
        for link in &links { get_link(link) }
    });
}

/// What has to be there before anything is drawn.
pub(super) fn prepare() {
    pplay_text::prepare();
    let system = pplay_window::system();
    pplay_base::AppLanguage::from_system(&system.languages, &system.region, system.uses_24_hours);
    pplay_text::set_language(pplay_base::AppLanguage::code());
    Lettering::load();
    Places::shared().set_motion(Some(Rc::new(GrowingPages)));
}

fn open_window() -> Result<Window, String> {
    let kept = MainWindow::kept_place();
    let opening = Opening {
        kind: Kind::Main, title: "PPlay".into(), size: MainWindow::USUAL, least: MainWindow::LEAST, place: kept.map(|kept| kept.0), is_maximized: kept.is_some_and(|kept| kept.1),
        shape: None, waits: true,
    };
    Window::open(&opening, |window| {
        MainWindow::shared().found(window);
        let host = Host::new(window, show(window), first(), |_| StartView.el());
        #[cfg(debug_assertions)]
        if let Some(steps) = Settings::text("do") { return Box::new(super::rehearsal::Rehearsal::new(host, window, &steps)) }
        Box::new(host)
    })
}

/// Every event comes here before it goes to what is under the pointer.
fn first() -> First {
    let is_ending = Cell::new(false);
    Box::new(move |window, event| {
        let main = MainWindow::shared();
        tell_hall(event);
        if film_hears(event) { return true }
        match event {
            Event::Resized { .. } => { main.look(window); false }
            Event::Focused(is) => {
                main.focus(*is);
                if *is { Core::shared().returned() }
                false
            }
            Event::Hidden(is) => { main.hide(*is); false }
            Event::System => { main.ask_system(); false }
            // The button on the side of a mouse goes back as in a browser.
            Event::Press { button: Button::Back, .. } if main.can_go_back() => { Places::shared().go_back(); true }
            Event::FilesOver { paths, .. } => can_take_files(paths),
            Event::FilesDropped { paths, .. } => { take_files(paths); true }
            Event::Open(link) => { if link.is_empty() { main.show() } else { main.show(); get_link(link) } true }
            Event::Closing | Event::Ending => {
                main.keep_place();
                if is_ending.replace(true) { return true }
                end(window, matches!(event, Event::Ending));
                true
            }
            _ => false,
        }
    })
}

fn can_take_files(paths: &[std::path::PathBuf]) -> bool {
    let endings = pplay_logic::open::FilmFile::endings();
    paths.iter().any(|path| {
        let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or_default().to_ascii_lowercase();
        endings.contains(&ext.as_str()) || ext == "plist"
    })
}

fn take_files(paths: &[std::path::PathBuf]) {
    let endings = pplay_logic::open::FilmFile::endings();
    let Some(first) = paths.first() else { return };
    let ext = first.extension().and_then(|ext| ext.to_str()).unwrap_or_default().to_ascii_lowercase();
    if ext == "plist" {
        let file = first.clone();
        spawn(async move { let _ = blocking(move || pplay_logic::settings::SettingsFile::take(&file)).await; });
    } else if endings.contains(&ext.as_str()) {
        crate::shell::play_file(first.clone());
    }
}

/// The last position still has to reach the account.
/// - `is_last`: the computer shuts down, and waits only a moment.
fn end(window: &Window, is_last: bool) {
    window.hide();
    Stage::shared().close();
    #[cfg(windows)]
    pplay_player::windows::put_all_back();
    Settings::flush();
    if Core::shared().phase.peek() != Phase::Ready { return pplay_window::quit() }
    let saved = Core::shared().save(Duration::from_secs(if is_last { 2 } else { 5 }));
    spawn(async move { saved.await; Settings::flush(); pplay_window::quit() });
}

/// Draws the window, and lends it to films.
#[cfg(windows)]
fn show(window: &Window) -> Show {
    // What an app that ended in the middle of a film may have left behind.
    pplay_player::windows::repair();
    let hall = match pplay_player::windows::Hall::open(window) {
        Ok(hall) => hall,
        Err(problem) => { log::error!("nothing can be drawn: {problem}"); return Box::new(|_, _| false) }
    };
    let maker = hall.clone();
    prepare_films(Rc::new(move || maker.player()));
    HALL.set(Some(hall.clone()));
    Box::new(move |_, scene| hall.show(scene))
}

#[cfg(windows)]
thread_local! { static HALL: std::cell::RefCell<Option<Rc<pplay_player::windows::Hall>>> = const { std::cell::RefCell::new(None) }; }

/// Films follow the window, its display and how the computer saves power.
#[cfg(windows)]
fn tell_hall(event: &Event) {
    let Some(hall) = HALL.with_borrow(Clone::clone) else { return };
    match event { Event::Displays => hall.displays_changed(), Event::Resized { .. } | Event::System | Event::Focused(_) | Event::Sleeping(false) => hall.look(), _ => {} }
}
#[cfg(not(windows))]
fn tell_hall(_: &Event) {}

/// A window that nobody sees.
#[cfg(not(windows))]
fn show(_: &Window) -> Show { Box::new(|_, _| true) }
