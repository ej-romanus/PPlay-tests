//! What wakes the showing thread.

use std::sync::atomic::{AtomicBool, Ordering};

use pplay_reel::Wakes;

/// One ring is enough, however often it comes before somebody listens.
pub struct Bell {
    hungry: AtomicBool,
    #[cfg(windows)]
    event: crate::windows::sleep::Event,
    #[cfg(not(windows))]
    rung: (std::sync::Mutex<bool>, std::sync::Condvar),
}
impl Bell {
    pub fn new() -> Bell {
        Bell {
            hungry: AtomicBool::new(false),
            #[cfg(windows)]
            event: crate::windows::sleep::Event::new(),
            #[cfg(not(windows))]
            rung: Default::default(),
        }
    }
    pub(crate) fn is_hungry(&self, is: bool) { if is || self.hungry.load(Ordering::Relaxed) { self.hungry.store(is, Ordering::SeqCst) } }
    /// Rings only if somebody waits for a picture.
    pub(crate) fn feed(&self) { if self.hungry.swap(false, Ordering::SeqCst) { self.ring() } }

    #[cfg(windows)]
    pub fn ring(&self) { self.event.set() }
    #[cfg(windows)]
    pub(crate) fn event(&self) -> &crate::windows::sleep::Event { &self.event }

    #[cfg(not(windows))]
    pub fn ring(&self) { *pplay_reel::held(&self.rung.0) = true; self.rung.1.notify_all() }
    #[cfg(not(windows))]
    pub(crate) fn listen(&self, most: Option<std::time::Duration>) {
        let mut rung = pplay_reel::held(&self.rung.0);
        let until = most.map(|most| std::time::Instant::now() + most);
        while !*rung {
            rung = match until {
                None => self.rung.1.wait(rung).unwrap_or_else(std::sync::PoisonError::into_inner),
                Some(until) => {
                    let left = until.saturating_duration_since(std::time::Instant::now());
                    if left.is_zero() { break }
                    self.rung.1.wait_timeout(rung, left).unwrap_or_else(std::sync::PoisonError::into_inner).0
                }
            };
        }
        *rung = false;
    }
}
impl Default for Bell { fn default() -> Bell { Bell::new() } }
impl Wakes for Bell { fn wake(&self) { self.ring() } }
