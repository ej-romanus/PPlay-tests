//! Whether anyone can see a window. Behind another that is as large as the screen, nothing has to be drawn, and a film needs no pictures.
//!
//! Nothing here asks again and again. Windows says when another window comes to the front, and while one covers PPlay's, it says whatever
//! that one does. Only a single window that covers all of it counts: then there is one thing to watch, and no way to miss that it is gone.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, RGN_ERROR};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{Window, hidden, office};

#[derive(Default)]
pub(crate) struct Cover {
    /// What goes on in front of everything.
    front: Cell<Option<[HWINEVENTHOOK; 3]>>,
    /// What covers which window, and what listens to it.
    over: RefCell<Vec<(HWND, HWND, HWINEVENTHOOK)>>,
    /// When something is in front again, it is looked at once, a moment later.
    look: pplay_base::TaskSlot,
}

impl Cover {
    pub(super) fn begin(&self) {
        let hook = |first, last| unsafe { SetWinEventHook(first, last, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT) };
        if self.front.get().is_none() {
            self.front.set(Some([hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), hook(EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
                                 hook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND)]));
        }
    }

    pub(super) fn end(&self) {
        self.look.cancel();
        for hook in self.front.take().into_iter().flatten() { unsafe { let _ = UnhookWinEvent(hook); } }
        for (_, _, hook) in self.over.borrow_mut().drain(..) { unsafe { let _ = UnhookWinEvent(hook); } }
    }

    pub(super) fn forget(&self, window: &Window) {
        let hwnd = window.hwnd();
        self.over.borrow_mut().retain(|(under, _, hook)| { if *under == hwnd { unsafe { let _ = UnhookWinEvent(*hook); } } *under != hwnd });
    }

    /// Looks a moment later, because a window that opens or grows takes that long.
    pub(super) fn look_soon(&self) {
        self.look.start(async {
            pplay_base::exec::millis(300).await;
            let office = office();
            for window in office.list() { office.cover.look_at(&window) }
        });
    }

    fn look_at(&self, window: &Window) {
        let hwnd = window.hwnd();
        window.hide_for(hidden::ELSEWHERE, is_cloaked(hwnd) && !window.0.is_cloaked.get());
        let over = if unsafe { IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() } { None } else { what_covers(hwnd, window.seen()) };
        if self.over.borrow().iter().find(|(under, ..)| *under == hwnd).map(|(_, over, _)| *over) == over { return }
        self.forget(window);
        if let Some(over) = over {
            let mut process = 0;
            let thread = unsafe { GetWindowThreadProcessId(over, Some(&mut process)) };
            let hook = unsafe { SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_UNCLOAKED, None, Some(changed), process, thread, WINEVENT_OUTOFCONTEXT) };
            // Without it, nothing would say when it is gone.
            if hook.is_invalid() { return window.hide_for(hidden::COVERED, false) }
            self.over.borrow_mut().push((hwnd, over, hook));
        }
        window.hide_for(hidden::COVERED, over.is_some());
    }
}

unsafe extern "system" fn changed(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if event < EVENT_OBJECT_CREATE { office().cover.look_soon(); return }
    // Also the pointer and the caret are such objects.
    if object != OBJID_WINDOW.0 || child != 0 { return }
    let office = office();
    if !office.cover.over.borrow().iter().any(|(_, over, _)| *over == hwnd) { return }
    // At once, and not a moment later: now it can be seen.
    for window in office.list() { office.cover.look_at(&window) }
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut why = 0_u32;
    unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut why).cast(), 4) }.is_ok() && why != 0
}

/// A window in front of this one that leaves nothing of it to see.
fn what_covers(hwnd: HWND, area: RECT) -> Option<HWND> {
    let mut next = hwnd;
    // There may be hundreds, but most can't be seen, and that is asked first.
    while let Ok(over) = unsafe { GetWindow(next, GW_HWNDPREV) } {
        next = over;
        if unsafe { !IsWindowVisible(over).as_bool() || IsIconic(over).as_bool() } { continue }
        let more = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(over, GWL_EXSTYLE) } as u32);
        // Something may shine through these.
        if more.0 & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) != 0 { continue }
        let mut frame = RECT::default();
        if unsafe { DwmGetWindowAttribute(over, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut frame).cast(), size_of::<RECT>() as u32) }.is_err() { continue }
        if frame.left > area.left || frame.top > area.top || frame.right < area.right || frame.bottom < area.bottom || is_cloaked(over) { continue }
        let mut part = RECT::default();
        if unsafe { GetWindowRgnBox(over, &mut part) } == RGN_ERROR { return Some(over) }
    }
    None
}
