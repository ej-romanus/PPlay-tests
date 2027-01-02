//! Lets the display draw as often as the film has pictures, and puts it back. Only where the viewer switched that on, and only while a film fills the display.
//!
//! It takes the display a second or two, in which it is black, so all of this runs on a thread of its own. What was changed is written down before it is, so that
//! [`repair`] can put it back at the next start, whatever happened to this one.

use std::path::PathBuf;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pplay_reel::held;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::*;
use windows::core::PCWSTR;

use crate::matching::{choose, is_fine};

/// What a film on a display wants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish { pub window: isize, /// Of the film, and of the display as it is now.
    pub fps: f64, pub hertz: f64, pub saves: bool }

struct Keeper { wish: Option<Wish>, since: Option<Instant>, is_new: bool, is_busy: bool, /// The display that was changed.
    changed: Option<Vec<u16>> }
static KEEPER: Mutex<Keeper> = Mutex::new(Keeper { wish: None, since: None, is_new: false, is_busy: false, changed: None });
static RUNG: Condvar = Condvar::new();
/// The next episode often begins right after this one, and wants the same.
const STAYS: Duration = Duration::from_secs(3);

/// What is wanted from now on. `None`: the display as it was, in a few seconds unless there is another wish by then.
pub fn wish(wish: Option<Wish>) {
    let mut keeper = held(&KEEPER);
    if keeper.wish == wish { return }
    if wish.is_none() && keeper.changed.is_none() && !keeper.is_busy { keeper.wish = None; return }
    (keeper.wish, keeper.since, keeper.is_new) = (wish, Some(Instant::now()), true);
    if std::mem::replace(&mut keeper.is_busy, true) { RUNG.notify_all(); return }
    drop(keeper);
    if std::thread::Builder::new().name("PPlay display".into()).spawn(work).is_err() { held(&KEEPER).is_busy = false }
}

fn work() {
    let mut keeper = held(&KEEPER);
    loop {
        if !std::mem::take(&mut keeper.is_new) { keeper.is_busy = false; return }
        let Some(wish) = keeper.wish else {
            let until = keeper.since.map_or(Duration::ZERO, |since| STAYS.saturating_sub(since.elapsed()));
            if !until.is_zero() {
                keeper.is_new = true;
                keeper = RUNG.wait_timeout(keeper, until).unwrap_or_else(PoisonError::into_inner).0;
            } else if let Some(device) = keeper.changed.take() { drop(keeper); put_back(&device); keeper = held(&KEEPER) }
            continue
        };
        let changed = keeper.changed.clone();
        drop(keeper);
        let device = device_of(wish.window);
        // The window went to another display.
        let is_same = changed.as_ref().is_some_and(|changed| Some(changed) == device.as_ref());
        let mut now = changed.clone();
        if let Some(changed) = changed.filter(|_| !is_same) { put_back(&changed); now = None }
        if let Some(device) = device {
            let modes = modes(&device);
            let rates: Vec<u32> = modes.iter().map(|mode| mode.dmDisplayFrequency).collect();
            match choose(&rates, wish.hertz, wish.fps, true, wish.saves) {
                Some(rate) => if let Some(mode) = modes.iter().find(|mode| mode.dmDisplayFrequency == rate) && change(&device, mode) { now = Some(device) },
                // It was changed for a film of before, and this one has no use for that.
                None if is_same && !is_fine(wish.hertz, wish.fps) => { put_back(&device); now = None }
                None => {}
            }
        }
        keeper = held(&KEEPER);
        keeper.changed = now;
    }
}

/// At once, for when the app ends or breaks. Does nothing if nothing was changed.
pub fn put_all_back() {
    // Whoever calls this may have been in the middle of it, so it doesn't wait.
    let Ok(mut keeper) = KEEPER.try_lock() else { return repair() };
    keeper.wish = None;
    let changed = keeper.changed.take();
    drop(keeper);
    match changed { Some(device) => put_back(&device), None => repair() }
}

/// At the app's start: puts back what was left behind when it ended in the middle of a film.
pub fn repair() {
    let Ok(bytes) = std::fs::read(note()) else { return };
    let device: Vec<u16> = String::from_utf8_lossy(&bytes).encode_utf16().chain([0]).collect();
    log::info!("the display goes back to its own rate");
    put_back(&device);
}

fn note() -> PathBuf { pplay_base::places::kept().join("display.txt") }

fn device_of(window: isize) -> Option<Vec<u16>> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: the longer of the two kinds begins with the shorter, and its size says which it is. A window that is gone gives the nearest display.
    let knows = unsafe { GetMonitorInfoW(MonitorFromWindow(HWND(window as _), MONITOR_DEFAULTTONEAREST), (&raw mut info).cast()).as_bool() };
    let end = info.szDevice.iter().position(|unit| *unit == 0)?;
    (knows && end > 0).then(|| info.szDevice[..=end].to_vec())
}

/// What the display can do besides, in the size that it has.
fn modes(device: &[u16]) -> Vec<DEVMODEW> {
    let device = PCWSTR(device.as_ptr());
    let fresh = || DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    let mut now = fresh();
    // SAFETY: the name ends with a 0, and each place says how large it is.
    if !unsafe { EnumDisplaySettingsExW(device, ENUM_CURRENT_SETTINGS, &mut now, ENUM_DISPLAY_SETTINGS_FLAGS(0)) }.as_bool() { return Vec::new() }
    let lines = |mode: &DEVMODEW| unsafe { mode.Anonymous2.dmDisplayFlags } & DM_INTERLACED.0;
    (0..).map_while(|number| {
        let mut mode = fresh();
        unsafe { EnumDisplaySettingsExW(device, ENUM_DISPLAY_SETTINGS_MODE(number), &mut mode, ENUM_DISPLAY_SETTINGS_FLAGS(0)) }.as_bool().then_some(mode)
    }).filter(|mode| (mode.dmPelsWidth, mode.dmPelsHeight, mode.dmBitsPerPel) == (now.dmPelsWidth, now.dmPelsHeight, now.dmBitsPerPel) && lines(mode) == 0).collect()
}

fn change(device: &[u16], mode: &DEVMODEW) -> bool {
    let mut mode = *mode;
    mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;
    let name = PCWSTR(device.as_ptr());
    // SAFETY: the name ends with a 0, and the mode lives for the calls.
    if unsafe { ChangeDisplaySettingsExW(name, Some(&mode), None, CDS_TEST | CDS_FULLSCREEN, None) } != DISP_CHANGE_SUCCESSFUL { return false }
    let words = String::from_utf16_lossy(&device[..device.len() - 1]);
    // Without a note nobody could put it back after a crash.
    if let Err(error) = pplay_base::places::write_whole(&note(), words.as_bytes()) { log::warn!("the display stays as it is: {error}"); return false }
    // `CDS_FULLSCREEN` means "only for now": Windows keeps the viewer's own in its books.
    let result = unsafe { ChangeDisplaySettingsExW(name, Some(&mode), None, CDS_FULLSCREEN, None) };
    log::info!("the display draws {} times a second for the film: {result:?}", mode.dmDisplayFrequency);
    if result != DISP_CHANGE_SUCCESSFUL { put_back(device); return false }
    true
}

fn put_back(device: &[u16]) {
    // SAFETY: the name ends with a 0. No mode means the one in Windows' books.
    let result = unsafe { ChangeDisplaySettingsExW(PCWSTR(device.as_ptr()), None, None, CDS_TYPE(0), None) };
    log::info!("the display is as it was: {result:?}");
    // A display that isn't there any more has nothing to be put back.
    let _ = std::fs::remove_file(note());
}
