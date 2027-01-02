//! What the showing thread sleeps with, and how urgent it is while a film plays.

use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_EVENT, WAIT_OBJECT_0};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Threading::*;
use windows::core::{PCWSTR, w};

use crate::bell::Bell;

/// A handle that is closed when it goes.
pub struct Handle(pub HANDLE);
// SAFETY: a handle is a number that every thread of the process may use.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    // SAFETY: it is ours, and nobody waits for it any more.
    fn drop(&mut self) { if !self.0.is_invalid() { let _ = unsafe { CloseHandle(self.0) }; } }
}

/// Wakes one who waits, once.
pub struct Event(Handle);
impl Event {
    // SAFETY: plain calls. Without an event, which only happens when Windows has no memory left, nobody is woken and sleeps end by themselves.
    pub fn new() -> Event { Event(Handle(unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.unwrap_or_default())) }
    pub fn set(&self) { let _ = unsafe { SetEvent(self.0.0) }; }
    pub fn handle(&self) -> HANDLE { self.0.0 }
}
impl Default for Event { fn default() -> Event { Event::new() } }

/// Without a screen: until somebody rings, or so long.
pub(crate) fn listen(bell: &Bell, most: Option<Duration>) {
    thread_local!(static SLEEPER: Sleeper = Sleeper::new());
    SLEEPER.with(|sleeper| sleeper.sleep(bell, most.map(|most| (most.as_nanos() / 100).min(i64::MAX as u128) as i64), None));
}

/// Waits for a thread's end. `true` if Windows ended it, which it does with all others first when the program ends: then nobody may join it any more.
pub(crate) fn was_killed(thread: &std::thread::JoinHandle<()>) -> bool {
    use std::os::windows::io::AsRawHandle;
    // SAFETY: the handle lives as long as `thread`.
    unsafe { WaitForSingleObject(HANDLE(thread.as_raw_handle()), INFINITE) };
    !thread.is_finished()
}

/// Sleeps to a tenth of a millisecond, without making the whole computer count faster.
pub struct Sleeper { timer: Option<Handle>, is_fine: bool, task: Option<HANDLE>, counts_faster: bool }
impl Sleeper {
    pub fn new() -> Sleeper {
        let make = |flags| unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), flags, TIMER_ALL_ACCESS.0) }.ok().map(Handle);
        // Since Windows 10 1803. Before that timers are as coarse as the computer's clock.
        let fine = make(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION);
        let is_fine = fine.is_some();
        Sleeper { timer: fine.or_else(|| make(0)), is_fine, task: None, counts_faster: false }
    }

    /// - `left`: how long at most, in tenths of a microsecond.
    /// - `room`: what tells when the screen takes another picture.
    ///
    /// Returns whether it does.
    pub fn sleep(&self, bell: &Bell, left: Option<i64>, room: Option<HANDLE>) -> bool {
        if left.is_some_and(|left| left <= 0) { return false }
        let mut handles = [bell.event().handle(), HANDLE::default(), HANDLE::default()];
        let (mut count, mut most, mut room_at) = (1, INFINITE, usize::MAX);
        if let Some(room) = room { (handles[count], room_at) = (room, count); count += 1 }
        if let Some(left) = left {
            let due = -left;
            // SAFETY: the time lives for the call, and nobody is called back.
            match &self.timer {
                Some(timer) if unsafe { SetWaitableTimer(timer.0, &due, 0, None, None, false) }.is_ok() => { handles[count] = timer.0; count += 1 }
                _ => most = (left / 10_000 + 1).min(i64::from(INFINITE - 1)) as u32,
            }
        }
        // SAFETY: all of them live for the call.
        let woken = unsafe { WaitForMultipleObjects(&handles[..count], false, most) };
        woken == WAIT_EVENT(WAIT_OBJECT_0.0 + room_at.min(64) as u32)
    }

    /// Before everything that isn't a film, and only as long as one plays.
    pub fn hurry(&mut self, on: bool) {
        // SAFETY: called on the thread that it is for, and given back once.
        unsafe {
            if on && self.task.is_none() {
                let mut index = 0;
                self.task = AvSetMmThreadCharacteristicsW(w!("Playback"), &mut index).ok();
            } else if !on && let Some(task) = self.task.take() { let _ = AvRevertMmThreadCharacteristics(task); }
            if !self.is_fine && on != self.counts_faster { self.counts_faster = on; if on { timeBeginPeriod(1); } else { timeEndPeriod(1); } }
        }
    }
}
impl Drop for Sleeper { fn drop(&mut self) { self.hurry(false) } }
