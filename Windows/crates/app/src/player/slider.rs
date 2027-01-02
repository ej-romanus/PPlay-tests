//! A line to pull along, as thin as the system's small ones on a Mac.

use pplay_base::dates;

use crate::prelude::*;

const KNOB: f64 = 15.0;
const LINE: f64 = 4.0;

/// - `range`: what its ends stand for.
#[track_caller]
pub fn slider(value: f64, range: (f64, f64), tint: Tone, name: String, set: impl Fn(f64) + 'static) -> El {
    let (set, (from, to)) = (Rc::new(set), range);
    let part_of = ((value - from) / (to - from)).clamp(0.0, 1.0);
    let steps = set.clone();
    geometry(move |area, _| {
        let (width, set) = ((area.size.w - KNOB).max(1.0), set.clone());
        zstack(els![
            Shape::Capsule.fill(Tone::WHITE.opacity(0.22)).height(LINE).pad_x(KNOB / 2.0 - 2.0),
            Shape::Capsule.fill(tint).frame(width * part_of + 2.0, LINE).offset(KNOB / 2.0 - 2.0, 0.0),
            Shape::Circle.fill(Tone::WHITE).frame(KNOB, KNOB).shadow(Color::BLACK.opacity(0.35), 1.5, 0.0, 0.5).offset(width * part_of, 0.0),
        ]).align(Align::LEADING).frame_at(area.size.w, area.size.h, Align::LEADING).content_shape(Shape::RECT)
            .on_drag(DragSpec::after(0.0), move |hand| if hand.phase != DragPhase::Cancelled { set(from + (to - from) * ((hand.at.x - KNOB / 2.0) / width).clamp(0.0, 1.0)) })
    }).height(22.0).says(Says {
        label: Some(name.into()), value: Some(dates::percent(part_of).into()), role: Some(Role::Slider), is_whole: true,
        adjusts: Some(Rc::new(move |is_more| steps((value + (to - from) * if is_more { 0.1 } else { -0.1 }).clamp(from, to)))), ..Says::default()
    })
}
