//! What the computer is doing with PPlay. Whoever has the window fills it.

use std::cell::Cell;

thread_local! {
    static IS_IN_FRONT: Cell<bool> = const { Cell::new(true) };
    static IS_AWAY: Cell<bool> = const { Cell::new(false) };
    static READS_ALOUD: Cell<bool> = const { Cell::new(false) };
}

pub struct Device;

impl Device {
    /// The viewer is using PPlay right now.
    pub fn is_in_front() -> bool { IS_IN_FRONT.get() }
    pub fn set_is_in_front(is: bool) { IS_IN_FRONT.set(is) }

    /// Nobody can see its window.
    pub fn is_away() -> bool { IS_AWAY.get() }
    pub fn set_is_away(is: bool) { IS_AWAY.set(is) }

    /// Someone hears what is on the screen, so nothing on it may go away by itself. They find a button by listening, which takes longer than a look.
    pub fn reads_aloud() -> bool { READS_ALOUD.get() }
    pub fn set_reads_aloud(is: bool) { READS_ALOUD.set(is) }
}
