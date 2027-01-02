//! PPlay's button in the taskbar: how far the downloads are, and the film's buttons below the small picture of the window.

use std::cell::{Cell, RefCell};
use std::sync::OnceLock;

use windows::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, GetSystemMetrics, HICON, ICONINFO, RegisterWindowMessageW, SM_CXSMICON};
use windows::core::w;

use super::{Window, input::Source};
use crate::{Key, TaskButton};

/// Windows takes the buttons once, and only changes them afterwards.
const MOST: usize = 3;

#[derive(Default)]
pub(crate) struct Taskbar {
    list: RefCell<Option<ITaskbarList3>>,
    progress: Cell<Option<u8>>,
    buttons: RefCell<Vec<TaskButton>>,
    has_buttons: Cell<bool>,
    /// The button in the taskbar is there. Before that, nothing of this works.
    is_there: Cell<bool>,
    icons: RefCell<Vec<((Key, bool), HICON)>>,
}

/// What Windows calls the message that says so. It comes again when Explorer starts again.
pub(super) fn made() -> u32 {
    static MADE: OnceLock<u32> = OnceLock::new();
    *MADE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) })
}

pub(super) fn clicked(window: &Window, number: u32) {
    let key = window.0.taskbar.buttons.borrow().get(number as usize).map(|button| button.key.clone());
    if let Some(key) = key { window.media_key(key, Source::Controls); }
}

impl Taskbar {
    pub(super) fn begin(&self, window: &Window) {
        self.is_there.set(true);
        self.has_buttons.set(false);
        if self.progress.get().is_some() { self.show_progress(window) }
        if !self.buttons.borrow().is_empty() { self.show_buttons(window) }
    }

    fn list(&self) -> Option<ITaskbarList3> {
        if !self.is_there.get() { return None }
        let mut list = self.list.borrow_mut();
        if list.is_none() {
            let made = unsafe { CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER).and_then(|list| list.HrInit().map(|()| list)) };
            *list = made.inspect_err(|error| log::info!("No taskbar: {error}")).ok();
        }
        list.clone()
    }

    fn show_progress(&self, window: &Window) {
        let Some(list) = self.list() else { return };
        unsafe {
            let _ = match self.progress.get() {
                Some(share) => list.SetProgressValue(window.hwnd(), share as u64, 100),
                None => list.SetProgressState(window.hwnd(), TBPF_NOPROGRESS),
            };
        }
    }

    fn show_buttons(&self, window: &Window) {
        let Some(list) = self.list() else { return };
        let buttons = self.buttons.borrow();
        let is_light = super::system::taskbar_is_light();
        let all: [THUMBBUTTON; MOST] = std::array::from_fn(|index| {
            let mut made = THUMBBUTTON { dwMask: THB_FLAGS | THB_ICON | THB_TOOLTIP, iId: index as u32, dwFlags: THBF_HIDDEN, ..Default::default() };
            if let Some(button) = buttons.get(index) {
                made.dwFlags = if button.is_on { THBF_ENABLED } else { THBF_DISABLED };
                made.hIcon = self.icon(&button.key, is_light);
                for (place, unit) in made.szTip.iter_mut().take(259).zip(button.name.encode_utf16()) { *place = unit }
            }
            made
        });
        let result = unsafe {
            if self.has_buttons.replace(true) { list.ThumbBarUpdateButtons(window.hwnd(), &all) } else { list.ThumbBarAddButtons(window.hwnd(), &all) }
        };
        if let Err(error) = result { log::info!("No buttons in the taskbar: {error}") }
    }

    fn icon(&self, key: &Key, is_light: bool) -> HICON {
        let mut icons = self.icons.borrow_mut();
        if let Some((_, icon)) = icons.iter().find(|((other, light), _)| other == key && *light == is_light) { return *icon }
        let icon = make_icon(key, if is_light { 0 } else { 255 }, unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize).unwrap_or_default();
        icons.push(((key.clone(), is_light), icon));
        icon
    }
}

impl Drop for Taskbar { fn drop(&mut self) { for (_, icon) in self.icons.borrow_mut().drain(..) { unsafe { let _ = DestroyIcon(icon); } } } }

impl Window {
    /// How far something is, from 0 to 1. `None` for nothing.
    pub fn set_progress(&self, share: Option<f64>) {
        let share = share.map(|share| (share.clamp(0.0, 1.0) * 100.0).round() as u8);
        if self.0.taskbar.progress.replace(share) != share { self.0.taskbar.show_progress(self) }
    }

    /// The film's buttons below the small picture of the window, three at most. None when no film plays.
    pub fn set_task_buttons(&self, buttons: &[TaskButton]) {
        let taskbar = &self.0.taskbar;
        if *taskbar.buttons.borrow() == buttons { return }
        *taskbar.buttons.borrow_mut() = buttons.iter().take(MOST).cloned().collect();
        taskbar.show_buttons(self);
    }
}

/// How much of a point is in the sign of a key, both from 0 to 1.
fn is_in(key: &Key, x: f64, y: f64) -> bool {
    // A triangle that points to the right, from `left` on.
    let arrow = |x: f64, left: f64, width: f64| x >= left && x <= left + width && (y - 0.5).abs() <= 0.36 * (1.0 - (x - left) / width);
    match key {
        Key::Pause => (0.14..=0.86).contains(&y) && ((0.2..=0.4).contains(&x) || (0.6..=0.8).contains(&x)),
        Key::Next => arrow(x, 0.16, 0.54) || (0.72..=0.84).contains(&x) && (0.14..=0.86).contains(&y),
        Key::Previous => is_in(&Key::Next, 1.0 - x, y),
        _ => arrow(x, 0.22, 0.64),
    }
}

/// Grey from 0 to 1 for each pixel, from 16 points in each.
fn sign(key: &Key, side: usize) -> Vec<f64> {
    let share = |column: usize, row: usize| (0..16).filter(|dot| {
        let at = |pixel: usize, part: usize| (pixel as f64 + (part as f64 + 0.5) / 4.0) / side as f64;
        is_in(key, at(column, dot % 4), at(row, dot / 4))
    }).count() as f64 / 16.0;
    (0..side * side).map(|index| share(index % side, index / side)).collect()
}

fn make_icon(key: &Key, white: u8, side: usize) -> Option<HICON> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: side as i32, biHeight: -(side as i32), biPlanes: 1, biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let mut pixels = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0).ok()?;
        // SAFETY: the picture has as many pixels of four bytes, and lives until it is deleted below.
        let pixels = std::slice::from_raw_parts_mut(pixels.cast::<[u8; 4]>(), side * side);
        for (pixel, share) in pixels.iter_mut().zip(sign(key, side)) { *pixel = [white, white, white, (share * 255.0).round() as u8] }
        let mask = CreateBitmap(side as i32, side as i32, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color }).ok();
        let _ = (DeleteObject(color.into()), DeleteObject(mask.into()));
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_are_where_they_belong() {
        let column = |key: Key, at: usize| { let sign = sign(&key, 16); (0..16).map(|row| sign[row * 16 + at]).sum::<f64>() };
        assert!(column(Key::Play, 4) > column(Key::Play, 10) && column(Key::Play, 15) == 0.0);
        assert!(column(Key::Pause, 8) == 0.0 && column(Key::Pause, 4) > 10.0);
        assert_eq!(column(Key::Next, 12), column(Key::Previous, 3));
    }
}
