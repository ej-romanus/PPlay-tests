//! Numbers whose digits roll to the next ones.

use std::rc::Rc;

use pplay_ui::{Animation, El, Role, Says, Transition, V, els, hstack, part, text, zstack};

use crate::env::LookCx;

/// Words with a number in them, whose digits roll to the next ones when `value` changes. For a number that changes now and then while one looks at
/// it, and not for one that runs, such as the time. Swift's `Text(words).rolls(value)`.
/// - `value`: `None` where there is no number. Words that come in its place are simply there.
#[track_caller]
pub fn rolling<V: PartialEq + 'static>(words: impl Into<Rc<str>>, value: Option<V>) -> El {
    let (words, value, motion): (Rc<str>, _, _) = (words.into(), Rc::new(value), Animation::ease_out(0.24));
    part(move |cx| {
        let is_still = cx.reduces_motion() || value.is_none();
        if is_still { text(words.clone()).monospaced_digit() } else { digits(&words, cx.text().font.size).monospaced_digit().animation(motion, value.clone()) }
    })
}

/// Each letter by itself, so that only those move that change. Counted from the right, where a number grows last.
#[track_caller]
pub(crate) fn digits(words: &Rc<str>, size: f64) -> El {
    let count = words.chars().count();
    let letters = words.chars().enumerate().map(|(place, letter)| {
        let (high, mut one) = (size * 0.55, String::new());
        one.push(letter);
        let rolls = Transition::apart(Transition::Offset(0.0, high).and(Transition::Opacity), Transition::Offset(0.0, -high).and(Transition::Opacity));
        zstack(els![text(one.as_str()).line_limit(1).fixed_size().transition(rolls).id(letter)]).transition(Transition::Opacity).id(count - place)
    }).collect();
    hstack(0.0, letters).align(V::FirstBaseline).says(Says { label: Some(words.clone()), role: None::<Role>, is_whole: true, ..Says::default() })
}
