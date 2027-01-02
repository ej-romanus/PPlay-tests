//! The time as the app sees it. Everything that moves or waits asks here, so a test, or a picture of a page, can turn the clock on
//! instead of waiting.

use std::cell::Cell;
use std::time::{Duration, Instant};

thread_local! {
    /// How far the clock was turned on by hand.
    static AHEAD: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

pub fn now() -> Instant { Instant::now() + AHEAD.get() }

/// Turns it on by this much.
pub fn turn(by: Duration) { AHEAD.set(AHEAD.get() + by) }
