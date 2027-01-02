//! Lines of the same height that can be pulled into another order. Swift's `List` with `.onMove`.

use std::rc::Rc;

use pplay_base::tr;
use pplay_ui::{Drag, DragSpec, El, Phase, Says, part, vstack};

use crate::env::LookCx;
use crate::motion::Motion;

/// - `lines`: each with what it is known by.
/// - `moved`: from which place to which.
#[track_caller]
pub fn order_list(height: f64, lines: Vec<(String, El)>, moved: impl Fn(usize, usize) + 'static) -> El {
    let moved: Rc<dyn Fn(usize, usize)> = Rc::new(moved);
    part(move |cx| {
        let (count, held, is_still) = (lines.len(), cx.state(|| None::<(usize, f64)>), cx.reduces_motion());
        let now = held.get();
        let place = move |from: usize, by: f64| ((from as f64 + (by / height).round()).max(0.0) as usize).min(count.saturating_sub(1));
        let to = now.map(|(from, by)| (from, place(from, by)));
        vstack(0.0, lines.iter().enumerate().map(|(at, (id, line))| {
            // What is between its old place and its new one makes way.
            let gives_way = match to {
                Some((from, to)) if at > from && at <= to => -height,
                Some((from, to)) if at < from && at >= to => height,
                _ => 0.0,
            };
            let (is_held, moved, steps) = (to.is_some_and(|(from, _)| from == at), moved.clone(), moved.clone());
            let steps_down = steps.clone();
            let mut actions: Vec<(Rc<str>, Rc<dyn Fn()>)> = Vec::new();
            if at > 0 { actions.push((tr!("Move up").into(), Rc::new(move || steps(at, at - 1)))) }
            if at + 1 < count { actions.push((tr!("Move down").into(), Rc::new(move || steps_down(at, at + 1)))) }
            line.clone().content_shape(pplay_ui::Shape::RECT)
                .on_drag(DragSpec::after(4.0).global(), move |drag: Drag| match drag.phase {
                    Phase::Began | Phase::Moved => held.set(Some((at, drag.dy))),
                    Phase::Cancelled => held.set(None),
                    Phase::Ended => {
                        held.set(None);
                        let to = place(at, drag.dy);
                        if to != at { moved(at, to) }
                    }
                })
                .animation_of(if is_held || to.is_none() { None } else { Motion::quick(is_still) }, move |line| line.offset(0.0, gives_way))
                .offset(0.0, now.filter(|_| is_held).map_or(0.0, |(_, by)| by.clamp(-(at as f64) * height, (count - 1 - at) as f64 * height)))
                .z_index(if is_held { 1.0 } else { 0.0 }).opacity(if is_held { 0.85 } else { 1.0 })
                .says(Says { actions: actions.into(), ..Says::default() }).id(id.clone())
        }).collect())
    })
}
