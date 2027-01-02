//! What the pages of Settings, the add-ons and the account are put together from.

use std::rc::Rc;

use pplay_base::net::Url;
use pplay_base::{Bind, tr};
use pplay_logic::look::Tone;
use pplay_pictures::{Cut, Haste, Icon, Pictures};
use pplay_ui::{Align, Animation, Axis, El, H, Picture, Role, Says, Shape, Transition, choices, els, hstack, image, menu, part, press, size, spacer, stack, text, vstack, with_animation};

use crate::env::LookCx;
use crate::look::{Bold, Letters, Medium, PlainPress, Regular, icon, named_value};
use crate::motion::Motion;

/// A line that says something and opens nothing.
#[track_caller]
pub fn info_line(name: impl Into<Rc<str>>, value: impl Into<Rc<str>>) -> El {
    let (name, value): (Rc<str>, Rc<str>) = (name.into(), value.into());
    part(move |cx| {
        let (theme, is_large) = (cx.theme(), cx.text_size().is_accessibility());
        stack(if is_large { Axis::Down } else { Axis::Across }, if is_large { 2.0 } else { 14.0 }, if is_large { Align::LEADING } else { Align::CENTER }, els![
            text(name.clone()).lettering(16.0, Medium),
            (!is_large).then(|| spacer(0.0)),
            text(value.clone()).lettering(15.0, Regular).fg(theme.muted).text_align(if is_large { H::Leading } else { H::Trailing }),
        ]).fill_width(H::Leading).pad_x(14.0).pad_y(10.0).min_height(52.0).says(Says { is_whole: true, ..Says::default() })
    })
}

/// A line whose value is one of a few. They open in a menu.
#[track_caller]
pub fn choice_line<T: Clone + PartialEq + 'static>(words: impl Into<Rc<str>>, show: Option<Icon>, all: Vec<T>, value: Bind<T>, name: impl Fn(&T) -> String + 'static) -> El {
    let (words, name): (Rc<str>, Rc<dyn Fn(&T) -> String>) = (words.into(), Rc::new(name));
    let (names, chosen) = (name.clone(), value.clone());
    menu(move || { let chosen = chosen.clone(); let names = names.clone(); choices(&all, &chosen.get(), move |one| names(one), move |one| chosen.set(one)) }, move |cx, is_open| {
        let (theme, now): (_, Rc<str>) = (cx.theme(), name(&value.get()).into());
        let face = hstack(13.0, els![
            show.map(|show| icon(show, 22.0)),
            named_value(words.clone(), Some(text(now.clone()).lettering(15.0, Regular).fg(theme.muted))),
            icon(Icon::Updown, 16.0).fg(theme.muted),
        ]).fg(theme.text).pad_x(14.0).pad_y(10.0).min_height(54.0);
        PlainPress::PRESS.face(cx, face, is_open).says(Says { label: Some(words.clone()), value: Some(now), role: Some(Role::Button), is_whole: true, ..Says::default() })
    })
}

/// The theme's own switch, over the whole width of a card. Swift's `Toggle(isOn:) { … }.toggleStyle(SwitchLook())`.
#[track_caller]
pub fn switch_line(is_on: Bind<bool>, label: impl Into<El>) -> El { switch_line_in(is_on, 14.0, 54.0, label) }

/// - `inset`: what it leaves free at its sides.
#[track_caller]
pub fn switch_line_in(is_on: Bind<bool>, inset: f64, height: f64, label: impl Into<El>) -> El {
    let (label, set) = (label.into(), is_on.clone());
    press(move || set.set(!set.get()), move |cx, is_pressed| {
        let (theme, is_on, has_signs, is_still) = (cx.theme(), is_on.get(), cx.needs_shapes(), cx.reduces_motion());
        let track = Shape::rounded(theme.bar_corner.min(15.0));
        let (end, start) = if is_on { (H::Trailing, H::Leading) } else { (H::Leading, H::Trailing) };
        // Some see better by a sign than by a colour whether it is on.
        let sign = has_signs.then(|| if is_on { Shape::Capsule.fill(theme.on_accent).frame(2.0, 11.0) } else { Shape::Circle.border(theme.muted, 2.0).frame(11.0, 11.0) }.width(24.0));
        let knob = Shape::rounded(10.0).fill(if is_on { theme.on_accent } else { theme.muted }).frame(20.0, 20.0).padding(5.0).frame_at(50.0, 30.0, end)
            .overlay_at(start, sign.unwrap_or_else(pplay_ui::empty));
        let knob = knob.background(track.clone().fill(theme.accent).opacity(if is_on { 1.0 } else { 0.0 }));
        let line = if is_on { theme.edge } else { Some(theme.muted) };
        let knob = knob.overlay(track.border(line.unwrap_or(theme.accent.opacity(0.0)), 2.0)).animation(Motion::quick(is_still), is_on);
        let face = hstack(13.0, els![label.clone().lettering(16.0, Medium).text_align(H::Leading).fill_width(H::Leading), knob])
            .fg(theme.text).pad_x(inset).pad_y(if inset > 0.0 { 11.0 } else { 4.0 }).min_height(height);
        PlainPress::PRESS.face(cx, face, is_pressed)
            .says(Says { role: Some(Role::Toggle), value: Some(if is_on { tr!("On") } else { tr!("Off") }.into()), is_selected: Some(is_on), is_whole: true, ..Says::default() })
    })
}

/// The name of a line, with a sentence about it below.
#[track_caller]
pub fn line_words(name: impl Into<Rc<str>>, note: impl Into<Rc<str>>) -> El {
    let (name, note): (Rc<str>, Rc<str>) = (name.into(), note.into());
    part(move |cx| vstack(2.0, els![text(name.clone()), text(note.clone()).lettering(14.0, Regular).fg(cx.theme().muted)]).align(H::Leading))
}

/// The first letter of an add-on's name, in place of a logo. Logos come in every shape and colour. 44 is its usual size.
#[track_caller]
pub fn letter_tile(name: &str, size: f64) -> El {
    let letter = name.chars().next().map_or(String::new(), |letter| letter.to_uppercase().collect());
    part(move |cx| {
        let theme = cx.theme();
        text(letter.as_str()).title_lettering_for((size * 0.48).round(), &letter).fg(theme.ink).frame(size, size).back(theme.selected, Shape::rounded(theme.small_corner)).accessibility_hidden(true)
    })
}

/// An add-on's own logo, or its letter while there is none.
/// - `address`: the one that is to be shown, `Addon::shown_logo`.
#[track_caller]
pub fn addon_tile(name: &str, address: Option<Url>, side: f64) -> El {
    let name: Rc<str> = name.into();
    part(move |cx| {
        let (theme, scale, is_still, made) = (cx.theme(), cx.display_scale(), cx.reduces_motion(), cx.state(|| None::<Picture>));
        // The small corner keeps what is clear in a logo clear.
        let cut = Cut::whole(size(side - 10.0, side - 10.0), scale).with_corner(3.0);
        let logo = made.get().or_else(|| Pictures::shared().ready(address.as_ref(), &cut));
        let (wanted, is_here) = (address.clone(), logo.is_some());
        let shown = logo.map(|logo| image(logo, scale).scaled_to_fit().padding(5.0).frame(side, side)
            .back(theme.surface.mixed(Tone::WHITE, 0.08), Shape::rounded(theme.small_corner)).transition(Transition::Opacity));
        letter_tile(&name, side).overlay(shown.unwrap_or_else(pplay_ui::empty)).task_id(address.clone(), move || {
            let wanted = wanted.clone();
            async move {
                let Some(address) = wanted.filter(|_| !is_here) else { return };
                let Some(picture) = Pictures::shared().picture(&address, cut, Haste::Normal).await else { return };
                with_animation((!is_still).then_some(Animation::ease_out(0.15)), || made.set(Some(picture)));
            }
        })
    }).id(())
}

/// A sentence under a card or a field.
#[track_caller]
pub fn remark(words: impl Into<Rc<str>>) -> El {
    let words: Rc<str> = words.into();
    part(move |cx| { let (theme, measures) = (cx.theme(), cx.measures()); text(words.clone()).lettering(14.0, Regular).line_spacing(2.0).fg(theme.muted).fixed(false, true).pad_x(measures.margin()) })
}

/// Something to know, with what to do about it.
#[track_caller]
pub fn message(show: Icon, title: impl Into<Rc<str>>, words: impl Into<Rc<str>>) -> El {
    let (title, words): (Rc<str>, Rc<str>) = (title.into(), words.into());
    part(move |cx| {
        let theme = cx.theme();
        hstack(13.0, els![
            icon(show, 24.0).fg(theme.ink),
            vstack(4.0, els![text(title.clone()).lettering(16.0, Bold), text(words.clone()).lettering(15.0, Regular).line_spacing(2.0).fg(theme.muted)]).align(H::Leading).fixed(false, true),
            spacer(0.0),
        ]).align(pplay_ui::V::Top).padding(14.0).back(theme.surface, Shape::rounded(theme.still_corner)).says(Says { is_whole: true, ..Says::default() })
    })
}
