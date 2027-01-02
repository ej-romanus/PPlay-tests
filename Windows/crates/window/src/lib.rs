//! The window on the screen, and what Windows has to say to it. The words here are the same everywhere; `win32` is Windows' side, and
//! `headless` is a window that nobody sees, for tests and for Linux. Both offer the same: [`Window`], [`run`] and the functions below it.
//!
//! An app is an [`App`] for each window. All of it lives on one thread, which sleeps until there is something to do:
//!
//! ```ignore
//! if !pplay_window::claim("PPlay", &links) { return }          // another copy runs already, and has the links now
//! pplay_window::run(|| {
//!     Window::open(&opening, |window| Box::new(Main::new(window))).expect("a window");
//! });
//! ```
//!
//! While an app is in `event` or `frame`, what its calls to the window lead to (such as `Resized`) waits until it is done, so an app is never
//! called twice at once. The same goes for tasks of `pplay_base`: they run between events.

use std::path::PathBuf;
use std::sync::Arc;

use pplay_draw::{Point, Rect, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods { pub shift: bool, pub ctrl: bool, pub alt: bool, pub win: bool }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Button { #[default] Left, Right, Middle, Back, Forward }

/// What points. A finger has no place while it doesn't touch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pointer { #[default] Mouse, Touch(u32), Pen }

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A key with a letter, digit or sign on it, as the keyboard's layout has it without Shift, in small letters.
    Char(char),
    Space, Enter, Escape, Tab, Backspace, Delete, Insert, Left, Right, Up, Down, Home, End, PageUp, PageDown, F(u8), Menu,
    /// The keys that keyboards and headphones have for films and music.
    PlayPause, Play, Pause, Stop, Next, Previous, VolumeUp, VolumeDown, Mute, BrowserBack, BrowserForward, BrowserSearch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelPhase {
    /// One notch of a wheel, or a part of one.
    Notch,
    /// Two fingers on a trackpad: they touch it, move, let go, and then it may roll on by itself.
    Began, Moved, Ended, Rolling,
}

#[derive(Clone, Debug)]
pub enum Event {
    Move { at: Point, pointer: Pointer, mods: Mods },
    /// The pointer left the window.
    Leave,
    /// - `clicks`: 2 for a double click.
    Press { at: Point, button: Button, clicks: u32, pointer: Pointer, mods: Mods },
    Release { at: Point, button: Button, pointer: Pointer, mods: Mods },
    /// The system took the pointer away in the middle of something.
    Cancel { pointer: Pointer },
    /// In points, positive when the page's content should move right or down. A notch is 3 lines of 40 points in all, or what the
    /// viewer has set.
    Wheel { at: Point, dx: f64, dy: f64, phase: WheelPhase, mods: Mods },
    /// Two fingers on a trackpad or a screen. `by` is how much larger since the last one.
    Pinch { at: Point, by: f64 },
    KeyDown { key: Key, repeats: bool, mods: Mods },
    KeyUp { key: Key, mods: Mods },
    /// Typed text, also what an input method finished.
    Text(String),
    /// What an input method has so far, and where its caret is, in bytes. Empty when it stops.
    Composing { text: String, caret: usize },
    Resized { size: Size, scale: f64 },
    /// It became the one that gets the keys, or not.
    Focused(bool),
    /// Nobody can see it, because it is minimised or covered by everything.
    Hidden(bool),
    /// The viewer wants to close it. Nothing happens unless the app closes it.
    Closing,
    /// Files are held over the window, and then dropped or taken away.
    FilesOver { at: Point, paths: Vec<PathBuf> },
    FilesGone,
    FilesDropped { at: Point, paths: Vec<PathBuf> },
    /// A link such as stremio://… or a file, given to PPlay by another app, or a link dropped onto the window. Empty when PPlay was only
    /// started once more, which brings it to the front.
    Open(String),
    /// Something of [`System`] changed.
    System,
    /// The displays changed: another one, its size, HDR, or how often it draws.
    Displays,
    /// The computer goes to sleep, or woke up.
    Sleeping(bool),
    /// The computer shuts down or the viewer signs out. What isn't kept when this returns is lost.
    Ending,
    /// The system's media controls want the film to be at this second.
    PlayFrom(f64),
    /// What a screen reader wants done with a view. See [`App::tree`].
    Act(accesskit::ActionRequest),
}

/// What is under the pointer, for the parts of the frame that the app draws itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zone { #[default] Content, /// Moves the window.
    Caption, Minimize, Maximize, Close }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor { #[default] Arrow, Hand, Text, Across, Down, Grab, Grabbing, Busy, Forbidden, /// None at all, over a film.
    Hidden }

/// What the viewer has set for all apps, and what the computer is doing.
#[derive(Clone, Debug, PartialEq)]
pub struct System {
    pub reduces_motion: bool,
    pub reduces_transparency: bool,
    pub high_contrast: bool,
    pub is_dark: bool,
    /// 1 to 2.25, from the setting for the size of text.
    pub text_scale: f64,
    pub on_battery: bool,
    /// 0 to 1, `None` without a battery.
    pub battery: Option<f64>,
    pub saves_energy: bool,
    /// How long between two clicks of a double click, in seconds.
    pub double_click: f64,
    /// In the order the viewer likes them, such as "de-DE".
    pub languages: Vec<String>,
    /// The region's own way to write dates and numbers, such as "en-GB".
    pub region: String,
    pub uses_24_hours: bool,
    /// Someone hears what is on the screen, so nothing on it may go away by itself.
    pub reads_aloud: bool,
}

impl Default for System {
    fn default() -> Self {
        System { reduces_motion: false, reduces_transparency: false, high_contrast: false, is_dark: true, text_scale: 1.0, on_battery: false, battery: None,
                 saves_energy: false, double_click: 0.5, languages: vec!["en-US".into()], region: "en-US".into(), uses_24_hours: false, reads_aloud: false }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    /// Of all of it, in points of this display.
    pub size: Size,
    pub scale: f64,
    pub hertz: f64,
    pub is_hdr: bool,
    /// In nits: what the whole screen can show, what a small part can, the darkest, and what Windows shows white at.
    pub max_full: f64, pub max_part: f64, pub min: f64, pub white: f64,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// With PPlay's own frame: no title bar, but Windows' shadow, corners, snapping and moving.
    #[default] Main,
    /// A small one over all others, without anything around it, that keeps its shape: the film in the corner.
    Small,
}

#[derive(Clone, Debug)]
pub struct Opening { pub kind: Kind, pub title: String, pub size: Size, pub least: Size, /// Where it was, in the screen's pixels.
    pub place: Option<Rect>, pub is_maximized: bool, /// Width by height, for a window that keeps its shape.
    pub shape: Option<f64>, /// Shown only once its first picture is there.
    pub waits: bool }

/// What is asked in a dialog of the system's.
#[derive(Clone, Debug, Default)]
pub struct FileWish { pub title: String, pub folders: bool, pub many: bool, /// "Videos" and ["mkv", "mp4"].
    pub kinds: Vec<(String, Vec<String>)>, /// For saving: the name to begin with.
    pub name: Option<String> }

/// What a window shows, and what happens in it. There is one for each window, and it goes away with it.
pub trait App {
    /// Something happened. Returns whether it was used: if not, the system does with it what it usually does. A key that was used doesn't
    /// come as [`Event::Text`] as well, and files can only be dropped where [`Event::FilesOver`] was used.
    fn event(&mut self, window: &Window, event: Event) -> bool;

    /// Draw one picture now, and present it. It comes once for each [`Window::ask_for_frame`], when the screen can take it. If there was
    /// nothing to present after all, say so with [`Window::skipped`].
    fn frame(&mut self, window: &Window);

    /// What is at this place. It is asked whenever the pointer moves, so it has to be quick. A press on [`Zone::Caption`] moves the window
    /// and isn't told. On the three buttons, `Move`, `Press` and `Release` come as anywhere else, and the window does what the button says
    /// when it is let go there.
    fn zone(&self, _at: Point) -> Zone { Zone::Content }

    /// Everything that is on the screen, in words, for a screen reader that has just begun to listen. From then on, tell it what changes
    /// with [`Window::tell_tree`].
    fn tree(&mut self, _window: &Window) -> Option<accesskit::TreeUpdate> { None }
}

/// Where a window is, to be kept for the next time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place { /// In the screen's pixels, while it is neither maximized nor fills the screen.
    pub rect: Rect, pub is_maximized: bool }

/// What may not go to sleep by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Awake { #[default] Nothing, /// The computer, for a download. Its screen may.
    Computer, /// The screen too, for a film. The processor isn't slowed down to save energy either.
    Screen }

/// The film that plays, for the system's own controls: above the volume, on the lock screen, on headphones. What is pressed there comes back as
/// [`Event::KeyDown`] with [`Key::Play`], [`Key::Pause`], [`Key::Stop`], [`Key::Next`] or [`Key::Previous`], and as [`Event::PlayFrom`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub title: String,
    /// Under the title, such as "S1 E2, Night Shift".
    pub detail: String,
    /// A JPEG or PNG file. The system makes it smaller by itself.
    pub picture: Option<Arc<[u8]>>,
    pub is_playing: bool,
    /// In seconds. The system counts on by itself, so it only needs to hear of changes.
    pub time: f64, pub length: f64, pub speed: f64,
    pub has_next: bool, pub has_previous: bool,
}

/// A button under the small picture of the window in the taskbar. It comes back as [`Event::KeyDown`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskButton { /// [`Key::Play`], [`Key::Pause`], [`Key::Next`] or [`Key::Previous`], which is also its picture.
    pub key: Key, pub name: String, pub is_on: bool }

/// A message from the system.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    /// A new one with the same name takes the place of the old one.
    pub id: String,
    pub title: String,
    pub text: String,
    /// In seconds since 1970. `None` for at once.
    pub at: Option<f64>,
    /// A link of PPlay's own, such as "pplay:downloads". It comes as [`Event::Open`] when the message is clicked, also if PPlay has to start
    /// for it (then it is in the command line). Needs [`register`].
    pub opens: String,
}

/// What PPlay can open, for the system's list of apps.
#[derive(Clone, Debug, Default)]
pub struct Opens { /// Such as "stremio" and "magnet".
    pub links: Vec<String>, /// Endings of files, such as "mkv".
    pub files: Vec<String>, /// What such a file is called in Explorer, such as "Film".
    pub file_name: String }

/// How far a wheel moves a page for each line that the viewer has set, in points. Usually a notch is three of them.
pub const LINE: f64 = 40.0;

pub use accesskit;

pub mod place;

#[cfg(windows)]
pub mod win32;
#[cfg(windows)]
use win32 as side;
#[cfg(not(windows))]
pub mod headless;
#[cfg(not(windows))]
use headless as side;

pub use side::{
    Window, ask_for_colour, ask_for_files, ask_where_to_save, claim, copy, copy_privately, drop_note, notes_allowed, notes_waiting, open_link, pasted, put_note, quit, register,
    run, show_file, stay_awake, system, unregister,
};
