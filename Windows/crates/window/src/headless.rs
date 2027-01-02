//! A window that nobody sees. It offers what the real one does, so that pages and the player can be tried on Linux: a test sends it events,
//! lets time pass, and looks at what the app asked of the system.
//!
//! ```ignore
//! let window = Window::open(&opening, |window| Box::new(Main::new(window))).unwrap();
//! headless::play(&window, [Event::KeyDown { key: Key::Space, repeats: false, mods: Mods::default() }]);
//! headless::pass(Duration::from_millis(300));         // as many pictures as the display would show
//! assert!(headless::asked().contains(&Asked::Link("https://…".into())));
//! ```

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use accesskit::TreeUpdate;
use pplay_base::{clock, exec};
use pplay_draw::{Rect, Size, point, rect, size};

use crate::{App, Awake, Cursor, Display, Event, FileWish, Kind, Media, Note, Opening, Opens, Place, System, TaskButton, Zone, place};

/// What the app wanted of the system.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Link(String), Share(String), File(PathBuf), Files { title: String, folders: bool }, Save { name: Option<String> }, Note(Note), DropNote(String), Awake(Awake),
    Registers(Vec<String>),
    /// Of a window: minimized, brought to the front, being moved by the pointer.
    Minimized, Front, Moving,
}

struct Inner {
    id: usize,
    app: RefCell<Option<Box<dyn App>>>,
    later: RefCell<VecDeque<Event>>,
    wants_frame: Cell<bool>,
    frames: Cell<u64>,
    /// In the screen's pixels.
    frame: Cell<Rect>,
    /// The same before it filled the screen or was maximized.
    before: Cell<Rect>,
    scale: Cell<f64>,
    least: Size,
    kind: Kind,
    shape: Cell<Option<f64>>,
    is_visible: Cell<bool>, is_maximized: Cell<bool>, fills: Cell<bool>, is_focused: Cell<bool>, is_hidden: Cell<bool>, is_closed: Cell<bool>,
    title: RefCell<String>,
    cursor: Cell<Cursor>,
    typing: Cell<Option<Rect>>,
    progress: Cell<Option<f64>>,
    media: RefCell<Option<Media>>,
    buttons: RefCell<Vec<TaskButton>>,
    listens: Cell<bool>,
    tree: RefCell<Vec<TreeUpdate>>,
}

#[derive(Clone)]
pub struct Window(Rc<Inner>);

impl PartialEq for Window { fn eq(&self, other: &Window) -> bool { Rc::ptr_eq(&self.0, &other.0) } }

struct Desk {
    windows: RefCell<Vec<Window>>, next: Cell<usize>, quits: Cell<bool>, asked: RefCell<Vec<Asked>>, clip: RefCell<Option<String>>, notes: RefCell<Vec<Note>>,
    system: RefCell<System>, display: RefCell<Display>, answers: RefCell<VecDeque<Vec<PathBuf>>>,
}

thread_local! {
    static DESK: Desk = Desk {
        windows: RefCell::default(), next: Cell::new(1), quits: Cell::new(false), asked: RefCell::default(), clip: RefCell::default(),
        notes: RefCell::default(),
        system: RefCell::new(System { reduces_motion: false, ..System::default() }), answers: RefCell::default(),
        display: RefCell::new(Display { size: size(1920.0, 1080.0), scale: 1.0, hertz: 60.0, is_hdr: false, max_full: 250.0, max_part: 250.0,
            min: 0.2, white: 80.0,
                                        name: "Nobody's".into() }),
    };
}

fn note_down(asked: Asked) { DESK.with(|desk| desk.asked.borrow_mut().push(asked)) }
fn windows() -> Vec<Window> { DESK.with(|desk| desk.windows.borrow().clone()) }

impl Window {
    pub fn share(&self, page: &str, _name: &str) { note_down(Asked::Share(page.into())) }
    pub fn open(opening: &Opening, make: impl FnOnce(&Window) -> Box<dyn App>) -> Result<Window, String> {
        let (scale, space) = DESK.with(|desk| { let display = desk.display.borrow(); (display.scale, display.space()) });
        let least = size(opening.least.w * scale, opening.least.h * scale);
        let usual = place::middle(size(opening.size.w * scale, opening.size.h * scale), space);
        let frame = opening.place.map_or(usual, |kept| place::seen(kept, &[space], least));
        let window = Window(Rc::new(Inner {
            id: DESK.with(|desk| desk.next.replace(desk.next.get() + 1)), app: RefCell::default(), later: RefCell::default(),
            wants_frame: Cell::new(true), frames: Cell::new(0),
            frame: Cell::new(frame), before: Cell::new(frame), scale: Cell::new(scale), least, kind: opening.kind, shape: Cell::new(opening.shape),
            is_visible: Cell::new(true), is_maximized: Cell::new(false), fills: Cell::new(false), is_focused: Cell::new(opening.kind == Kind::Main),
            is_hidden: Cell::new(false),
            is_closed: Cell::new(false), title: RefCell::new(opening.title.clone()), cursor: Cell::default(), typing: Cell::default(),
            progress: Cell::default(),
            media: RefCell::default(), buttons: RefCell::default(), listens: Cell::new(false), tree: RefCell::default(),
        }));
        if let Some(shape) = opening.shape { window.fit(shape) }
        if opening.is_maximized { window.set_maximized(true) }
        window.0.later.borrow_mut().clear();
        let app = make(&window);
        *window.0.app.borrow_mut() = Some(app);
        DESK.with(|desk| desk.windows.borrow_mut().push(window.clone()));
        window.catch_up();
        Ok(window)
    }

    pub fn id(&self) -> usize { self.0.id }
    pub fn handle(&self) -> isize { 0 }
    pub fn kind(&self) -> Kind { self.0.kind }

    pub fn size(&self) -> Size { let (frame, scale) = (self.0.frame.get(), self.0.scale.get()); size(frame.w / scale, frame.h / scale) }
    pub fn scale(&self) -> f64 { self.0.scale.get() }
    pub fn pixels(&self) -> (u32, u32) { let frame = self.0.frame.get(); (frame.w as u32, frame.h as u32) }

    pub fn ask_for_frame(&self) { self.0.wants_frame.set(true) }
    pub fn pace_with(&self, _ready: Option<isize>) {}
    pub fn skipped(&self) {}

    pub fn display(&self) -> Display { DESK.with(|desk| desk.display.borrow().clone()) }
    pub fn space(&self) -> Rect { DESK.with(|desk| desk.display.borrow().space()) }

    pub fn show(&self) { self.0.is_visible.set(true); self.ask_for_frame() }
    pub fn hide(&self) { self.0.is_visible.set(false) }
    pub fn is_visible(&self) -> bool { self.0.is_visible.get() }
    pub fn is_hidden(&self) -> bool { self.0.is_hidden.get() }
    pub fn is_focused(&self) -> bool { self.0.is_focused.get() }

    pub fn close(&self) {
        if self.0.is_closed.replace(true) { return }
        self.0.is_visible.set(false);
        DESK.with(|desk| desk.windows.borrow_mut().retain(|window| window != self));
        self.catch_up();
    }

    pub fn minimize(&self) { note_down(Asked::Minimized); self.0.is_hidden.set(true); self.tell(Event::Hidden(true)); }

    pub fn bring_to_front(&self) {
        note_down(Asked::Front);
        self.show();
        if self.0.is_hidden.replace(false) { self.tell(Event::Hidden(false)); }
        if !self.0.is_focused.replace(true) { self.tell(Event::Focused(true)); }
    }

    pub fn set_maximized(&self, on: bool) {
        if self.0.is_maximized.replace(on) == on || self.0.fills.get() { return }
        if on { self.0.before.set(self.0.frame.get()) }
        self.put(if on { self.space() } else { self.0.before.get() });
    }
    pub fn is_maximized(&self) -> bool { self.0.is_maximized.get() && !self.0.fills.get() }

    pub fn fill_screen(&self, on: bool) {
        if self.0.fills.replace(on) == on { return }
        if on && !self.0.is_maximized.get() { self.0.before.set(self.0.frame.get()) }
        let all = DESK.with(|desk| { let display = desk.display.borrow(); rect(0.0, 0.0, display.size.w * display.scale, display.size.h * display.scale) });
        self.put(if on { all } else if self.0.is_maximized.get() { self.space() } else { self.0.before.get() });
    }
    pub fn fills_screen(&self) -> bool { self.0.fills.get() }

    pub fn place(&self) -> Place {
        let is_maximized = self.0.is_maximized.get();
        Place { rect: if is_maximized || self.0.fills.get() { self.0.before.get() } else { self.0.frame.get() }, is_maximized }
    }

    pub fn move_to(&self, to: Rect) { if !self.0.fills.get() && !self.0.is_maximized.get() { self.put(to) } }

    pub fn fit(&self, shape: f64) {
        if !place::can_fit(shape) || self.0.fills.get() { return }
        let frame = self.0.frame.get();
        if self.0.kind == Kind::Small {
            self.0.shape.set(Some(shape));
            let height = (frame.w / shape).round();
            return self.put(rect(frame.x, frame.max_y() - height, frame.w, height))
        }
        self.0.is_maximized.set(false);
        self.put(place::shaped(frame, shape, self.space(), self.0.least));
    }

    pub fn set_shape(&self, shape: Option<f64>) { self.0.shape.set(shape) }
    pub fn start_moving(&self) { note_down(Asked::Moving) }

    pub fn set_title(&self, title: &str) { *self.0.title.borrow_mut() = title.into() }
    pub fn set_cursor(&self, cursor: Cursor) { self.0.cursor.set(cursor) }
    pub fn set_typing(&self, caret: Option<Rect>) { self.0.typing.set(caret) }
    pub fn set_progress(&self, share: Option<f64>) { self.0.progress.set(share) }
    pub fn set_task_buttons(&self, buttons: &[TaskButton]) { *self.0.buttons.borrow_mut() = buttons.to_vec() }
    pub fn set_media(&self, media: Option<Media>) { *self.0.media.borrow_mut() = media }

    pub fn tell_tree(&self, tree: impl FnOnce() -> TreeUpdate) { if self.0.listens.get() { self.0.tree.borrow_mut().push(tree()) } }
    pub fn is_read(&self) -> bool { self.0.listens.get() }

    // MARK: For tests

    pub fn title(&self) -> String { self.0.title.borrow().clone() }
    pub fn cursor(&self) -> Cursor { self.0.cursor.get() }
    pub fn typing(&self) -> Option<Rect> { self.0.typing.get() }
    pub fn progress(&self) -> Option<f64> { self.0.progress.get() }
    pub fn media(&self) -> Option<Media> { self.0.media.borrow().clone() }
    pub fn task_buttons(&self) -> Vec<TaskButton> { self.0.buttons.borrow().clone() }
    /// How many pictures it has drawn.
    pub fn frames(&self) -> u64 { self.0.frames.get() }
    pub fn is_closed(&self) -> bool { self.0.is_closed.get() }
    pub fn zone(&self, x: f64, y: f64) -> Zone { self.0.app.borrow().as_ref().map_or(Zone::Content, |app| app.zone(point(x, y))) }

    /// A screen reader begins to listen. Returns everything it was told.
    pub fn listen(&self) -> Vec<TreeUpdate> {
        if !self.0.listens.replace(true) {
            let first = self.0.app.borrow_mut().as_mut().and_then(|app| app.tree(self));
            self.0.tree.borrow_mut().extend(first);
        }
        std::mem::take(&mut *self.0.tree.borrow_mut())
    }

    /// Something happens in the window. Returns whether the app used it.
    pub fn send(&self, event: Event) -> bool {
        match &event { Event::Focused(on) => self.0.is_focused.set(*on), Event::Hidden(on) => self.0.is_hidden.set(*on), _ => {} }
        self.tell(event)
    }

    /// Gives it another size, in points.
    pub fn resize(&self, to: Size) {
        let (frame, scale) = (self.0.frame.get(), self.0.scale.get());
        self.put(rect(frame.x, frame.y, to.w * scale, to.h * scale))
    }

    /// Draws a picture if one was asked for.
    pub fn draw(&self) -> bool {
        if !self.0.is_visible.get() || self.0.is_hidden.get() || self.0.is_closed.get() || !self.0.wants_frame.replace(false) { return false }
        self.0.frames.set(self.0.frames.get() + 1);
        if let Some(app) = self.0.app.borrow_mut().as_mut() { app.frame(self) }
        self.catch_up();
        true
    }

    fn put(&self, to: Rect) {
        let before = self.0.frame.replace(to);
        if before.size() != to.size() { self.ask_for_frame(); self.tell(Event::Resized { size: self.size(), scale: self.scale() }); }
    }

    fn tell(&self, event: Event) -> bool {
        let used = match self.0.app.try_borrow_mut() {
            Ok(mut app) => match app.as_mut() { Some(app) => app.event(self, event), None => { self.0.later.borrow_mut().push_back(event); return false } },
            Err(_) => { self.0.later.borrow_mut().push_back(event); return false }
        };
        self.catch_up();
        used
    }

    /// What came while the app was busy.
    fn catch_up(&self) {
        loop {
            let Ok(mut app) = self.0.app.try_borrow_mut() else { return };
            if self.0.is_closed.get() { let gone = app.take(); drop(app); drop(gone); return }
            let Some(app) = app.as_mut() else { return };
            let event = self.0.later.borrow_mut().pop_front();
            let Some(event) = event else { return };
            app.event(self, event);
        }
    }
}

impl Display { fn space(&self) -> Rect { rect(0.0, 0.0, self.size.w * self.scale, (self.size.h - 40.0) * self.scale) } }

// MARK: What tests do

/// Sends events one after the other, and runs what they lead to.
pub fn play(window: &Window, events: impl IntoIterator<Item = Event>) { for event in events { window.send(event); exec::run_due(); window.draw(); } }

/// Time passes, with as many pictures as the display would show and the app asks for.
pub fn pass(time: Duration) {
    let step = Duration::from_secs_f64(1.0 / DESK.with(|desk| desk.display.borrow().hertz));
    let until = clock::now() + time;
    loop {
        exec::run_due();
        for window in windows() { window.draw(); }
        let left = until.saturating_duration_since(clock::now());
        if left.is_zero() { return }
        clock::turn(step.min(left));
    }
}

/// What the app wanted of the system since this was last called.
pub fn asked() -> Vec<Asked> { DESK.with(|desk| std::mem::take(&mut *desk.asked.borrow_mut())) }

/// What the viewer picks in the next dialog. Without it, a dialog is cancelled.
pub fn answer(paths: Vec<PathBuf>) { DESK.with(|desk| desk.answers.borrow_mut().push_back(paths)) }

pub fn set_system(system: System) { DESK.with(|desk| *desk.system.borrow_mut() = system); for window in windows() { window.tell(Event::System); } }

pub fn set_display(display: Display) {
    DESK.with(|desk| *desk.display.borrow_mut() = display.clone());
    for window in windows() {
        let scale = window.0.scale.replace(display.scale);
        if scale != display.scale {
            let (frame, by) = (window.0.frame.get(), display.scale / scale);
            window.0.frame.set(rect(frame.x, frame.y, frame.w * by, frame.h * by));
            window.tell(Event::Resized { size: window.size(), scale: display.scale });
        }
        window.tell(Event::Displays);
    }
}

// MARK: What the system offers

/// Runs until [`quit`], with pictures at the display's pace.
pub fn run(start: impl FnOnce()) {
    DESK.with(|desk| desk.quits.set(false));
    start();
    while !DESK.with(|desk| desk.quits.get()) {
        exec::run_due();
        let mut drew = false;
        for window in windows() { drew |= window.draw(); }
        exec::wait(if drew { Duration::from_millis(16) } else { Duration::from_secs(1) });
    }
    for window in windows() { window.close() }
}

pub fn quit() { DESK.with(|desk| desk.quits.set(true)) }
pub fn claim(_name: &str, _links: &[String]) -> bool { true }
pub fn system() -> System { DESK.with(|desk| desk.system.borrow().clone()) }
pub fn stay_awake(what: Awake) { note_down(Asked::Awake(what)) }

pub fn copy(text: &str) { DESK.with(|desk| *desk.clip.borrow_mut() = Some(text.into())) }
pub fn copy_privately(text: &str) { copy(text) }
pub fn pasted() -> Option<String> { DESK.with(|desk| desk.clip.borrow().clone()) }

pub fn open_link(link: &str) { note_down(Asked::Link(link.into())) }
pub fn show_file(path: &Path) { note_down(Asked::File(path.into())) }

pub fn ask_for_files(_window: &Window, wish: FileWish) -> impl Future<Output = Vec<PathBuf>> + 'static {
    note_down(Asked::Files { title: wish.title, folders: wish.folders });
    async { exec::yield_now().await; DESK.with(|desk| desk.answers.borrow_mut().pop_front()).unwrap_or_default() }
}

pub fn ask_where_to_save(_window: &Window, wish: FileWish) -> impl Future<Output = Option<PathBuf>> + 'static {
    note_down(Asked::Save { name: wish.name });
    async { exec::yield_now().await; DESK.with(|desk| desk.answers.borrow_mut().pop_front()).and_then(|paths| paths.into_iter().next()) }
}

pub fn ask_for_colour(_window: &Window, _start: &str) -> impl Future<Output = Option<String>> + 'static { async { None } }

pub fn register(opens: &Opens) -> impl Future<Output = bool> + 'static {
    note_down(Asked::Registers([opens.links.clone(), opens.files.clone()].concat()));
    async { true }
}
pub fn unregister() -> impl Future<Output = ()> + 'static { async {} }

pub fn notes_allowed() -> impl Future<Output = bool> + 'static { async { true } }

pub fn notes_waiting() -> impl Future<Output = Vec<String>> + 'static {
    async { DESK.with(|desk| desk.notes.borrow().iter().filter(|note| note.at.is_some()).map(|note| note.id.clone()).collect()) }
}

pub fn put_note(note: Note) -> impl Future<Output = bool> + 'static {
    note_down(Asked::Note(note.clone()));
    DESK.with(|desk| { let mut notes = desk.notes.borrow_mut(); notes.retain(|old| old.id != note.id); notes.push(note); });
    async { true }
}

pub fn drop_note(id: &str) -> impl Future<Output = ()> + 'static {
    note_down(Asked::DropNote(id.into()));
    DESK.with(|desk| desk.notes.borrow_mut().retain(|old| old.id != id));
    async {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Key, Mods};

    #[derive(Default)]
    struct Seen { events: Vec<String>, frames: usize }

    struct Page { seen: Rc<RefCell<Seen>> }

    impl App for Page {
        fn event(&mut self, window: &Window, event: Event) -> bool {
            self.seen.borrow_mut().events.push(format!("{event:?}").split([' ', '(']).next().unwrap().into());
            match event {
                // What this leads to must wait until this is done.
                Event::KeyDown { key: Key::F(11), .. } => {
                    window.fill_screen(!window.fills_screen());
                    self.seen.borrow_mut().events.push("done".into());
                    true
                }
                Event::KeyDown { key: Key::Escape, .. } => { window.close(); true }
                Event::Text(text) => { let window = window.clone(); exec::spawn(async move { window.set_title(&text); window.ask_for_frame(); }); true }
                _ => false,
            }
        }
        fn frame(&mut self, _: &Window) { self.seen.borrow_mut().frames += 1 }
        fn zone(&self, at: pplay_draw::Point) -> Zone { if at.y < 52.0 { Zone::Caption } else { Zone::Content } }
    }

    fn opening() -> Opening {
        Opening {
            kind: Kind::Main, title: "PPlay".into(), size: size(1280.0, 800.0), least: size(800.0, 500.0), place: None, is_maximized: false,
            shape: None, waits: true
        }
    }
    fn key(key: Key) -> Event { Event::KeyDown { key, repeats: false, mods: Mods::default() } }

    #[test]
    fn a_window_from_first_to_last() {
        let seen = Rc::new(RefCell::new(Seen::default()));
        let window = Window::open(&opening(), |_| Box::new(Page { seen: seen.clone() })).unwrap();
        assert_eq!(window.place().rect, rect(320.0, 120.0, 1280.0, 800.0));
        pass(Duration::from_millis(100));
        assert_eq!(seen.borrow().frames, 1, "only what was asked for");
        play(&window, [key(Key::F(11))]);
        assert_eq!(window.size(), size(1920.0, 1080.0));
        assert_eq!(seen.borrow().events, ["KeyDown", "done", "Resized"]);
        assert_eq!(window.place().rect, rect(320.0, 120.0, 1280.0, 800.0), "where it will be again");
        play(&window, [key(Key::F(11)), Event::Text("Film".into())]);
        assert_eq!((window.size(), window.title().as_str()), (size(1280.0, 800.0), "Film"));
        assert_eq!(seen.borrow().frames, 4);
        window.fit(2.39);
        assert_eq!(window.size(), size(1280.0, 536.0));
        assert_eq!(window.zone(5.0, 5.0), Zone::Caption);
        play(&window, [key(Key::Escape)]);
        assert!(window.is_closed());
        assert_eq!(Rc::strong_count(&seen), 1, "the app is gone with its window");
    }

    #[test]
    fn what_the_app_asks_of_the_system() {
        let window = Window::open(&opening(), |_| Box::new(Page { seen: Rc::default() })).unwrap();
        answer(vec!["/films/one.mkv".into()]);
        let wish = || FileWish { title: "Open".into(), ..FileWish::default() };
        assert_eq!(exec::run_until(ask_for_files(&window, wish())), [PathBuf::from("/films/one.mkv")]);
        assert!(exec::run_until(ask_for_files(&window, wish())).is_empty());
        open_link("https://example.com");
        assert_eq!(asked().last(), Some(&Asked::Link("https://example.com".into())));
        let note = |id: &str, at| Note { id: id.into(), at, ..Note::default() };
        for note in [note("one", Some(5.0)), note("two", None), note("one", Some(6.0))] { assert!(exec::run_until(put_note(note))); }
        assert_eq!(exec::run_until(notes_waiting()), ["one"]);
    }

    #[test]
    fn it_runs_until_it_is_told_to_stop() {
        run(|| {
            let window = Window::open(&opening(), |_| Box::new(Page { seen: Rc::default() })).unwrap();
            exec::spawn(async move { exec::millis(20).await; assert!(window.frames() > 0); quit(); });
        });
        assert!(windows().is_empty());
    }
}
