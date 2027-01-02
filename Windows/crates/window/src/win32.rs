//! Windows' side: the window, and the loop of its thread.
//!
//! The thread sleeps in one place, [`Office::rest`], until there is a message, a task of `pplay_base` is due, or the swap chain of a window that
//! wants a picture can take one. Before a picture is drawn, everything the viewer did up to then is read, so it is as fresh as it can be.
//! When nothing moves, nothing wakes it.
//!
//! Windows has loops of its own, while a window is moved or a menu is open. They don't come by here, so then the same work is done by
//! messages and timers, see [`Office::deep`].
//!
//! All `unsafe` here is the same kind: calls into Windows with handles that this thread made and owns, and pointers to values on the stack that
//! outlive the call. Where it is more than that, a word says why it holds.
//!
//! What the frame, the full screen and the input methods have to do for Windows follows GPUI's window (see NOTICE).

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::mem::size_of;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use accesskit::TreeUpdate;
use pplay_base::{clock, exec};
use pplay_draw::{Point, Rect, Size, point, rect, size};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DWMWINDOWATTRIBUTE, DwmFlush, DwmGetWindowAttribute, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{HMONITOR, ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, GetCurrentThreadId, RegisterWaitForSingleObject, SetWaitableTimer, TIMER_ALL_ACCESS,
    UnregisterWait, UnregisterWaitEx, WT_EXECUTEINWAITTHREAD, WT_EXECUTEONLYONCE, WaitForSingleObject,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, s, w};

use crate::{App, Display, Event, Kind, Opening};

mod cover;
mod frame;
mod input;
mod media;
mod shell;
mod system;
mod taskbar;
mod trackpad;

pub use shell::{ask_for_colour, ask_for_files, ask_where_to_save, claim, copy, copy_privately, open_link, pasted, register, show_file, unregister};
pub use media::{drop_note, notes_allowed, notes_waiting, put_note};
pub use system::{stay_awake, system};

/// Another thread has something for this one.
const WM_KNOCK: u32 = WM_APP + 1;
/// The swap chain can take a picture. Only in Windows' own loops.
const WM_READY: u32 = WM_APP + 2;
const WM_START_MOVING: u32 = WM_APP + 3;
const WM_CLOSE_NOW: u32 = WM_APP + 4;
/// For the timers of Windows' own loops.
const TIMER_FRAME: usize = 1;
const TIMER_TASKS: usize = 2;

/// A swap chain that says nothing for so long has lost its display, or the app presented nothing. It is asked for a picture anyway.
const PATIENCE: Duration = Duration::from_millis(150);

/// Why nobody can see a window.
pub(crate) mod hidden {
    pub const MINIMIZED: u8 = 1;
    pub const COVERED: u8 = 2;
    pub const DARK: u8 = 4;
    pub const LOCKED: u8 = 8;
    pub const ELSEWHERE: u8 = 16;
}

pub(crate) struct Inner {
    hwnd: Cell<HWND>,
    kind: Kind,
    /// In points.
    least: Size,
    app: RefCell<Option<Box<dyn App>>>,
    /// What came while the app was busy.
    later: RefCell<VecDeque<Event>>,
    /// Where the pointer is now. It is told just before the next picture, or before whatever else happens.
    held: RefCell<Option<Event>>,
    is_closing: Cell<bool>,

    wants_frame: Cell<bool>,
    /// The swap chain said that it can take a picture, and hasn't got one since.
    is_ready: Cell<bool>,
    /// What says so. Null when the app has none to give.
    ready: Cell<HANDLE>,
    /// Another thread waits for it at the moment, and then sends [`WM_READY`].
    watched: Cell<HANDLE>,
    since: Cell<Option<Instant>>,
    last: Cell<Instant>,
    /// How long the display shows a picture.
    period: Cell<Duration>,

    scale: Cell<f64>,
    /// In pixels, without the frame.
    pixels: Cell<(u32, u32)>,
    told: Cell<(u32, u32, f64)>,
    monitor: Cell<HMONITOR>,
    hidden: Cell<u8>,
    /// Waits for its first picture.
    is_cloaked: Cell<bool>,
    is_focused: Cell<bool>,
    full: RefCell<Option<frame::Before>>,
    /// The place it gets is right, whatever Windows thinks of its scale.
    is_placing: Cell<bool>,
    shape: Cell<Option<f64>>,
    pull: Cell<Option<crate::place::Edges>>,
    is_moving: Cell<bool>,
    glide: exec::TaskSlot,

    input: input::Input,
    trackpad: RefCell<Option<Rc<trackpad::Trackpad>>>,
    taskbar: taskbar::Taskbar,
    reader: RefCell<Option<accesskit_windows::Adapter>>,
    is_read: Cell<bool>,
}

/// A window. Another one of these is the same window.
#[derive(Clone)]
pub struct Window(pub(crate) Rc<Inner>);

impl PartialEq for Window { fn eq(&self, other: &Window) -> bool { Rc::ptr_eq(&self.0, &other.0) } }

/// What all windows of the thread share. Its own window is never seen: it hears what Windows tells every app, and what later copies of PPlay say.
pub(crate) struct Office {
    hwnd: HWND,
    windows: RefCell<Vec<Window>>,
    quits: Cell<bool>,
    /// How many of Windows' own loops this thread is in.
    depth: Cell<u32>,
    knock: Arc<Knock>,
    /// Wakes the thread to a fraction of a millisecond. Windows' other ways are only good to 15.
    timer: HANDLE,
    /// The last key press was used, so no letter should come of it.
    is_key_used: Cell<bool>,
    state: system::State,
    cover: cover::Cover,
    media: media::Controls,
}

struct Knock { hwnd: isize, thread: u32, is_deep: AtomicBool, is_sent: AtomicBool }

impl Knock {
    fn knock(&self) {
        // The thread's own work is seen before it sleeps, except in Windows' loops.
        if !self.is_deep.load(Ordering::Relaxed) && unsafe { GetCurrentThreadId() } == self.thread { return }
        if self.is_sent.swap(true, Ordering::AcqRel) { return }
        // SAFETY: a number is sent to a window. If that is gone, nothing happens.
        if unsafe {
            PostMessageW(Some(HWND(self.hwnd as *mut c_void)), WM_KNOCK, WPARAM(0), LPARAM(0))
        }.is_err() { self.is_sent.store(false, Ordering::Release) }
    }
}

thread_local! { static OFFICE: OnceCell<Rc<Office>> = const { OnceCell::new() }; }

pub(crate) fn office() -> Rc<Office> { OFFICE.with(|office| office.get_or_init(|| Rc::new(Office::new())).clone()) }

/// Only if there is one already, for what can be called at the very end.
fn has_office() -> bool { OFFICE.try_with(|office| office.get().is_some()).unwrap_or(false) }

/// Runs the thread until [`quit`]. `start` opens the first window.
pub fn run(start: impl FnOnce()) {
    unsafe {
        // The manifest says it too. This is for programs without one, and fails otherwise.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Dropping files needs it, and so does everything of COM on this thread.
        if let Err(error) = OleInitialize(None) { log::warn!("OLE: {error}") }
    }
    let office = office();
    office.quits.set(false);
    let knock = office.knock.clone();
    exec::set_knock(move || knock.knock());
    office.state.begin(&office);
    exec::safely("the start", start);
    while !office.quits.get() {
        office.pump();
        exec::run_due();
        for window in office.list() { window.tick() }
        if !office.quits.get() && !exec::is_due() { office.rest() }
    }
    for window in office.list() { window.end() }
    office.media.end();
    office.cover.end();
    unsafe { OleUninitialize() }
}

/// Ends [`run`]. All windows close.
pub fn quit() { office().quits.set(true) }

impl Office {
    fn new() -> Office {
        let hwnd = frame::make_office(&shell::class_name());
        let timer = unsafe {
            CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)
                .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0)).unwrap_or_default()
        };
        Office {
            hwnd, windows: RefCell::default(), quits: Cell::new(false), depth: Cell::new(0),
            knock: Arc::new(Knock {
                hwnd: hwnd.0 as isize, thread: unsafe { GetCurrentThreadId() }, is_deep: AtomicBool::new(false), is_sent: AtomicBool::new(false)
            }),
            timer, is_key_used: Cell::new(false), state: system::State::default(), cover: cover::Cover::default(), media: media::Controls::default(),
        }
    }

    pub(crate) fn list(&self) -> Vec<Window> { self.windows.borrow().clone() }
    /// Gets what is meant for the app and not for one window.
    pub(crate) fn first(&self) -> Option<Window> {
        let windows = self.windows.borrow();
        windows.iter().find(|window| window.0.kind == Kind::Main).or(windows.first()).cloned()
    }
    pub(crate) fn tell_all(&self, event: impl Fn() -> Event) { for window in self.list() { window.tell(event()); } }
    fn is_busy(&self) -> bool { self.windows.borrow().iter().any(|window| window.0.app.try_borrow_mut().is_err()) }

    /// Reads what Windows has for the thread. Not for longer than a part of a picture.
    fn pump(&self) {
        let begin = Instant::now();
        let mut message = MSG::default();
        for count in 1_u32.. {
            if !unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() { break }
            unsafe {
                match message.message {
                    WM_QUIT => self.quits.set(true),
                    // The app sees a key first, and only if it has no use for it, it becomes a letter.
                    WM_KEYDOWN | WM_SYSKEYDOWN => {
                        self.is_key_used.set(false);
                        DispatchMessageW(&message);
                        if !self.is_key_used.get() { let _ = TranslateMessage(&message); }
                    }
                    WM_KEYUP | WM_SYSKEYUP => { let _ = TranslateMessage(&message); DispatchMessageW(&message); }
                    _ => { DispatchMessageW(&message); }
                }
            }
            if self.quits.get() || count % 16 == 0 && begin.elapsed() > Duration::from_millis(4) { break }
        }
        for window in self.list() { if !window.awaits_frame() { window.flush() } }
    }

    /// Sleeps until there is something to do.
    fn rest(&self) {
        let now = Instant::now();
        let mut handles = [HANDLE::default(); 16];
        let mut waiting: [Option<Window>; 15] = Default::default();
        let (mut count, mut soonest) = (0, None::<Instant>);
        let mut until = |at: Instant| soonest = Some(soonest.map_or(at, |other| other.min(at)));
        if let Some(at) = exec::next_due() { until(now + at.saturating_duration_since(clock::now())) }
        let mut is_drawing = false;
        for window in self.windows.borrow().iter() {
            let Some(at) = window.next_look(now) else { continue };
            is_drawing = true;
            until(at);
            if window.can_be_waited_for() && count < waiting.len() { handles[count] = window.0.ready.get(); waiting[count] = Some(window.clone()); count += 1 }
        }
        let mut most = u32::MAX;       // for ever
        let mut all = count;
        if let Some(at) = soonest {
            let left = at.saturating_duration_since(now);
            if left.is_zero() { return }
            if left < Duration::from_secs(1) && !self.timer.is_invalid() {
                let due = -((left.as_nanos() / 100).max(1) as i64);
                if unsafe {
                    SetWaitableTimer(self.timer, &due, 0, None, None, false)
                }.is_ok() { handles[all] = self.timer; all += 1 } else { most = left.as_millis() as u32 + 1 }
            } else { most = left.as_millis().min(u32::MAX as u128 - 1) as u32 + 1 }
        }
        // Where the pointer goes until the next picture is read when that is drawn. A mouse tells it up to 8000 times a second.
        let wake = if is_drawing { QUEUE_STATUS_FLAGS(QS_ALLINPUT.0 & !QS_MOUSEMOVE.0) } else { QS_ALLINPUT };
        let result = unsafe { MsgWaitForMultipleObjectsEx(Some(&handles[..all]), most, wake, MWMO_INPUTAVAILABLE) };
        let index = result.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if let Some(Some(window)) = waiting.get(index) { window.0.is_ready.set(true) }
    }

    /// For calls in which Windows runs a loop of its own. Pictures, tasks and timers go on meanwhile.
    pub(crate) fn deep<R>(&self, work: impl FnOnce() -> R) -> R {
        self.depth.set(self.depth.get() + 1);
        self.knock.is_deep.store(true, Ordering::Relaxed);
        self.arm();
        let result = work();
        self.depth.set(self.depth.get() - 1);
        if self.depth.get() == 0 {
            self.knock.is_deep.store(false, Ordering::Relaxed);
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_TASKS);
                for window in self.list() { let _ = KillTimer(Some(window.0.hwnd.get()), TIMER_FRAME); }
            }
        }
        result
    }

    pub(crate) fn is_deep(&self) -> bool { self.depth.get() > 0 }

    /// One round of the loop inside of Windows' own.
    fn deep_round(&self) {
        // A task may want what the app is holding right now.
        if !self.is_deep() || self.is_busy() { return }
        for window in self.list() { if !window.awaits_frame() { window.flush() } }
        exec::run_due();
        for window in self.list() { window.tick() }
        self.arm();
    }

    /// Makes sure that Windows' own loop comes back here when something is due.
    fn arm(&self) {
        if exec::is_due() { self.knock.knock() }
        else if let Some(at) = exec::next_due() {
            let left = at.saturating_duration_since(clock::now()).as_millis().min(i32::MAX as u128) as u32;
            unsafe { SetTimer(Some(self.hwnd), TIMER_TASKS, left.max(USER_TIMER_MINIMUM), None) };
        }
        for window in self.list() { window.arm() }
    }

    fn handle(&self, message: u32, wide: WPARAM, long: LPARAM) -> Option<isize> {
        match message {
            WM_KNOCK => { self.knock.is_sent.store(false, Ordering::Release); self.deep_round(); Some(0) }
            WM_TIMER if wide.0 == TIMER_TASKS => { unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_TASKS); } self.deep_round(); Some(0) }
            WM_COPYDATA => shell::heard(self, long),
            WM_QUERYENDSESSION => Some(1),
            WM_ENDSESSION => { if wide.0 != 0 { self.tell_all(|| Event::Ending) } Some(0) }
            _ => self.state.handle(self, message, wide, long),
        }
    }
}

/// - Returns: what the callback of [`RegisterWaitForSingleObject`] does: it only passes the word on.
unsafe extern "system" fn tell_ready(context: *mut c_void, _timed_out: bool) {
    // SAFETY: the context is the number of a window, and is only used as that.
    let _ = unsafe { PostMessageW(Some(HWND(context)), WM_READY, WPARAM(0), LPARAM(0)) };
}

// MARK: Messages

pub(crate) unsafe extern "system" fn proc(hwnd: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    unsafe {
        if message == WM_NCCREATE {
            // SAFETY: `CreateWindowExW` passes what `Window::make` gave it, which holds on to the window until WM_NCDESTROY.
            let inner = (*(long.0 as *const CREATESTRUCTW)).lpCreateParams as *const Inner;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, inner as isize);
            (*inner).hwnd.set(hwnd);
            return DefWindowProcW(hwnd, message, wide, long)
        }
        let inner = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Inner;
        if inner.is_null() { return DefWindowProcW(hwnd, message, wide, long) }
        // SAFETY: as above. It counts once more here, because the window may end while it works on this.
        Rc::increment_strong_count(inner);
        let window = Window(Rc::from_raw(inner));
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            Rc::decrement_strong_count(inner);
        }
        // A fault must not go through Windows' own code.
        match exec::safely("a message", || window.answer(message, wide, long)).flatten() {
            Some(answer) => LRESULT(answer), None => DefWindowProcW(hwnd, message, wide, long)
        }
    }
}

pub(crate) unsafe extern "system" fn office_proc(hwnd: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    let answer = if message != WM_NCCREATE && has_office() { exec::safely("a message", || office().handle(message, wide, long)).flatten() } else { None };
    match answer { Some(answer) => LRESULT(answer), None => unsafe { DefWindowProcW(hwnd, message, wide, long) } }
}

pub(crate) fn low(value: isize) -> i32 { (value & 0xffff) as i16 as i32 }
pub(crate) fn high(value: isize) -> i32 { (value >> 16 & 0xffff) as i16 as i32 }
pub(crate) fn from_rect(from: RECT) -> Rect { rect(from.left as f64, from.top as f64, (from.right - from.left) as f64, (from.bottom - from.top) as f64) }
pub(crate) fn to_rect(from: Rect) -> RECT {
    let (left, top) = (from.x.round() as i32, from.y.round() as i32);
    RECT { left, top, right: left + from.w.round() as i32, bottom: top + from.h.round() as i32 }
}
pub(crate) fn words(from: &[u16]) -> String { String::from_utf16_lossy(&from[..from.iter().position(|unit| *unit == 0).unwrap_or(from.len())]) }

/// Wine has no planes in the picture that Windows puts together, so a window there needs a surface of its own.
pub fn is_wine() -> bool {
    static IS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *IS.get_or_init(|| unsafe { GetModuleHandleW(w!("ntdll.dll")).is_ok_and(|library| GetProcAddress(library, s!("wine_get_version")).is_some()) })
}

impl Window {
    /// Opens one. `make` gets the window, which has its size and scale already.
    pub fn open(opening: &Opening, make: impl FnOnce(&Window) -> Box<dyn App>) -> Result<Window, String> {
        let office = office();
        let window = Window(Rc::new(Inner {
            hwnd: Cell::default(), kind: opening.kind, least: opening.least, app: RefCell::default(), later: RefCell::default(), held: RefCell::default(),
            is_closing: Cell::new(false), wants_frame: Cell::new(true), is_ready: Cell::new(false), ready: Cell::default(), watched: Cell::default(),
            since: Cell::default(),
            last: Cell::new(Instant::now() - Duration::from_secs(1)), period: Cell::new(Duration::from_micros(16_667)), scale: Cell::new(1.0),
            pixels: Cell::new((0, 0)),
            told: Cell::new((0, 0, 0.0)), monitor: Cell::default(), hidden: Cell::new(0), is_cloaked: Cell::new(false), is_focused: Cell::new(false),
            full: RefCell::default(),
            is_placing: Cell::new(false), shape: Cell::new(opening.shape), pull: Cell::default(), is_moving: Cell::new(false), glide: exec::TaskSlot::new(),
            input: input::Input::default(), trackpad: RefCell::default(), taskbar: taskbar::Taskbar::default(), reader: RefCell::default(),
            is_read: Cell::new(false),
        }));
        let maximizes = frame::make(&window, opening)?;
        if opening.waits { window.cloak(true) }
        window.sync_size();
        window.0.later.borrow_mut().clear();
        // Before it is seen, as AccessKit wants it.
        *window.0.reader.borrow_mut() = Some(new_reader(&window));
        *window.0.trackpad.borrow_mut() = trackpad::Trackpad::new(&window).inspect_err(|error| log::info!("No trackpad: {error}")).ok().map(Rc::new);
        shell::take_files(&window);
        office.windows.borrow_mut().push(window.clone());
        let Some(app) = exec::safely("a new window", || make(&window)) else { window.end(); return Err("the window's app didn't start".into()) };
        *window.0.app.borrow_mut() = Some(app);
        let show = if opening.kind == Kind::Small { SW_SHOWNOACTIVATE } else if maximizes { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL };
        unsafe { let _ = ShowWindow(window.hwnd(), show); }
        window.hide_for(hidden::LOCKED, system::is_locked());
        window.catch_up();
        Ok(window)
    }

    pub(crate) fn hwnd(&self) -> HWND { self.0.hwnd.get() }
    /// The same number for as long as it is open.
    pub fn id(&self) -> usize { self.hwnd().0 as usize }
    /// Its HWND, for the renderer.
    pub fn handle(&self) -> isize { self.hwnd().0 as isize }
    pub fn kind(&self) -> Kind { self.0.kind }

    /// Without the frame, in points.
    pub fn size(&self) -> Size { let ((w, h), scale) = (self.0.pixels.get(), self.0.scale.get()); size(w as f64 / scale, h as f64 / scale) }
    /// Pixels for each point.
    pub fn scale(&self) -> f64 { self.0.scale.get() }
    pub fn pixels(&self) -> (u32, u32) { self.0.pixels.get() }

    pub(crate) fn point_of(&self, x: i32, y: i32) -> Point { let scale = self.0.scale.get(); point(x as f64 / scale, y as f64 / scale) }
    pub(crate) fn point_on_screen(&self, x: i32, y: i32) -> Point {
        let mut at = POINT { x, y };
        unsafe { let _ = ScreenToClient(self.hwnd(), &mut at); }
        self.point_of(at.x, at.y)
    }

    // MARK: Pictures

    /// One more picture, please. Asking twice is the same as asking once.
    pub fn ask_for_frame(&self) {
        if self.0.wants_frame.replace(true) { return }
        if has_office() && office().is_deep() { self.arm() }
    }

    /// Takes the handle that the swap chain gives for its "waitable object": pictures are asked for when it can take one. The app closes the
    /// handle itself, after it has taken it back here with `None`. Without one, pictures come at the pace of the display.
    pub fn pace_with(&self, ready: Option<isize>) {
        self.stop_watching();
        self.0.ready.set(HANDLE(ready.unwrap_or(0) as *mut c_void));
        self.0.is_ready.set(false);
        self.0.since.set(None);
    }

    /// For [`App::frame`]: nothing was presented, so the swap chain can still take the next one.
    pub fn skipped(&self) { if !self.0.ready.get().is_invalid() { self.0.is_ready.set(true) } }

    fn stop_watching(&self) {
        let watched = self.0.watched.take();
        // Waits until the other thread is done with the handle.
        if !watched.is_invalid() { unsafe { let _ = UnregisterWaitEx(watched, Some(HANDLE(-1_isize as *mut c_void))); } }
    }

    fn can_draw(&self) -> bool {
        !self.0.is_closing.get() && self.0.hidden.get() == 0 && (self.0.is_cloaked.get() || unsafe { IsWindowVisible(self.hwnd()) }.as_bool())
    }
    fn awaits_frame(&self) -> bool { self.0.wants_frame.get() && self.can_draw() }
    fn follows_trackpad(&self) -> bool { self.0.trackpad.borrow().as_ref().is_some_and(|pad| pad.is_busy()) }
    fn can_be_waited_for(&self) -> bool { !self.0.is_ready.get() && self.0.watched.get().is_invalid() && !self.0.ready.get().is_invalid() }

    /// When to look at it again at the latest, if it wants to draw.
    fn next_look(&self, now: Instant) -> Option<Instant> {
        if !(self.0.wants_frame.get() || self.follows_trackpad()) || !self.can_draw() { return None }
        if self.0.ready.get().is_invalid() || self.0.is_ready.get() { return Some(self.0.last.get() + self.0.period.get()) }
        if self.0.since.get().is_none() { self.0.since.set(Some(now)) }
        Some(self.0.since.get().unwrap_or(now) + PATIENCE)
    }

    fn can_take_one(&self, now: Instant) -> bool {
        if self.0.is_ready.get() { return true }
        if self.0.ready.get().is_invalid() { return now + Duration::from_micros(500) >= self.0.last.get() + self.0.period.get() }
        let is_ready = self.can_be_waited_for() && unsafe { WaitForSingleObject(self.0.ready.get(), 0) } == WAIT_OBJECT_0
            || self.0.since.get().is_some_and(|since| now >= since + PATIENCE);
        if is_ready { self.0.is_ready.set(true) } else if self.0.since.get().is_none() { self.0.since.set(Some(now)) }
        is_ready
    }

    /// Draws if a picture is wanted and the screen can take it.
    pub(crate) fn tick(&self) {
        let (wants, now) = (self.0.wants_frame.get(), Instant::now());
        if !(wants || self.follows_trackpad()) || !self.can_draw() || !self.can_take_one(now) { return }
        let pad = self.0.trackpad.borrow().clone();
        if let Some(pad) = pad.filter(|pad| pad.is_busy() && (wants || now + Duration::from_micros(500) >= self.0.last.get() + self.0.period.get())) {
            self.0.last.set(now);
            pad.follow(self);
        }
        if self.0.wants_frame.get() { self.draw() }
    }

    fn draw(&self) {
        self.flush();
        {
            let Ok(mut app) = self.0.app.try_borrow_mut() else { return };
            let Some(app) = app.as_mut() else { return };
            self.0.wants_frame.set(false);
            self.0.is_ready.set(false);
            self.0.since.set(None);
            self.0.last.set(Instant::now());
            exec::safely("a picture", || app.frame(self));
        }
        if self.0.is_cloaked.get() {
            // Once in its life: what it drew is on its way, and only then it is seen.
            unsafe { let _ = DwmFlush(); }
            self.cloak(false);
        }
        self.catch_up();
    }

    /// See [`Office::arm`].
    fn arm(&self) {
        let now = Instant::now();
        let Some(at) = self.next_look(now) else { return };
        if self.can_be_waited_for() {
            let mut watched = HANDLE::default();
            let result = unsafe {
                RegisterWaitForSingleObject(&mut watched, self.0.ready.get(), Some(tell_ready), Some(self.hwnd().0), PATIENCE.as_millis() as u32,
                    WT_EXECUTEONLYONCE | WT_EXECUTEINWAITTHREAD)
            };
            if result.is_ok() { self.0.watched.set(watched); return }
        }
        if self.0.watched.get().is_invalid() {
            let left = at.saturating_duration_since(now).as_millis() as u32;
            unsafe { SetTimer(Some(self.hwnd()), TIMER_FRAME, left.max(USER_TIMER_MINIMUM), None) };
        }
    }

    /// While the window is pulled larger, its content must be there before the next pull.
    fn draw_at_once(&self) {
        if !self.can_draw() { return }
        self.ask_for_frame();
        self.stop_watching();
        if self.can_be_waited_for() && unsafe {
            WaitForSingleObject(self.0.ready.get(), self.0.period.get().as_millis() as u32 + 4)
        } == WAIT_OBJECT_0 { self.0.is_ready.set(true) }
        if self.0.ready.get().is_invalid() || self.0.is_ready.get() { self.draw() }
    }

    fn cloak(&self, on: bool) {
        self.0.is_cloaked.set(on && self.set_look(DWMWA_CLOAK, BOOL::from(on)));
        if !on { self.set_look(DWMWA_CLOAK, BOOL::from(false)); }
    }

    pub(crate) fn set_look<T>(&self, what: DWMWINDOWATTRIBUTE, value: T) -> bool {
        // SAFETY: Windows checks that the size is the one this attribute has.
        unsafe { DwmSetWindowAttribute(self.hwnd(), what, (&raw const value).cast(), size_of::<T>() as u32) }.is_ok()
    }
    pub(crate) fn look<T: Default>(&self, what: DWMWINDOWATTRIBUTE) -> Option<T> {
        let mut value = T::default();
        // SAFETY: as above. Only numbers and rectangles are asked for.
        unsafe { DwmGetWindowAttribute(self.hwnd(), what, (&raw mut value).cast(), size_of::<T>() as u32) }.is_ok().then_some(value)
    }

    // MARK: The app

    /// Something happened. What the app has no time for now, it hears a little later.
    pub(crate) fn tell(&self, event: Event) -> bool { self.flush(); self.give(event) }

    pub(crate) fn hold(&self, event: Event) {
        if self.awaits_frame() { *self.0.held.borrow_mut() = Some(event) } else { self.0.held.take(); self.give(event); }
    }

    fn flush(&self) { let held = self.0.held.take(); if let Some(event) = held { self.give(event); } }

    fn give(&self, event: Event) -> bool {
        let used = match self.0.app.try_borrow_mut() {
            Ok(mut app) => match app.as_mut() {
                Some(app) => exec::safely("an event", || app.event(self, event)).unwrap_or(false),
                None => return false,
            },
            Err(_) => { self.0.later.borrow_mut().push_back(event); return false }
        };
        self.catch_up();
        used
    }

    fn catch_up(&self) {
        loop {
            let event = self.0.later.borrow_mut().pop_front();
            let Some(event) = event else { return };
            let Ok(mut app) = self.0.app.try_borrow_mut() else { self.0.later.borrow_mut().push_front(event); return };
            let Some(app) = app.as_mut() else { return };
            exec::safely("an event", || app.event(self, event));
        }
    }

    pub(crate) fn hide_for(&self, why: u8, on: bool) {
        let before = self.0.hidden.get();
        let now = if on { before | why } else { before & !why };
        self.0.hidden.set(now);
        if (before == 0) != (now == 0) { self.tell(Event::Hidden(now != 0)); }
    }
    /// Nobody can see it, because it is minimized, covered, or the screen is off.
    pub fn is_hidden(&self) -> bool { self.0.hidden.get() != 0 }

    /// Closes it, once the app is done with what it does now. The app goes away with it.
    pub fn close(&self) {
        if self.0.is_closing.replace(true) { return }
        unsafe {
            let _ = ShowWindow(self.hwnd(), SW_HIDE);
            let _ = PostMessageW(Some(self.hwnd()), WM_CLOSE_NOW, WPARAM(0), LPARAM(0));
        }
    }

    fn end(&self) {
        let hwnd = self.hwnd();
        if hwnd.is_invalid() { return }
        self.0.is_closing.set(true);
        let office = office();
        self.0.glide.cancel();
        office.cover.forget(self);
        office.windows.borrow_mut().retain(|window| window != self);
        self.stop_watching();
        let app = self.0.app.try_borrow_mut().ok().and_then(|mut app| app.take());
        // It may still draw into the window while it goes.
        drop(app);
        self.0.trackpad.take();
        self.0.reader.take();
        shell::leave_files(self);
        office.media.close(hwnd);
        unsafe { let _ = DestroyWindow(hwnd); }
        self.0.hwnd.set(HWND::default());
        self.0.later.borrow_mut().clear();
    }

    // MARK: Screen readers

    /// Says what changed on the screen. It costs nothing while nobody listens, because then `tree` isn't called.
    pub fn tell_tree(&self, tree: impl FnOnce() -> TreeUpdate) {
        let events = self.0.reader.try_borrow_mut().ok().and_then(|mut reader| reader.as_mut()?.update_if_active(tree));
        // Windows may ask about the window again while it hears this.
        if let Some(events) = events { events.raise() }
    }

    /// Whether a screen reader listens.
    pub fn is_read(&self) -> bool { self.0.is_read.get() }

    fn answer(&self, message: u32, wide: WPARAM, long: LPARAM) -> Option<isize> {
        match message {
            WM_READY => {
                let watched = self.0.watched.take();
                if !watched.is_invalid() { unsafe { let _ = UnregisterWait(watched); } self.0.is_ready.set(true) }
                office().deep_round();
                Some(0)
            }
            WM_TIMER if wide.0 == TIMER_FRAME => { unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_FRAME); } office().deep_round(); Some(0) }
            WM_PAINT => { unsafe { let _ = ValidateRect(Some(self.hwnd()), None); } self.ask_for_frame(); Some(0) }
            WM_ERASEBKGND => Some(1),
            WM_CLOSE => { self.tell(Event::Closing); Some(0) }
            WM_CLOSE_NOW => { self.end(); Some(0) }
            WM_SYSCOMMAND => {
                // Alt alone would open a menu that isn't there. Alt and space open the window's own.
                if wide.0 as u32 & 0xfff0 == SC_KEYMENU && long.0 != 32 { return Some(0) }
                Some(office().deep(|| unsafe { DefWindowProcW(self.hwnd(), message, wide, long) }).0)
            }
            WM_GETOBJECT => self.handle_reader(wide, long),
            WM_COMMAND if (wide.0 >> 16) as u32 & 0xffff == windows::Win32::UI::Shell::THBN_CLICKED => {
                taskbar::clicked(self, wide.0 as u32 & 0xffff);
                Some(0)
            }
            _ if message == taskbar::made() => { self.0.taskbar.begin(self); None }
            _ => frame::handle(self, message, wide, long).or_else(|| input::handle(self, message, wide, long)),
        }
    }

    fn handle_reader(&self, wide: WPARAM, long: LPARAM) -> Option<isize> {
        // Windows still believes in a title bar, and would read out buttons that nobody can see.
        if long.0 as i32 == OBJID_TITLEBAR.0 { return Some(windows::Win32::Foundation::E_NOINTERFACE.0 as isize) }
        let answer = {
            let mut reader = self.0.reader.try_borrow_mut().ok()?;
            reader.as_mut()?.handle_wm_getobject(wide, long, &mut Listener(self))?
        };
        // Windows may ask the same again while it gets this.
        let answer: LRESULT = answer.into();
        Some(answer.0)
    }

    pub(crate) fn focus_reader(&self, on: bool) {
        let events = self.0.reader.try_borrow_mut().ok().and_then(|mut reader| reader.as_mut()?.update_window_focus_state(on));
        if let Some(events) = events { events.raise() }
    }

    /// The display it is on, or the nearest one.
    pub fn display(&self) -> Display { office().state.display(self.0.monitor.get()) }
}

struct Listener<'a>(&'a Window);

impl accesskit::ActivationHandler for Listener<'_> {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let mut app = self.0.0.app.try_borrow_mut().ok()?;
        let app = app.as_mut()?;
        let tree = exec::safely("the screen in words", || app.tree(self.0)).flatten();
        self.0.0.is_read.set(tree.is_some());
        tree
    }
}

/// Passes on what a screen reader wants. It asks on any thread.
struct Hands { door: exec::Door, hwnd: isize }

impl accesskit::ActionHandler for Hands {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        let hwnd = self.hwnd;
        self.door.send(move || if let Some(window) = office().list().into_iter().find(|window| window.handle() == hwnd) { window.tell(Event::Act(request)); });
    }
}

fn new_reader(window: &Window) -> accesskit_windows::Adapter {
    accesskit_windows::Adapter::new(window.hwnd(), false, Hands { door: exec::Door::new(), hwnd: window.handle() })
}

impl Drop for Office {
    fn drop(&mut self) { if !self.timer.is_invalid() { unsafe { let _ = CloseHandle(self.timer); } } }
}

pub(crate) fn wide(text: &str) -> HSTRING { HSTRING::from(text) }

impl Window {
    /// See [`trackpad`].
    fn wake_for_trackpad(&self) { if has_office() && office().is_deep() { self.arm() } }
}
