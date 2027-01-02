//! Where the window is, and what is around it. PPlay draws its own title bar, but Windows still thinks that there is one: only so it casts a
//! shadow, rounds the corners, and snaps, moves and shrinks the window as any other.
//!
//! How that is done follows GPUI's `window.rs` and `window/events.rs` (Apache-2.0, see NOTICE), changed for PPlay.

use pplay_base::{clock, exec};
use pplay_draw::{Insets, Rect, rect, size};
use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_NONE, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_VISIBLE_FRAME_BORDER_THICKNESS, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmExtendFrameIntoClientArea,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
    MonitorFromRect, MonitorFromWindow,
    ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, SHAppBarMessage};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

use super::{Inner, WM_START_MOVING, Window, from_rect, hidden, is_wine, office, office_proc, proc, to_rect, wide};
use crate::place::{self, Edges};
use crate::{Event, Kind, Opening, Place, Zone};

/// What it was before it filled the screen.
pub(crate) struct Before { style: isize, frame: RECT, space: Rect, placement: WINDOWPLACEMENT }

const FRAME: WINDOW_STYLE = WINDOW_STYLE(WS_THICKFRAME.0 | WS_CAPTION.0);
/// From the edge of the screen to a small window that rests in its corner, and from how far it goes there.
const MARGIN: f64 = 20.0;
const NEAR: f64 = 96.0;

fn instance() -> HINSTANCE { unsafe { GetModuleHandleW(None) }.unwrap_or_default().into() }

pub(crate) fn make_office(class: &str) -> HWND {
    let class = wide(class);
    unsafe {
        let kind = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(office_proc), hInstance: instance(), lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&kind);
        // A real window and not one only for messages, because Windows doesn't tell those what it tells everyone.
        CreateWindowExW(WS_EX_TOOLWINDOW, &class, &class, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance()), None).expect("a window that nobody sees")
    }
}

fn icon(pixels: i32) -> HICON {
    unsafe {
        LoadImageW(Some(instance()), PCWSTR(1 as _), IMAGE_ICON, pixels, pixels, LR_DEFAULTCOLOR).map(|icon| HICON(icon.0))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION)).unwrap_or_default()
    }
}

/// Makes the window, without showing it. Returns whether it should be shown maximized.
pub(super) fn make(window: &Window, opening: &Opening) -> Result<bool, String> {
    static CLASS: std::sync::Once = std::sync::Once::new();
    let class = w!("PPlay");
    CLASS.call_once(|| unsafe {
        let small = GetSystemMetrics(SM_CXSMICON);
        let kind = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: instance(), lpszClassName: class,
            hIcon: icon(GetSystemMetrics(SM_CXICON)), hIconSm: icon(small),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default()
        };
        RegisterClassExW(&kind);
    });
    let is_small = opening.kind == Kind::Small;
    let style = if is_small { WS_POPUP | WS_THICKFRAME } else { FRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX } | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
    // The small one never takes the keys from another app.
    let mut more = if is_small { WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE } else { WS_EX_APPWINDOW };
    if !is_wine() { more |= WS_EX_NOREDIRECTIONBITMAP }

    let monitor = home(opening);
    let scale = scale_of(monitor);
    let space = space_of(monitor);
    let borders = if is_small { Insets::ZERO } else { borders(style, more, scale) };
    let least = size(opening.least.w * scale + borders.across(), opening.least.h * scale + borders.down());
    let usual = place::middle(size(opening.size.w * scale + borders.across(), opening.size.h * scale + borders.down()), space);
    let mut frame = match opening.place {
        Some(kept) => {
            let mut spaces = vec![space];
            spaces.extend(monitors().into_iter().filter(|other| *other != monitor).map(space_of));
            place::seen(kept, &spaces, least)
        }
        None if is_small => rect(space.max_x() - usual.w - MARGIN * scale, space.max_y() - usual.h - MARGIN * scale, usual.w, usual.h),
        None => usual,
    };
    if let (true, Some(shape)) = (is_small, opening.shape) {
        let height = (frame.w / shape).round();
        frame = rect(frame.x, frame.max_y() - height, frame.w, height)
    }

    // SAFETY: the window procedure gets one count of the window, and gives it back when Windows is done with it.
    let inner = std::rc::Rc::into_raw(window.0.clone());
    let to = to_rect(frame);
    let hwnd = unsafe {
        CreateWindowExW(more, class, &wide(&opening.title), style, to.left, to.top, to.right - to.left, to.bottom - to.top, None, None,
            Some(instance()), Some(inner.cast::<Inner>().cast()))
    }.map_err(|error| error.to_string())?;
    window.0.scale.set(unsafe { GetDpiForWindow(hwnd) }.max(48) as f64 / 96.0);
    window.set_look(DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL::from(true));
    window.set_look::<DWM_WINDOW_CORNER_PREFERENCE>(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    // One without a frame has no shadow unless it says that it has a little of one.
    if is_small { unsafe { let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 1 }); } }
    window.is_no_full_screen(true);
    // Windows asks for the frame again, now that the scale is known.
    window.0.is_placing.set(true);
    unsafe { let _ = SetWindowPos(hwnd, None, to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOZORDER); }
    window.0.is_placing.set(false);
    window.0.monitor.set(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) });
    window.0.period.set(office().state.period(window.0.monitor.get()));
    Ok(opening.is_maximized)
}

/// The display it opens on: where it was, or where the pointer is.
fn home(opening: &Opening) -> HMONITOR {
    unsafe {
        if let Some(kept) = opening.place { return MonitorFromRect(&to_rect(kept), MONITOR_DEFAULTTONEAREST) }
        let mut at = POINT::default();
        if GetCursorPos(&mut at).is_err() { return MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }
        MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST)
    }
}

pub(crate) fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn note(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: the list lives until `EnumDisplayMonitors` returns, and nothing else has it meanwhile.
        unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut list = Vec::new();
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(note), LPARAM(&raw mut list as isize)); }
    list
}

fn info(monitor: HMONITOR) -> MONITORINFO {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { let _ = GetMonitorInfoW(monitor, &mut info); }
    info
}
/// Without the taskbar.
fn space_of(monitor: HMONITOR) -> Rect { from_rect(info(monitor).rcWork) }
pub(crate) fn scale_of(monitor: HMONITOR) -> f64 {
    let (mut across, mut down) = (96, 96);
    unsafe { let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut across, &mut down); }
    across.max(48) as f64 / 96.0
}

/// How much larger the window is than what PPlay draws in. Nobody sees these borders: they are there to be pulled.
fn borders(style: WINDOW_STYLE, more: WINDOW_EX_STYLE, scale: f64) -> Insets {
    let mut around = RECT::default();
    unsafe { let _ = AdjustWindowRectExForDpi(&mut around, style, false, more, (scale * 96.0) as u32); }
    Insets::new(1.0, -around.left as f64, around.bottom as f64, around.right as f64)
}

pub(super) fn handle(window: &Window, message: u32, wide: WPARAM, long: LPARAM) -> Option<isize> {
    let inner = &window.0;
    match message {
        WM_NCCALCSIZE => window.calculate(wide, long),
        // Drawn by Windows it would be a grey bar over the picture.
        WM_NCACTIVATE => Some(unsafe { DefWindowProcW(window.hwnd(), message, wide, LPARAM(-1)) }.0),
        WM_NCHITTEST => window.hit(super::low(long.0), super::high(long.0)),
        WM_GETMINMAXINFO => { window.limit(long); Some(0) }
        WM_ENTERSIZEMOVE => { inner.glide.cancel(); inner.pull.set(None); inner.is_moving.set(false); None }
        WM_SIZING => {
            let edges = match wide.0 as u32 {
                WMSZ_LEFT => (true, false, false, false), WMSZ_TOP => (false, true, false, false), WMSZ_RIGHT => (false, false, true, false),
                WMSZ_BOTTOM => (false, false, false, true),
                WMSZ_TOPLEFT => (true, true, false, false), WMSZ_TOPRIGHT => (false, true, true, false),
                WMSZ_BOTTOMLEFT => (true, false, false, true), _ => (false, false, true, true),
            };
            let edges = Edges { left: edges.0, top: edges.1, right: edges.2, bottom: edges.3 };
            inner.pull.set(Some(edges));
            // SAFETY: with this message, Windows gives a rectangle that may be changed.
            let to = unsafe { &mut *(long.0 as *mut RECT) };
            if let Some(shape) = inner.shape.get() {
                let scale = inner.scale.get();
                *to = to_rect(place::pulled(from_rect(*to), edges, shape, size(inner.least.w * scale, inner.least.h * scale)));
            }
            if inner.kind == Kind::Small { window.put(*to, SWP_NOACTIVATE) }
            Some(1)
        }
        WM_MOVING => {
            inner.is_moving.set(true);
            // Windows would only draw where one that never gets the keys is going to be, and move it in the end.
            if inner.kind == Kind::Small { window.put(unsafe { *(long.0 as *const RECT) }, SWP_NOACTIVATE) }
            None
        }
        WM_EXITSIZEMOVE => {
            inner.pull.set(None);
            if inner.is_moving.replace(false) && inner.kind == Kind::Small { window.rest_in_corner() }
            None
        }
        WM_SIZE => {
            window.hide_for(hidden::MINIMIZED, wide.0 == SIZE_MINIMIZED as usize);
            if wide.0 != SIZE_MINIMIZED as usize {
                window.sync_size();
                if inner.pull.get().is_some() { window.draw_at_once() }
            }
            Some(0)
        }
        WM_WINDOWPOSCHANGED => { window.look_where(); None }       // WM_SIZE comes of this
        WM_DPICHANGED => {
            let scale = (wide.0 & 0xffff) as f64 / 96.0;
            let before = inner.scale.replace(scale);
            if window.fills_screen() { window.fill_again() }
            else if !inner.is_placing.get() {
                // SAFETY: with this message, Windows gives a rectangle.
                let mut to = unsafe { *(long.0 as *const RECT) };
                if let (Some(shape), Kind::Small) = (inner.shape.get(), inner.kind) {
                    to.bottom = to.top + ((to.right - to.left) as f64 / shape).round() as i32
                }
                window.put(to, SWP_NOACTIVATE);
            }
            if before != scale { window.sync_size() }
            Some(0)
        }
        WM_DISPLAYCHANGE => { if window.fills_screen() { window.fill_again() } None }
        WM_START_MOVING => { window.move_with_pointer(); Some(0) }
        _ => None,
    }
}

impl Window {
    /// What of the window is PPlay's.
    fn calculate(&self, wide: WPARAM, long: LPARAM) -> Option<isize> {
        if self.fills_screen() || self.0.kind == Kind::Small { return Some(0) }
        // SAFETY: with this message, Windows gives one of these two, depending on `wide`. Both begin with the rectangle.
        let area = unsafe { &mut *(long.0 as *mut RECT) };
        let before = *area;
        let result = unsafe { DefWindowProcW(self.hwnd(), WM_NCCALCSIZE, wide, long) };
        if unsafe { IsZoomed(self.hwnd()) }.as_bool() {
            // Maximized, it stands over the screen on every side by as much as its border.
            area.top = before.top + area.left - before.left;
            self.leave_taskbar(area);
        } else {
            // On Windows 11 this line is the border that one can see.
            area.top = before.top + self.look::<u32>(DWMWA_VISIBLE_FRAME_BORDER_THICKNESS).unwrap_or(0) as i32;
        }
        Some(result.0)
    }

    /// A taskbar that hides only comes back if a line is left for the pointer to touch.
    fn leave_taskbar(&self, area: &mut RECT) {
        let whole = info(unsafe { MonitorFromRect(area, MONITOR_DEFAULTTONEAREST) }).rcMonitor;
        let hides = |edge: u32| {
            let mut asked = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, uEdge: edge, rc: whole, ..Default::default() };
            unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut asked) != 0 }
        };
        if area.bottom >= whole.bottom && hides(ABE_BOTTOM) { area.bottom = whole.bottom - 1 }
        if area.top <= whole.top && hides(ABE_TOP) { area.top = whole.top + 1 }
        if area.left <= whole.left && hides(ABE_LEFT) { area.left = whole.left + 1 }
        if area.right >= whole.right && hides(ABE_RIGHT) { area.right = whole.right - 1 }
    }

    fn hit(&self, x: i32, y: i32) -> Option<isize> {
        if self.fills_screen() { return Some(HTCLIENT as isize) }
        let (hwnd, scale) = (self.hwnd(), self.0.scale.get());
        let zone = self.zone_at(x, y);
        let (width, height) = self.0.pixels.get();
        let mut at = POINT { x, y };
        unsafe { let _ = ScreenToClient(hwnd, &mut at); }
        if self.0.kind == Kind::Small {
            let edge = (8.0 * scale) as i32;
            let (left, right, top, bottom) = (at.x < edge, at.x >= width as i32 - edge, at.y < edge, at.y >= height as i32 - edge);
            return Some(match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT, (_, true, true, _) => HTTOPRIGHT, (true, _, _, true) => HTBOTTOMLEFT, (_, true, _, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT, (_, true, ..) => HTRIGHT, (_, _, true, _) => HTTOP, (_, _, _, true) => HTBOTTOM,
                _ if zone == Zone::Caption => HTCAPTION,
                _ => HTCLIENT,
            } as isize)
        }
        let is_maximized = unsafe { IsZoomed(hwnd) }.as_bool();
        let is_button = matches!(zone, Zone::Minimize | Zone::Maximize | Zone::Close);
        if !is_maximized {
            // The borders beside and below are outside of what PPlay draws, and Windows knows them.
            let result = unsafe { DefWindowProcW(hwnd, WM_NCHITTEST, WPARAM(0), LPARAM((y as u16 as isize) << 16 | x as u16 as isize)) }.0 as u32;
            if (HTLEFT..=HTBOTTOMRIGHT).contains(&result) { return Some(result as isize) }
            // The upper one isn't. On a button it is narrower, so that one doesn't miss the button.
            let dpi = (scale * 96.0) as u32;
            let edge = unsafe { GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
            if at.y < if is_button { edge / 2 } else { edge } {
                return Some(if at.x < 2 * edge { HTTOPLEFT } else if at.x >= width as i32 - if is_button { edge / 2 } else { 2 * edge } { HTTOPRIGHT }
                            else { HTTOP } as isize)
            }
        }
        // For HTMAXBUTTON, Windows 11 shows its layouts.
        Some(match zone {
            Zone::Content => HTCLIENT, Zone::Caption => HTCAPTION, Zone::Minimize => HTMINBUTTON, Zone::Maximize => HTMAXBUTTON,
            Zone::Close => HTCLOSE
        } as isize)
    }

    pub(super) fn zone_at(&self, x: i32, y: i32) -> Zone {
        let at = self.point_on_screen(x, y);
        // While the app is busy, nothing of it moves the window.
        self.0.app.try_borrow().ok().and_then(|app| exec::safely("a zone", || app.as_ref().map(|app| app.zone(at))).flatten()).unwrap_or_default()
    }

    fn limit(&self, long: LPARAM) {
        // SAFETY: with this message, Windows gives this to be changed.
        let limits = unsafe { &mut *(long.0 as *mut MINMAXINFO) };
        let (scale, hwnd) = (self.0.scale.get(), self.hwnd());
        let borders = if self.0.kind == Kind::Small || self.fills_screen() { Insets::ZERO } else {
            let (style, more) = unsafe { (GetWindowLongPtrW(hwnd, GWL_STYLE), GetWindowLongPtrW(hwnd, GWL_EXSTYLE)) };
            borders(WINDOW_STYLE(style as u32), WINDOW_EX_STYLE(more as u32), scale)
        };
        limits.ptMinTrackSize = POINT {
            x: (self.0.least.w * scale + borders.across()).ceil() as i32, y: (self.0.least.h * scale + borders.down()).ceil() as i32
        };
    }

    /// Looks how large it is now, and tells the app if that changed.
    pub(super) fn sync_size(&self) {
        let mut area = RECT::default();
        if unsafe { GetClientRect(self.hwnd(), &mut area) }.is_err() || area.right <= 0 || area.bottom <= 0 { return }
        let now = (area.right as u32, area.bottom as u32);
        self.0.pixels.set(now);
        let now = (now.0, now.1, self.0.scale.get());
        if self.0.told.replace(now) == now { return }
        self.ask_for_frame();
        self.tell(Event::Resized { size: self.size(), scale: now.2 });
    }

    fn look_where(&self) {
        let monitor = unsafe { MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST) };
        if self.0.monitor.replace(monitor) == monitor || self.0.app.try_borrow().is_ok_and(|app| app.is_none()) { return }
        self.0.period.set(office().state.period(monitor));
        // It may have been sent to another display while it filled one.
        if self.fills_screen() && !self.0.is_placing.get() { self.fill_again() }
        self.tell(Event::Displays);
    }

    fn put(&self, to: RECT, how: SET_WINDOW_POS_FLAGS) {
        unsafe { let _ = SetWindowPos(self.hwnd(), None, to.left, to.top, to.right - to.left, to.bottom - to.top, how | SWP_NOZORDER | SWP_NOOWNERZORDER); }
    }

    fn outer(&self) -> RECT { let mut frame = RECT::default(); unsafe { let _ = GetWindowRect(self.hwnd(), &mut frame); } frame }

    /// The display's space without the taskbar, in pixels.
    pub fn space(&self) -> Rect { space_of(self.0.monitor.get()) }

    // MARK: Full screen

    /// Over everything of the display it is on, and back to exactly where it was.
    pub fn fill_screen(&self, on: bool) {
        if on == self.fills_screen() || self.0.kind == Kind::Small { return }
        let hwnd = self.hwnd();
        unsafe {
            if on {
                let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                if IsIconic(hwnd).as_bool() { let _ = ShowWindow(hwnd, SW_RESTORE); }
                let _ = GetWindowPlacement(hwnd, &mut placement);
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                *self.0.full.borrow_mut() = Some(Before { style, frame: self.outer(), space: self.space(), placement });
                self.is_no_full_screen(false);
                self.has_border(false);
                // No longer maximized either, or Windows would put it back into the space beside the taskbar.
                SetWindowLongPtrW(hwnd, GWL_STYLE, style & !((FRAME | WS_MAXIMIZE).0 as isize));
                self.fill_again();
            } else {
                let Some(before) = self.0.full.take() else { return };
                self.is_no_full_screen(true);
                self.has_border(true);
                self.0.is_placing.set(true);
                let maximized = WS_MAXIMIZE.0 as isize;
                // Snapped to a side, it isn't where the placement says. And what stands right at once is never seen small on its way to maximized.
                let monitor = MonitorFromRect(&before.frame, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONULL);
                let is_there = !monitor.is_invalid() && (before.style & maximized == 0 || space_of(monitor) == before.space);
                if is_there {
                    SetWindowLongPtrW(hwnd, GWL_STYLE, before.style);
                    // Where it goes when it isn't maximized any more.
                    if before.style & maximized != 0 { let _ = SetWindowPlacement(hwnd, &before.placement); }
                    self.put(before.frame, SWP_FRAMECHANGED);
                }
                if !is_there || self.outer() != before.frame {
                    // The display is gone or has changed. Windows finds the place.
                    SetWindowLongPtrW(hwnd, GWL_STYLE, before.style & !maximized);
                    let _ = SetWindowPlacement(hwnd, &before.placement);
                    self.put(RECT::default(), SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE);
                }
                self.0.is_placing.set(false);
                self.sync_size();
            }
        }
    }

    fn fill_again(&self) {
        let whole = info(unsafe { MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST) }).rcMonitor;
        if self.outer() != whole || !self.0.is_placing.get() {
            let was = self.0.is_placing.replace(true);
            self.put(whole, SWP_FRAMECHANGED);
            self.0.is_placing.set(was);
        }
        self.sync_size();
    }

    pub fn fills_screen(&self) -> bool { self.0.full.borrow().is_some() }

    /// Windows 11 draws a line around every window and rounds its corners, also of one that fills the screen.
    fn has_border(&self, on: bool) {
        self.set_look(DWMWA_BORDER_COLOR, if on { DWMWA_COLOR_DEFAULT } else { DWMWA_COLOR_NONE });
        self.set_look::<DWM_WINDOW_CORNER_PREFERENCE>(DWMWA_WINDOW_CORNER_PREFERENCE, if on { DWMWCP_ROUND } else { DWMWCP_DONOTROUND });
    }

    /// Windows takes one that is maximized and has no title bar for one that fills the screen, and hides the taskbar.
    fn is_no_full_screen(&self, on: bool) {
        unsafe {
            if on { let _ = SetPropW(self.hwnd(), w!("NonRudeHWND"), Some(HANDLE(1 as _))); } else { let _ = RemovePropW(self.hwnd(), w!("NonRudeHWND")); }
        }
    }

    // MARK: Place

    pub fn show(&self) {
        unsafe { let _ = ShowWindow(self.hwnd(), if self.0.kind == Kind::Small { SW_SHOWNOACTIVATE } else { SW_SHOW }); }
        self.ask_for_frame();
    }
    pub fn hide(&self) { unsafe { let _ = ShowWindow(self.hwnd(), SW_HIDE); } }
    pub fn is_visible(&self) -> bool { unsafe { IsWindowVisible(self.hwnd()) }.as_bool() }
    pub fn is_focused(&self) -> bool { self.0.is_focused.get() }

    pub fn minimize(&self) { unsafe { let _ = ShowWindow(self.hwnd(), SW_MINIMIZE); } }
    pub fn is_maximized(&self) -> bool { !self.fills_screen() && unsafe { IsZoomed(self.hwnd()) }.as_bool() }
    pub fn set_maximized(&self, on: bool) {
        if self.fills_screen() || on == self.is_maximized() || self.0.kind == Kind::Small { return }
        unsafe { let _ = ShowWindow(self.hwnd(), if on { SW_MAXIMIZE } else { SW_RESTORE }); }
    }

    /// From wherever it is: hidden, minimized or behind others.
    pub fn bring_to_front(&self) {
        let hwnd = self.hwnd();
        unsafe {
            if IsIconic(hwnd).as_bool() { let _ = ShowWindow(hwnd, SW_RESTORE); } else if !self.is_visible() { self.show() }
            // Windows refuses it unless the viewer just did something with PPlay, and then lets its button in the taskbar glow.
            let _ = SetForegroundWindow(hwnd);
        }
    }

    /// To be kept for [`Opening::place`].
    pub fn place(&self) -> Place {
        let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let frame = match &*self.0.full.borrow() {
            Some(before) => { placement = before.placement; before.frame }
            None => { unsafe { let _ = GetWindowPlacement(self.hwnd(), &mut placement); } self.outer() }
        };
        let is_maximized = placement.showCmd == SW_SHOWMAXIMIZED.0 as u32 || placement.showCmd == SW_SHOWMINIMIZED.0 as u32
            && placement.flags.contains(WPF_RESTORETOMAXIMIZED);
        if placement.showCmd == SW_SHOWNORMAL.0 as u32 { return Place { rect: from_rect(frame), is_maximized } }
        // This one is counted from the corner of the space without the taskbar.
        let mut normal = from_rect(placement.rcNormalPosition);
        let screen = info(unsafe { MonitorFromRect(&placement.rcNormalPosition, MONITOR_DEFAULTTONEAREST) });
        normal = normal.offset((screen.rcWork.left - screen.rcMonitor.left) as f64, (screen.rcWork.top - screen.rcMonitor.top) as f64);
        Place { rect: normal, is_maximized }
    }

    /// In the screen's pixels, frame and all, as [`Window::place`] says it.
    pub fn move_to(&self, to: Rect) { if !self.fills_screen() && !self.is_maximized() { self.0.glide.cancel(); self.put(to_rect(to), SWP_NOACTIVATE) } }

    /// Gives the window the film's shape, so that nothing black is left around it. The small one keeps it from then on.
    pub fn fit(&self, shape: f64) {
        if !place::can_fit(shape) || self.fills_screen() { return }
        let scale = self.0.scale.get();
        if self.0.kind == Kind::Small {
            self.0.shape.set(Some(shape));
            let frame = from_rect(self.outer());
            let height = (frame.w / shape).round();
            return self.put(to_rect(rect(frame.x, frame.max_y() - height, frame.w, height)), SWP_NOACTIVATE)
        }
        if self.is_maximized() { self.set_maximized(false) }
        // Only what PPlay draws has the shape. The rest is as wide as it is now.
        let (frame, (width, height)) = (from_rect(self.outer()), self.0.pixels.get());
        let (across, down) = (frame.w - width as f64, frame.h - height as f64);
        // The space that one can see it in is larger by the borders that one can't.
        let space = self.space();
        let space = rect(space.x - across / 2.0, space.y, space.w + across, space.h + across / 2.0);
        let inner = place::shaped(rect(frame.x, frame.y, width as f64, height as f64), shape, rect(space.x, space.y, space.w - across, space.h - down),
                                  size(self.0.least.w * scale, self.0.least.h * scale));
        self.glide_to(rect(inner.x, inner.y, inner.w + across, inner.h + down));
    }

    /// Width by height, to be kept while it is pulled. `None` for any.
    pub fn set_shape(&self, shape: Option<f64>) { self.0.shape.set(shape.filter(|shape| place::can_fit(*shape))) }

    /// The pointer that is down takes the window with it, until it is let go.
    pub fn start_moving(&self) { unsafe { let _ = PostMessageW(Some(self.hwnd()), WM_START_MOVING, WPARAM(0), LPARAM(0)); } }

    fn move_with_pointer(&self) {
        if self.fills_screen() || !self.let_go_of_pointer() { return }
        let mut at = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut at);
            let long = LPARAM((at.y as u16 as isize) << 16 | at.x as u16 as isize);
            office().deep(|| DefWindowProcW(self.hwnd(), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), long));
        }
    }

    fn rest_in_corner(&self) {
        let scale = self.0.scale.get();
        let space = space_of(unsafe { MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST) });
        let frame = from_rect(self.outer());
        if let Some((x, y)) = place::corner(frame, space, MARGIN * scale, NEAR * scale) { self.glide_to(rect(x, y, frame.w, frame.h)) }
    }

    fn glide_to(&self, to: Rect) {
        let from = from_rect(self.outer());
        if from == to { return }
        if office().state.now().reduces_motion || self.is_hidden() || !self.is_visible() { return self.put(to_rect(to), SWP_NOACTIVATE) }
        // The window is gone when nothing else holds it, and then there is nothing to move.
        let window = std::rc::Rc::downgrade(&self.0);
        self.0.glide.start(async move {
            const LENGTH: f64 = 0.25;
            let begin = clock::now();
            loop {
                let part = ((clock::now() - begin).as_secs_f64() / LENGTH).min(1.0);
                let Some(window) = window.upgrade().map(Window) else { return };
                let eased = 1.0 - (1.0 - part).powi(3);
                let way = |from: f64, to: f64| from + (to - from) * eased;
                window.put(to_rect(rect(way(from.x, to.x), way(from.y, to.y), way(from.w, to.w), way(from.h, to.h))), SWP_NOACTIVATE);
                if part >= 1.0 { return }
                let period = window.0.period.get();
                drop(window);
                exec::sleep(period).await;
            }
        });
    }

    pub fn set_title(&self, title: &str) { unsafe { let _ = SetWindowTextW(self.hwnd(), &wide(title)); } }

    /// Where the viewer sees it, without the borders that nobody sees.
    pub(super) fn seen(&self) -> RECT { self.look(DWMWA_EXTENDED_FRAME_BOUNDS as DWMWINDOWATTRIBUTE).unwrap_or_else(|| self.outer()) }
}
