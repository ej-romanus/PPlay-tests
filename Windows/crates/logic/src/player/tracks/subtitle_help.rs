//! Shows subtitles to someone who has the sound off or skipped back to hear a line again.

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use pplay_base::{Signal, TaskSlot, sleep};

use crate::player::PlaybackSettings;

/// What the help does with the player's model.
pub trait LendsSubtitles {
    /// Shows some for a while, if the viewer has none on and can read some. False if it didn't.
    fn lend_subtitles(&self) -> bool;
    fn take_subtitles_back(&self);
}

/// Shows subtitles to someone who has the sound off or, if they want that, who skipped back to hear a line again. What they
/// chose comes back afterwards.
pub struct SubtitleHelp {
    /// They are there for a few seconds only, which the screen says.
    pub is_short: Signal<bool>,
    /// How many, as the viewer set it when they last came.
    pub seconds: Signal<i64>,
    model: Weak<dyn LendsSubtitles>,
    length: Option<Duration>,
    is_muted: Cell<bool>,
    ending: TaskSlot,
}

impl SubtitleHelp {
    pub fn new(model: Weak<dyn LendsSubtitles>) -> Rc<SubtitleHelp> { SubtitleHelp::with(model, None) }

    /// - `length`: instead of what the viewer set.
    pub fn with(model: Weak<dyn LendsSubtitles>, length: Option<Duration>) -> Rc<SubtitleHelp> {
        let seconds = Signal::new(PlaybackSettings::USUAL_SUBTITLE_TIME);
        Rc::new(SubtitleHelp { is_short: Signal::new(false), seconds, model, length, is_muted: Cell::new(false), ending: TaskSlot::new() })
    }

    fn lend(&self) -> bool { self.model.upgrade().is_some_and(|model| model.lend_subtitles()) }
    fn take_back(&self) { if let Some(model) = self.model.upgrade() { model.take_subtitles_back() } }

    pub fn skipped(self: &Rc<Self>, way: f64) {
        if !(way < 0.0 && PlaybackSettings::subtitles_after_skip() && !self.is_muted.get() && self.lend()) { return }
        self.seconds.set(PlaybackSettings::subtitle_seconds());
        self.is_short.set(true);
        let (this, length) = (Rc::downgrade(self), self.length.unwrap_or(Duration::from_secs(self.seconds.peek() as u64)));
        self.ending.start(async move {
            sleep(length).await;
            let Some(this) = this.upgrade() else { return };
            this.is_short.set(false);
            this.take_back();
        });
    }

    pub fn sound_is(&self, off: bool) {
        self.is_muted.set(off && PlaybackSettings::subtitles_while_muted());
        self.stop();
        if self.is_muted.get() { self.lend(); } else { self.take_back() }
    }

    /// Call it when the film's subtitles become known, or more were found.
    pub fn look(&self) { if self.is_muted.get() { self.lend(); } }

    pub fn stop(&self) {
        self.ending.cancel();
        self.is_short.set(false);
    }
}
