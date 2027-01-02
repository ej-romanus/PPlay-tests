//! The first moment.

use std::cell::Cell;

use pplay_base::exec::millis;
use pplay_ui::{Animation, El, color, els, empty, part, with_animation, zstack};

use crate::env::LookCx;
use crate::look::mark_half;
use crate::motion::{Openings, Showcase};

thread_local! {
    /// Once for each start.
    static HAS_PLAYED: Cell<bool> = const { Cell::new(false) };
    /// The name on Home's large card can be seen. Without it there would be a hole in the page for a moment.
    static HOME_HAS_NAME: Cell<bool> = const { Cell::new(false) };
}

pub struct Intro;
impl Intro {
    pub fn home_has_name() { HOME_HAS_NAME.set(true) }
    /// Nobody waits for it in a test.
    pub fn skip() { HAS_PLAYED.set(true) }
}

/// The mark stands in the middle until Home is laid out below it. Then its two halves part, and Home is there. The app can already be used in that
/// moment.
///
/// For whoever wants less motion, or has the screen read aloud, it only fades, once the name on the large card is there.
#[track_caller]
pub fn intro() -> El {
    part(|cx| {
        let (is_gone, is_over, is_plain, theme) = (cx.state(|| false), cx.state(|| HAS_PLAYED.get() || Showcase::is_on()), *cx.keep(|| !Openings::is_wanted()), cx.theme());
        if is_over.get() { return empty() }
        let parts = is_gone.get() && !is_plain;
        let (away, shown) = (if parts { 60.0 } else { 0.0 }, if is_gone.get() { 0.0 } else { 1.0 });
        zstack(els![
            color(theme.background).opacity(shown),
            zstack(els![mark_half("icon-markback", 78.0).fg(theme.muted).offset(away, 0.0), mark_half("icon-markfront", 78.0).fg(theme.ink).offset(-away, 0.0)])
                .frame(92.0, 78.0).opacity(shown).scale(if parts { 2.2 } else { 1.0 }),
        ]).allows_hit_testing(false).accessibility_hidden(true).task(move || async move {
            HAS_PLAYED.set(true);
            // While Home is laid out for the first time nothing of this would be seen.
            Openings::quiet().await;
            if is_plain {
                // Never waits long: on the first day there is no large card yet.
                for _ in 0..25 { if HOME_HAS_NAME.get() { break } millis(16).await }
                with_animation(Animation::ease_out(0.15), || is_gone.set(true));
                millis(170).await;
            } else {
                with_animation(Animation::ease_in(0.26), || is_gone.set(true));
                millis(270).await;
            }
            is_over.set(true);
        })
    })
}
