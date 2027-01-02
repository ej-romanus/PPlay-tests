//! The movements that are used everywhere.

use pplay_ui::{Align, Animation, El, Look as Effect, Transition, Unit, els, part, zstack, with_animation};
use pplay_base::exec::millis;

use crate::env::LookCx;

/// How long things take. Nothing in PPlay moves at the same pace by chance.
pub struct Motion;

impl Motion {
    /// What comes, goes or changes its colour where it is.
    pub const FADE: Animation = Animation::ease_out(0.18);
    /// Something small changes its place or size.
    pub fn quick(is_still: bool) -> Option<Animation> { (!is_still).then_some(Motion::FADE) }
    /// A large part of a page comes or goes.
    pub fn page(is_still: bool) -> Option<Animation> { (!is_still).then_some(Animation::ease_out(0.26)) }
    /// The mark behind the current place.
    pub fn bar(is_still: bool) -> Option<Animation> { (!is_still).then_some(Animation::spring(0.3, 0.18)) }
    /// What was waited for comes over its placeholder.
    pub const HANDING_OVER: Animation = Animation::ease_out(0.2);
}

pub trait Motions {
    /// Goes softly paler and back while something loads. Beside each other, one follows the other like a wave.
    fn breathes(self, place: usize) -> El;
    /// A card at the top of a page steps back as the page moves on over it.
    fn steps_back(self) -> El;
    /// Jumps a little, once for each time that this value changes.
    fn hops<T: PartialEq + Clone + 'static>(self, when: T) -> El;
    /// The same, only when it changes in a certain way: `counts(old, new)`.
    fn hops_if<T: PartialEq + Clone + 'static>(self, when: T, counts: impl Fn(&T, &T) -> bool + 'static) -> El;
    /// Artwork behind a page's first words moves more slowly than they do, and grows when the page is pulled down.
    fn stays_behind(self) -> El;
    /// Comes in softly when it takes the place of something that was waited for.
    /// - `was_blank`: there was a placeholder before.
    fn fades_in(self, was_blank: bool) -> El;
}

impl Motions for El {
    #[track_caller]
    fn breathes(self, place: usize) -> El {
        part(move |cx| {
            let (is_pale, is_still) = (cx.state(|| false), cx.reduces_motion());
            self.clone().opacity(if is_pale.get() { 0.45 } else { 1.0 }).on_appear(move || if !is_still {
                with_animation(Animation::ease_in_out(0.85).repeat_forever(true).delay(place as f64 * 0.13), || is_pale.set(true))
            })
        })
    }

    #[track_caller]
    fn steps_back(self) -> El {
        part(move |cx| {
            let is_still = cx.reduces_motion();
            self.clone().visual_effect(move |area| {
                let gone = if is_still { 0.0 } else { (-area.in_scroll.y / area.size.h.max(1.0)).clamp(0.0, 1.0) };
                Effect { anchor: Unit::BOTTOM, ..Effect::default().scale(1.0 - 0.07 * gone).opacity(1.0 - 0.55 * gone) }
            })
        })
    }

    #[track_caller]
    fn hops<T: PartialEq + Clone + 'static>(self, when: T) -> El { self.hops_if(when, |_, _| true) }

    #[track_caller]
    fn hops_if<T: PartialEq + Clone + 'static>(self, when: T, counts: impl Fn(&T, &T) -> bool + 'static) -> El {
        let counts = std::rc::Rc::new(counts);
        part(move |cx| {
            let (size, is_still, back, counts) = (cx.state(|| 1.0), cx.reduces_motion(), cx.task_slot(), counts.clone());
            // From the first size to the second, and by itself back to the first.
            self.clone().scale(size.get()).on_change(when.clone(), move |old, new| if !is_still && counts(old, new) {
                with_animation(Animation::ease_out(0.12), || size.set(1.18));
                back.start(async move { millis(120).await; with_animation(Animation::spring(0.34, 0.3), || size.set(1.0)) });
            })
        })
    }

    #[track_caller]
    fn stays_behind(self) -> El {
        part(move |cx| {
            let is_still = cx.reduces_motion();
            self.clone().visual_effect(move |area| {
                let top = if is_still { 0.0 } else { area.in_scroll.y };
                Effect { anchor: Unit::BOTTOM, ..Effect::default().scale(1.0 + top.max(0.0) / area.size.h.max(1.0)).offset(0.0, (-top).max(0.0) * 0.35) }
            })
        })
    }

    #[track_caller]
    fn fades_in(self, was_blank: bool) -> El {
        part(move |cx| {
            let is_in = cx.state(|| !was_blank);
            self.clone().opacity(if is_in.get() { 1.0 } else { 0.0 }).on_appear(move || if !is_in.peek() { with_animation(Motion::HANDING_OVER, || is_in.set(true)) })
        })
    }
}

/// What was waited for comes in softly over its placeholder, in the same place. What is there from the start is simply there.
/// Only the opacity moves, so it is the same for whoever wants less motion.
#[track_caller]
pub fn hands_over(is_here: bool, content: impl FnOnce() -> El, blank: impl FnOnce() -> El) -> El {
    // One on the other while they change, so nothing beside them moves.
    zstack(els![is_here.then(|| content().transition(Transition::Opacity)), (!is_here).then(|| blank().transition(Transition::Opacity))])
        .align(Align::TOP_LEADING).animation(Motion::HANDING_OVER, is_here)
}
