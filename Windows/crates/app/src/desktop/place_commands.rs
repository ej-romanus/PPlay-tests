//! The keys that lead to the pages. The Swift app has them in the menu bar, which a window on Windows doesn't have: what else is in those menus
//! is in the menu of the viewer's picture, and in Settings.

use pplay_window::FileWish;

use crate::prelude::*;

/// Behind everything in the window. None of them does anything while a film or a sheet is over the pages.
#[track_caller]
pub fn place_commands() -> El {
    part(|_| {
        let window = MainWindow::shared();
        if !window.shows_pages() { return empty() }
        let places = Places::shared();
        let go = |letter: char, act: fn(&'static Places)| empty().on_shortcut(Shortcut::ctrl(letter), move || act(Places::shared()));
        let mut keys = els![
            go(',', |places| places.choose(Place::Settings)),
            go('o', |_| open_file()),
            go('l', |places| places.open(SettingsStep::Link)),
            go('f', |places| places.find()),
            go('r', |_| Core::shared().refresh()),
            go('d', |places| places.open(SettingsStep::Downloads)),
            empty().on_shortcut(Shortcut::new(Key::F(5)), || Core::shared().refresh()),
        ];
        if !places.is_at_start(places.current()) {
            keys.push(go('[', |places| places.go_back()));
            keys.push(empty().on_shortcut(Shortcut::new(Key::Left).with_alt(), || Places::shared().go_back()));
            keys.push(empty().on_shortcut(Shortcut::new(Key::BrowserBack), || Places::shared().go_back()));
        }
        // The same order as in the bar at the top.
        let all = TopChoice::ALL.into_iter().chain([TopChoice::Place(Place::Addons), TopChoice::Place(Place::Settings)]);
        keys.extend(all.enumerate().map(|(index, choice)| {
            empty().on_shortcut(Shortcut::ctrl(char::from(b'1' + index as u8)), move || Places::shared().choose_top(choice)).id(("place", index))
        }));
        zstack(keys).accessibility_hidden(true)
    })
}

/// Asks for a film of the viewer's own.
pub fn open_file() {
    let Some(window) = MainWindow::shared().window() else { return };
    let wish = FileWish {
        title: tr!("Open File…"),
        kinds: vec![(tr!("Films"), pplay_logic::open::FilmFile::endings().into_iter().map(str::to_owned).collect())],
        ..FileWish::default()
    };
    let asked = pplay_window::ask_for_files(&window, wish);
    spawn(async move { if let Some(file) = asked.await.into_iter().next() { crate::shell::play_file(file) } });
}
