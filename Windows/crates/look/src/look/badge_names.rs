//! The full name of the badge that a pointer stands on.

use std::rc::Rc;

use pplay_base::exec::seconds;
use pplay_logic::look::{BadgeNamePlace, Tone};
use pplay_ui::{Arranged, El, Kids, Layout, Placed, Prop, Rect, Shape, els, part, point, size, text, custom};

use crate::look::{Letters, Medium};

pub trait Named {
    /// Has a name that shows under a pointer.
    fn named(self, words: impl Into<Rc<str>>) -> El;
}

impl Named for El {
    #[track_caller]
    fn named(self, words: impl Into<Rc<str>>) -> El {
        let words: Rc<str> = words.into();
        part(move |cx| {
            let (is_shown, wait, place) = (cx.state(|| false), cx.task_slot(), cx.place());
            let shown = is_shown.get().then(|| {
                let card = text(words.clone()).lettering(13.0, Medium).fg(Tone::WHITE).pad_x(9.0).pad_y(5.0).back(Tone::BLACK.opacity(0.88), Shape::rounded(7.0))
                    .overlay(Shape::rounded(7.0).border(Tone::WHITE.opacity(0.2), 1.0));
                custom(BesideBadge { badge: badge_of(&place) }, els![card]).allows_hit_testing(false).accessibility_hidden(true)
            });
            // Not for a pointer that only passes by.
            self.clone().content_shape(Shape::RECT).placed(&place).over_window(shown)
                .on_hover(move |is| if is { wait.start(async move { seconds(0.35).await; is_shown.set(true) }) } else { wait.cancel(); is_shown.set(false) })
        })
    }
}

fn badge_of(place: &Placed) -> Rect { place.global().unwrap_or(Rect::ZERO) }

/// Above the badge, over the whole window.
struct BesideBadge { badge: Rect }

impl Layout for BesideBadge {
    fn lay_out(&self, offered: Prop, kids: &mut Kids) -> Arranged {
        let window = size(offered.w.unwrap_or(0.0), offered.h.unwrap_or(0.0));
        let room = Prop::new(Some((window.w - 16.0).max(200.0)), None);
        let places = (0..kids.len()).map(|number| { let corner = BadgeNamePlace::corner(kids.measure(number, room), self.badge, window.w, false); (point(corner.x, corner.y), room) }).collect();
        Arranged { size: window, places }
    }
}
