//! What the viewer does: mouse, fingers, pen, wheel, keys, and input methods.
//!
//! The mouse comes in the old messages, and only fingers and pens as pointers, because Windows turns the mouse's own pointer messages off for
//! good reasons: they come more often and say less. Two fingers on a trackpad are in `trackpad`.
//!
//! The input methods follow GPUI's `window/events.rs` (Apache-2.0, see NOTICE), changed for PPlay.

use std::cell::{Cell, RefCell};

use pplay_draw::{Point, Rect, point};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::Pointer::{GetPointerPenInfo, GetPointerType, POINTER_PEN_INFO};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{Window, high, low, office};
use crate::{Button, Cursor, Event, Key, Kind, LINE, Mods, Pointer, WheelPhase, Zone};

/// Windows marks what it makes up of a touch with this.
const FROM_TOUCH: isize = 0xFF51_5700;
/// For a second button on a pen.
const PEN_BUTTON: u32 = 1;

#[derive(Default)]
pub(crate) struct Input {
    /// Which buttons are down, a bit for each.
    down: Cell<u8>,
    /// One of the three buttons of the window was pressed, and the mouse hasn't been let go since.
    pressed: Cell<Option<Zone>>,
    is_inside: Cell<Option<Area>>,
    at: Cell<Option<(i32, i32)>>,
    clicks: RefCell<Clicks>,
    fingers: RefCell<Vec<(u32, Point)>>,
    pen: Cell<Button>,
    cursor: Cell<Cursor>,
    /// The first half of a letter that takes two.
    half: Cell<Option<u16>>,
    /// Where the caret is, while text can be typed.
    caret: Cell<Option<Rect>>,
    is_composing: Cell<bool>,
    /// The last thing that was pressed was a finger on the screen.
    is_touched: Cell<bool>,
    /// The last of the keys for films, where it came from and when. Windows tells of some of them twice.
    media: RefCell<Option<(Key, Source, i32)>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Area { Inside, Frame }

/// Where a key for films came from.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Source { Keyboard, Controls }

/// Counts clicks at the same place.
#[derive(Default)]
pub(crate) struct Clicks { last: Option<(Button, i32, i32, i32)>, count: u32 }

impl Clicks {
    /// - `time`: in milliseconds, which begin again from time to time.
    fn count(&mut self, button: Button, time: i32, x: i32, y: i32, most: u32, near: (i32, i32)) -> u32 {
        let goes_on = self.last.is_some_and(|(other, then, left, top)| {
            other == button && time.wrapping_sub(then) as u32 <= most && (x - left).abs() <= near.0 && (y - top).abs() <= near.1
        });
        self.count = if goes_on { self.count + 1 } else { 1 };
        self.last = Some((button, time, x, y));
        self.count
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool { unsafe { GetKeyState(key.0 as i32) < 0 } }
pub(super) fn mods() -> Mods { Mods { shift: is_down(VK_SHIFT), ctrl: is_down(VK_CONTROL), alt: is_down(VK_MENU), win: is_down(VK_LWIN) || is_down(VK_RWIN) } }
fn bit(button: Button) -> u8 { 1 << button as u8 }

pub(super) fn handle(window: &Window, message: u32, wide: WPARAM, long: LPARAM) -> Option<isize> {
    let input = &window.0.input;
    let which = || if (wide.0 >> 16) as u16 == XBUTTON1 { Button::Back } else { Button::Forward };
    match message {
        WM_MOUSEMOVE => { window.moved(low(long.0), high(long.0), Area::Inside); Some(0) }
        WM_NCMOUSEMOVE => { let at = window.inside(long); window.moved(at.x, at.y, Area::Frame); None }
        WM_MOUSELEAVE => { window.left(Area::Inside); Some(0) }
        WM_NCMOUSELEAVE => { window.left(Area::Frame); None }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { window.pressed(Button::Left, low(long.0), high(long.0)); Some(0) }
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => { window.pressed(Button::Right, low(long.0), high(long.0)); Some(0) }
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => { window.pressed(Button::Middle, low(long.0), high(long.0)); Some(0) }
        WM_XBUTTONDOWN | WM_XBUTTONDBLCLK => { window.pressed(which(), low(long.0), high(long.0)); Some(1) }
        WM_LBUTTONUP => { window.released(Button::Left, low(long.0), high(long.0)); Some(0) }
        WM_RBUTTONUP => { window.released(Button::Right, low(long.0), high(long.0)); Some(0) }
        WM_MBUTTONUP => { window.released(Button::Middle, low(long.0), high(long.0)); Some(0) }
        WM_XBUTTONUP => { window.released(which(), low(long.0), high(long.0)); Some(1) }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => window.pressed_frame(message, wide, long),
        WM_NCXBUTTONDOWN => { let at = window.inside(long); window.pressed(which(), at.x, at.y); Some(1) }
        WM_NCRBUTTONDOWN => (wide.0 as u32 == HTCAPTION).then_some(0),
        WM_NCRBUTTONUP => {
            if wide.0 as u32 != HTCAPTION || window.0.kind == Kind::Small { return None }
            window.show_menu(low(long.0), high(long.0));
            Some(0)
        }
        WM_CAPTURECHANGED => {
            if HWND(long.0 as _) != window.hwnd() && input.down.take() != 0 { input.pressed.set(None); window.tell(Event::Cancel { pointer: Pointer::Mouse }); }
            Some(0)
        }
        WM_MOUSEACTIVATE if window.0.kind == Kind::Small => Some(MA_NOACTIVATE as isize),
        WM_MOUSEWHEEL => { window.turned(wide, long, false); Some(0) }
        WM_MOUSEHWHEEL => { window.turned(wide, long, true); Some(1) }
        WM_SETCURSOR => {
            if !matches!(long.0 as u32 & 0xffff, HTCLIENT | HTCAPTION | HTMINBUTTON | HTMAXBUTTON | HTCLOSE) { return None }
            set(input.cursor.get());
            Some(1)
        }
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERLEAVE | WM_POINTERCAPTURECHANGED => window.pointed(message, wide, long),
        DM_POINTERHITTEST => { let pad = window.0.trackpad.borrow().clone(); if let Some(pad) = pad { pad.take(wide.0 as u32 & 0xffff) } None }

        WM_ACTIVATE => { window.focused(wide.0 as u32 & 0xffff != WA_INACTIVE); None }
        WM_KEYDOWN | WM_SYSKEYDOWN => window.key_down(wide, long),
        WM_KEYUP | WM_SYSKEYUP => {
            let key = VIRTUAL_KEY(wide.0 as u16);
            // Alone, Alt and F10 would open a menu that isn't there.
            let opens_menu = message == WM_SYSKEYUP && matches!(key, VK_MENU | VK_LMENU | VK_RMENU | VK_F10);
            let (key, mods) = key_of(key, long)?;
            let used = window.tell(Event::KeyUp { key, mods });
            (used || opens_menu).then_some(0)
        }
        WM_CHAR => { window.typed(wide.0 as u16); Some(0) }
        // Windows would beep. Alt and space is for the window's menu.
        WM_SYSCHAR => (wide.0 as u16 != VK_SPACE.0).then_some(0),
        WM_APPCOMMAND => {
            let key = match (long.0 >> 16) as u32 & 0xfff {
                1 => Key::BrowserBack, 2 => Key::BrowserForward, 5 => Key::BrowserSearch, 8 => Key::Mute, 9 => Key::VolumeDown, 10 => Key::VolumeUp,
                11 => Key::Next, 12 => Key::Previous, 13 => Key::Stop, 14 => Key::PlayPause, 46 => Key::Play, 47 => Key::Pause, _ => return None,
            };
            window.media_key(key, Source::Keyboard).then_some(1)
        }

        WM_IME_SETCONTEXT => {
            // The app draws what is being written itself.
            let long = LPARAM(long.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize));
            Some(unsafe { DefWindowProcW(window.hwnd(), message, wide, long) }.0)
        }
        WM_IME_STARTCOMPOSITION => { window.place_candidates(); Some(0) }
        WM_IME_COMPOSITION => window.composes(long.0 as u32),
        WM_IME_ENDCOMPOSITION => { window.ends_composing(); Some(0) }
        _ => None,
    }
}

impl Window {
    /// Messages of the frame say where on the screen.
    fn inside(&self, long: LPARAM) -> POINT {
        let mut at = POINT { x: low(long.0), y: high(long.0) };
        unsafe { let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd(), &mut at); }
        at
    }

    // MARK: Mouse

    fn moved(&self, x: i32, y: i32, area: Area) {
        let input = &self.0.input;
        if unsafe { GetMessageExtraInfo() }.0 & 0xFFFF_FF00 == FROM_TOUCH { return }
        if input.is_inside.replace(Some(area)) != Some(area) {
            let flags = if area == Area::Inside { TME_LEAVE } else { TME_LEAVE | TME_NONCLIENT };
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: flags, hwndTrack: self.hwnd(), dwHoverTime: 0 };
            unsafe { let _ = TrackMouseEvent(&mut track); }
        }
        // Windows says it also when only something under the pointer changed.
        if input.at.replace(Some((x, y))) == Some((x, y)) { return }
        self.hold(Event::Move { at: self.point_of(x, y), pointer: Pointer::Mouse, mods: mods() });
    }

    fn left(&self, area: Area) {
        let input = &self.0.input;
        // From the picture to the frame it says so too, after it has come to the other.
        if input.is_inside.get() != Some(area) { return }
        input.is_inside.set(None);
        let mut at = POINT::default();
        if unsafe { GetCursorPos(&mut at).is_ok() && WindowFromPoint(at) == self.hwnd() } { return }
        input.at.set(None);
        self.tell(Event::Leave);
    }

    fn click(&self, button: Button, x: i32, y: i32, is_finger: bool) -> u32 {
        let (time, most) = unsafe { (GetMessageTime(), GetDoubleClickTime()) };
        let near = if is_finger { let near = (24.0 * self.0.scale.get()) as i32; (near, near) } else {
            unsafe { (GetSystemMetrics(SM_CXDOUBLECLK), GetSystemMetrics(SM_CYDOUBLECLK)) }
        };
        self.0.input.clicks.borrow_mut().count(button, time, x, y, most, near)
    }

    fn pressed(&self, button: Button, x: i32, y: i32) {
        let input = &self.0.input;
        if unsafe { GetMessageExtraInfo() }.0 & 0xFFFF_FF00 == FROM_TOUCH { return }
        input.is_touched.set(false);
        if input.down.replace(input.down.get() | bit(button)) == 0 { unsafe { SetCapture(self.hwnd()); } }
        input.at.set(Some((x, y)));
        let clicks = self.click(button, x, y, false);
        self.tell(Event::Press { at: self.point_of(x, y), button, clicks, pointer: Pointer::Mouse, mods: mods() });
    }

    fn released(&self, button: Button, x: i32, y: i32) {
        let input = &self.0.input;
        // Its press was for something else, such as a menu that closed.
        if input.down.get() & bit(button) == 0 { return }
        input.down.set(input.down.get() & !bit(button));
        if input.down.get() == 0 { unsafe { let _ = ReleaseCapture(); } }
        let pressed = if button == Button::Left { input.pressed.take() } else { None };
        self.tell(Event::Release { at: self.point_of(x, y), button, pointer: Pointer::Mouse, mods: mods() });
        let Some(pressed) = pressed else { return };
        let mut at = POINT { x, y };
        unsafe { let _ = windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd(), &mut at); }
        if self.hwnd().is_invalid() || self.zone_at(at.x, at.y) != pressed { return }
        match pressed {
            Zone::Minimize => self.minimize(),
            Zone::Maximize => self.set_maximized(!self.is_maximized()),
            Zone::Close => { self.tell(Event::Closing); }
            _ => {}
        }
    }

    fn pressed_frame(&self, message: u32, wide: WPARAM, long: LPARAM) -> Option<isize> {
        let zone = match wide.0 as u32 {
            HTMINBUTTON => Zone::Minimize, HTMAXBUTTON => Zone::Maximize, HTCLOSE => Zone::Close, HTCAPTION => Zone::Caption, _ => Zone::Content
        };
        let at = self.inside(long);
        match zone {
            Zone::Minimize | Zone::Maximize | Zone::Close => {
                self.0.input.pressed.set(Some(zone));
                self.pressed(Button::Left, at.x, at.y);
                return Some(0)
            }
            // There a double click is the app's: Windows would make the small window as large as the screen.
            Zone::Caption if self.0.kind == Kind::Small && message == WM_NCLBUTTONDBLCLK => {
                self.tell(Event::Press { at: self.point_of(at.x, at.y), button: Button::Left, clicks: 2, pointer: Pointer::Mouse, mods: mods() });
                self.tell(Event::Cancel { pointer: Pointer::Mouse });
                return Some(0)
            }
            // Windows waits half a second here to see whether the window is moved, and nothing else moves then, unless the mouse does.
            Zone::Caption if message == WM_NCLBUTTONDOWN => unsafe {
                let _ = PostMessageW(Some(self.hwnd()), WM_MOUSEMOVE, WPARAM(0), LPARAM((at.y as u16 as isize) << 16 | at.x as u16 as isize));
            },
            _ => {}
        }
        Some(office().deep(|| unsafe { DefWindowProcW(self.hwnd(), message, wide, long) }).0)
    }

    /// Before Windows takes the window along with the pointer. Returns whether the pointer is down at all.
    pub(super) fn let_go_of_pointer(&self) -> bool {
        if !is_down(VK_LBUTTON) { return false }
        if self.0.input.down.take() != 0 { self.tell(Event::Cancel { pointer: Pointer::Mouse }); }
        unsafe { let _ = ReleaseCapture(); }
        true
    }

    /// The window's own menu: move, size, close.
    fn show_menu(&self, x: i32, y: i32) {
        if self.fills_screen() { return }
        let (hwnd, is_maximized) = (self.hwnd(), self.is_maximized());
        unsafe {
            let menu = GetSystemMenu(hwnd, false);
            if menu.is_invalid() { return }
            for (command, is_on) in [(SC_RESTORE, is_maximized), (SC_MOVE, !is_maximized), (SC_SIZE, !is_maximized), (SC_MINIMIZE, true),
                (SC_MAXIMIZE, !is_maximized)] {
                let _ = EnableMenuItem(menu, command, MF_BYCOMMAND | if is_on { MF_ENABLED } else { MF_GRAYED });
            }
            let _ = SetMenuDefaultItem(menu, SC_CLOSE, 0);
            let command = office().deep(|| TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, None, hwnd, None));
            if command.0 != 0 { let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(command.0 as usize), LPARAM(0)); }
        }
    }

    /// Stays until it is set again. Windows forgets it whenever the pointer moves, so setting the same one often costs nothing.
    pub fn set_cursor(&self, cursor: Cursor) {
        if self.0.input.cursor.replace(cursor) != cursor && self.0.input.is_inside.get().is_some() { set(cursor) }
    }

    /// A notch of a mouse is 120. Finer wheels send parts of it.
    fn turned(&self, wide: WPARAM, long: LPARAM, is_across: bool) {
        let part = high(wide.0 as isize) as f64 / WHEEL_DELTA as f64;
        let (mods, size) = (mods(), self.size());
        let is_across_page = is_across || mods.shift;
        let (lines, letters) = office().state.wheel();
        let set = if is_across_page { letters } else { lines };
        let by = part * if set == u32::MAX { 0.9 * if is_across_page { size.w } else { size.h } } else { set as f64 * LINE };
        let (dx, dy) = if is_across { (-by, 0.0) } else if mods.shift { (by, 0.0) } else { (0.0, by) };
        if by != 0.0 { self.tell(Event::Wheel { at: self.point_on_screen(low(long.0), high(long.0)), dx, dy, phase: WheelPhase::Notch, mods }); }
    }

    // MARK: Fingers and pens

    fn pointed(&self, message: u32, wide: WPARAM, long: LPARAM) -> Option<isize> {
        let (id, input) = (wide.0 as u32 & 0xffff, &self.0.input);
        let mut kind = POINTER_INPUT_TYPE::default();
        unsafe { GetPointerType(id, &mut kind) }.ok()?;
        let pointer = match kind { PT_TOUCH => Pointer::Touch(id), PT_PEN => Pointer::Pen, _ => return None };
        let flags = (wide.0 >> 16) as u32;
        let (x, y) = (low(long.0), high(long.0));
        let at = self.point_on_screen(x, y);
        let forget = || input.fingers.borrow_mut().retain(|(other, _)| *other != id);
        match message {
            WM_POINTERDOWN => {
                let mut button = Button::Left;
                if kind == PT_PEN {
                    let mut info = POINTER_PEN_INFO::default();
                    if unsafe { GetPointerPenInfo(id, &mut info) }.is_ok() && info.penFlags & PEN_BUTTON != 0 { button = Button::Right }
                    input.pen.set(button);
                } else { input.fingers.borrow_mut().push((id, at)) }
                input.is_touched.set(true);
                let clicks = if input.fingers.borrow().len() > 1 { 1 } else { self.click(button, x, y, true) };
                self.tell(Event::Press { at, button, clicks, pointer, mods: mods() });
            }
            WM_POINTERUPDATE => {
                let touches = flags & POINTER_MESSAGE_FLAG_INCONTACT != 0;
                if kind == PT_TOUCH && !touches { return Some(0) }
                if kind == PT_TOUCH { self.pinched(id, at) }
                let event = Event::Move { at, pointer, mods: mods() };
                // Several fingers come one after the other, and none of them may be lost.
                if input.fingers.borrow().len() > 1 { self.tell(event); } else { self.hold(event) }
            }
            WM_POINTERUP => {
                forget();
                let button = if kind == PT_PEN { input.pen.take() } else { Button::Left };
                if flags & POINTER_MESSAGE_FLAG_CANCELED != 0 { self.tell(Event::Cancel { pointer }); } else {
                    self.tell(Event::Release { at, button, pointer, mods: mods() });
                }
            }
            WM_POINTERCAPTURECHANGED => { forget(); self.tell(Event::Cancel { pointer }); }
            _ => if kind == PT_PEN { self.tell(Event::Leave); },
        }
        Some(0)
    }

    /// Two fingers on the screen, further from each other or closer.
    fn pinched(&self, id: u32, at: Point) {
        let (middle, by) = {
            let mut fingers = self.0.input.fingers.borrow_mut();
            let Some(index) = fingers.iter().position(|(other, _)| *other == id) else { return };
            let before = std::mem::replace(&mut fingers[index].1, at);
            if fingers.len() != 2 { return }
            let other = fingers[1 - index].1;
            (point((at.x + other.x) / 2.0, (at.y + other.y) / 2.0), at.distance(other) / before.distance(other).max(1.0))
        };
        if (by - 1.0).abs() > 1e-4 { self.tell(Event::Pinch { at: middle, by }); }
    }

    // MARK: Keys

    fn focused(&self, on: bool) {
        if self.0.is_focused.replace(on) == on { return }
        self.focus_reader(on);
        if !on { self.ends_composing() }
        self.tell(Event::Focused(on));
        if on { office().state.look_again() }
    }

    fn key_down(&self, wide: WPARAM, long: LPARAM) -> Option<isize> {
        let key = VIRTUAL_KEY(wide.0 as u16);
        // These belong to the input method, and letters that programs send come as letters.
        if key == VK_PROCESSKEY || key == VK_PACKET { return None }
        let (key, mods) = key_of(key, long)?;
        let used = self.tell(Event::KeyDown { key, repeats: long.0 >> 30 & 1 != 0, mods });
        office().is_key_used.set(used);
        used.then_some(0)
    }

    /// The keys that keyboards and headphones have for films. Some come twice: from the keyboard, and from the system's own controls.
    pub(super) fn media_key(&self, key: Key, source: Source) -> bool {
        let time = unsafe { GetMessageTime() };
        let same = |other: &Key| *other == key || matches!((other, &key), (Key::PlayPause, Key::Play | Key::Pause) | (Key::Play | Key::Pause, Key::PlayPause));
        let is_twice = self.0.input.media.borrow().as_ref()
            .is_some_and(|(other, from, then)| same(other) && *from != source && (time.wrapping_sub(*then) as u32) < 400);
        if is_twice { self.0.input.media.take(); return true }
        *self.0.input.media.borrow_mut() = Some((key.clone(), source, time));
        self.tell(Event::KeyDown { key, repeats: false, mods: Mods::default() })
    }

    fn typed(&self, unit: u16) {
        let half = self.0.input.half.take();
        let letter = match unit {
            0xD800..=0xDBFF => { self.0.input.half.set(Some(unit)); return }
            0xDC00..=0xDFFF => half.and_then(|half| char::decode_utf16([half, unit]).next()?.ok()),
            _ => char::from_u32(unit as u32),
        };
        if let Some(letter) = letter.filter(|letter| !letter.is_control()) { self.tell(Event::Text(letter.into())); }
    }

    // MARK: Input methods

    /// Where the caret is, in the window, while text can be typed. `None` while it can't: then no input method takes keys that are shortcuts.
    pub fn set_typing(&self, caret: Option<Rect>) {
        let input = &self.0.input;
        let before = input.caret.replace(caret);
        let hwnd = self.hwnd();
        unsafe {
            match (before.is_some(), caret.is_some()) {
                (false, true) => {
                    let _ = ImmAssociateContextEx(hwnd, HIMC::default(), IACE_DEFAULT);
                    // Nobody with a keyboard wants one on the screen.
                    if input.is_touched.get() { super::system::show_keyboard(hwnd) }
                }
                (true, false) => {
                    if let Some(context) = Context::of(hwnd) { let _ = ImmNotifyIME(context.0, NI_COMPOSITIONSTR, CPS_COMPLETE, 0); }
                    self.ends_composing();
                    let _ = ImmAssociateContextEx(hwnd, HIMC::default(), 0);
                }
                _ => {}
            }
        }
        if before != caret && input.is_composing.get() { self.place_candidates() }
    }

    /// The list of words that an input method offers belongs below the line that is written.
    fn place_candidates(&self) {
        let Some(caret) = self.0.input.caret.get() else { return };
        let Some(context) = Context::of(self.hwnd()) else { return };
        let scale = self.0.scale.get();
        let at = POINT { x: (caret.x * scale) as i32, y: (caret.y * scale) as i32 };
        let below = POINT { x: at.x, y: (caret.max_y() * scale) as i32 };
        let line = windows::Win32::Foundation::RECT { left: at.x, top: at.y, right: (caret.max_x() * scale) as i32 + 1, bottom: below.y };
        unsafe {
            let _ = ImmSetCompositionWindow(context.0, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: at, rcArea: line });
            let _ = ImmSetCandidateWindow(context.0, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: below, rcArea: line });
        }
    }

    fn composes(&self, what: u32) -> Option<isize> {
        let input = &self.0.input;
        // Japanese ones say so when everything was deleted.
        if what == 0 { self.ends_composing(); return Some(0) }
        if what & (GCS_RESULTSTR.0 | GCS_COMPSTR.0) == 0 { return None }
        let context = Context::of(self.hwnd())?;
        // What is finished comes first: the next word may have begun already.
        if what & GCS_RESULTSTR.0 != 0 {
            let text = String::from_utf16_lossy(&context.text(GCS_RESULTSTR));
            self.ends_composing();
            if !text.is_empty() { self.tell(Event::Text(text)); }
        }
        if what & GCS_COMPSTR.0 != 0 {
            let units = context.text(GCS_COMPSTR);
            let caret = if what & GCS_CURSORPOS.0 != 0 { context.caret().min(units.len()) } else { units.len() };
            let text = String::from_utf16_lossy(&units);
            if text.is_empty() { self.ends_composing(); return Some(0) }
            input.is_composing.set(true);
            self.tell(Event::Composing { caret: bytes_before(&units, caret), text });
            self.place_candidates();
        }
        Some(0)
    }

    fn ends_composing(&self) { if self.0.input.is_composing.take() { self.tell(Event::Composing { text: String::new(), caret: 0 }); } }
}

/// Input methods count in halves of letters, and the app in bytes.
fn bytes_before(units: &[u16], caret: usize) -> usize { String::from_utf16_lossy(&units[..caret]).len() }

struct Context(HIMC, HWND);

impl Context {
    fn of(hwnd: HWND) -> Option<Context> { let context = unsafe { ImmGetContext(hwnd) }; (!context.is_invalid()).then_some(Context(context, hwnd)) }

    fn text(&self, which: IME_COMPOSITION_STRING) -> Vec<u16> {
        unsafe {
            // In bytes, or less than nothing for a fault.
            let length = ImmGetCompositionStringW(self.0, which, None, 0);
            if length <= 0 { return vec![] }
            let mut units = vec![0_u16; length as usize / 2];
            // SAFETY: there is room for as many bytes as it is told.
            let got = ImmGetCompositionStringW(self.0, which, Some(units.as_mut_ptr().cast()), units.len() as u32 * 2);
            units.truncate(got.max(0) as usize / 2);
            units
        }
    }

    fn caret(&self) -> usize { (unsafe { ImmGetCompositionStringW(self.0, GCS_CURSORPOS, None, 0) } & 0xffff).max(0) as usize }
}

impl Drop for Context { fn drop(&mut self) { unsafe { let _ = ImmReleaseContext(self.1, self.0); } } }

fn set(cursor: Cursor) {
    let name = match cursor {
        Cursor::Arrow => IDC_ARROW, Cursor::Hand | Cursor::Grab => IDC_HAND, Cursor::Text => IDC_IBEAM, Cursor::Across => IDC_SIZEWE,
        Cursor::Down => IDC_SIZENS,
        Cursor::Grabbing => IDC_SIZEALL, Cursor::Busy => IDC_WAIT, Cursor::Forbidden => IDC_NO, Cursor::Hidden => { unsafe { SetCursor(None); } return }
    };
    // Windows keeps these, and gives the same one each time.
    unsafe { SetCursor(LoadCursorW(None, name).ok()); }
}

/// What the key is, and which others are down with it. `None` for those that are only held with others.
pub(super) fn key_of(key: VIRTUAL_KEY, long: LPARAM) -> Option<(Key, Mods)> {
    let mut mods = mods();
    let key = match key {
        VK_SPACE => Key::Space, VK_RETURN => Key::Enter, VK_ESCAPE => Key::Escape, VK_TAB => Key::Tab, VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete, VK_INSERT => Key::Insert,
        VK_LEFT => Key::Left, VK_RIGHT => Key::Right, VK_UP => Key::Up, VK_DOWN => Key::Down, VK_HOME => Key::Home, VK_END => Key::End,
        VK_PRIOR => Key::PageUp, VK_NEXT => Key::PageDown,
        VK_APPS => Key::Menu,
        _ if (VK_F1.0..=VK_F24.0).contains(&key.0) => Key::F((key.0 - VK_F1.0 + 1) as u8),
        // Keys for films come as WM_APPCOMMAND, which Windows makes of these.
        _ if (VK_BROWSER_BACK.0..=VK_LAUNCH_APP2.0).contains(&key.0) => return None,
        VK_SHIFT | VK_CONTROL | VK_MENU | VK_LSHIFT | VK_RSHIFT | VK_LCONTROL | VK_RCONTROL | VK_LMENU | VK_RMENU | VK_LWIN | VK_RWIN | VK_CAPITAL
            | VK_NUMLOCK | VK_SCROLL => return None,
        // The same key for the same letter whatever the layout's alphabet is: on a Russian keyboard, F is where "а" is.
        _ if (VK_A.0..=VK_Z.0).contains(&key.0) => {
            // With AltGr, letters are signs, such as @ on a German Q.
            match with_alt_gr(key, long) {
                Some(sign) => { (mods.ctrl, mods.alt) = (false, false); Key::Char(sign) }
                None => Key::Char((key.0 as u8 as char).to_ascii_lowercase())
            }
        }
        _ if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&key.0) => Key::Char((b'0' + (key.0 - VK_NUMPAD0.0) as u8) as char),
        _ => {
            if let Some(sign) = with_alt_gr(key, long) { (mods.ctrl, mods.alt) = (false, false); return Some((Key::Char(sign), mods)) }
            // On a French keyboard the digits need Shift, but everyone calls the keys by them.
            if (VK_0.0..=VK_9.0).contains(&key.0) { return Some((Key::Char(key.0 as u8 as char), mods)) }
            let found = unsafe { MapVirtualKeyExW(key.0 as u32, MAPVK_VK_TO_CHAR, Some(GetKeyboardLayout(0))) } & 0xffff;
            Key::Char(char::from_u32(found).filter(|letter| !letter.is_control())?.to_lowercase().next()?)
        }
    };
    Some((key, mods))
}

/// The sign that a key gives together with AltGr, which Windows takes for Ctrl and Alt: "[" on a German 8.
fn with_alt_gr(key: VIRTUAL_KEY, long: LPARAM) -> Option<char> {
    if !is_down(VK_RMENU) || !is_down(VK_CONTROL) { return None }
    let mut state = [0_u8; 256];
    state[VK_CONTROL.0 as usize] = 0x80;
    state[VK_MENU.0 as usize] = 0x80;
    if is_down(VK_SHIFT) { state[VK_SHIFT.0 as usize] = 0x80 }
    let mut units = [0_u16; 8];
    // 4: accents that wait for a letter go on waiting.
    let count = unsafe { ToUnicodeEx(key.0 as u32, (long.0 >> 16) as u32 & 0xff, &state, &mut units, 4, Some(GetKeyboardLayout(0))) };
    if count <= 0 { return None }
    char::decode_utf16(units[..count as usize].iter().copied()).next()?.ok().filter(|sign| !sign.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_clicks_are_one_double_click() {
        let mut clicks = Clicks::default();
        let mut click = |button, time, x| clicks.count(button, time, x, 10, 500, (4, 4));
        assert_eq!(click(Button::Left, 1000, 10), 1);
        assert_eq!(click(Button::Left, 1300, 12), 2);
        assert_eq!(click(Button::Left, 1500, 12), 3);
        assert_eq!(click(Button::Left, 2200, 12), 1, "too late");
        assert_eq!(click(Button::Left, 2300, 30), 1, "too far");
        assert_eq!(click(Button::Right, 2400, 30), 1);
        assert_eq!(click(Button::Right, i32::MAX, 30), 1);
        assert_eq!(click(Button::Right, i32::MIN + 100, 30), 2, "the clock began again");
    }

    #[test]
    fn a_caret_counts_in_bytes() {
        let units: Vec<u16> = "にa😀ほ".encode_utf16().collect();
        assert_eq!([0, 1, 2, 4, 5].map(|caret| bytes_before(&units, caret)), [0, 3, 4, 8, 11]);
    }
}
