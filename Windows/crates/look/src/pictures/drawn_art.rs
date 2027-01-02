//! What is drawn for a title that has no picture anywhere.

use std::rc::Rc;

use pplay_logic::look::Tone;
use pplay_pictures::Drawing;
use pplay_ui::{Align, El, Size, Unit, els, linear, fill, text, zstack};

use crate::env::{TextSize, Themes};
use crate::look::{Letters, big_title, named_icon};

#[track_caller]
pub fn drawn_art(drawing: &Drawing, size: Size) -> El {
    let (margin, tones, (sign, side, middle)) = (Drawing::margin(size), drawing.tones(), drawing.sign(size));
    let sign = named_icon(if sign == pplay_pictures::Icon::Tv { "icon-tv" } else { "icon-film" }, side, side).frame(side, side);
    zstack(els![
        fill(linear(&[tones[0].color(), tones[1].color()], Unit::TOP_LEADING, Unit::BOTTOM_TRAILING)),
        sign.fg(Tone::WHITE.opacity(0.09)).rotation(-12.0).position(middle.x, middle.y),
        // Clear of the line that says how far someone is.
        drawing.writes_name.then(|| big_title(drawing.name.as_str(), drawing.lettering(size), Drawing::room(size), false).fg(Tone::WHITE).pad_x(margin).pad_bottom(margin + 8.0)),
        drawing.number.as_ref().map(|number| episode_number(number.as_str(), size)),
    ]).align(Align::BOTTOM_LEADING).frame_size(size).text_up_to(TextSize::LARGE)
}

/// An episode's number on a picture that isn't its own.
#[track_caller]
pub fn episode_number(number: impl Into<Rc<str>>, size: Size) -> El {
    let number: Rc<str> = number.into();
    text(number).title_lettering(Drawing::number_lettering(size)).line_limit(1).minimum_scale_factor(0.5).padding(8.0).fg(Tone::WHITE).frame_size(size)
}
