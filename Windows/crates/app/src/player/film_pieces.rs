//! What the player's controls are put together from.

use pplay_logic::player::controls::PlayerLayout;
use pplay_window::Zone;

use crate::desktop::{TitleBar, caption_buttons};
use crate::prelude::*;

/// Smaller words over a film.
pub const FILM_MUTED: Tone = Tone::new(0xDF, 0xE5, 0xE6);

/// Gives the player's whole area, from edge to edge, and the sizes that follow from it.
#[track_caller]
pub fn player_space(content: impl Fn(PlayerLayout, &mut Cx) -> El + 'static) -> El {
    let content = Rc::new(content);
    geometry(move |area, _| {
        let (size, content) = (area.size, content.clone());
        // The window's buttons take the upper edge, and go in a window that fills the screen.
        part(move |cx| content(PlayerLayout::new(size, Insets { top: TitleBar::below(), ..Insets::default() }), cx).frame(size.w, size.h))
    })
}

/// The strip that the window is moved by, with the window's own buttons. Lies below everything else over the film.
#[track_caller]
pub fn film_title_bar() -> El {
    part(|_| {
        let height = TitleBar::below();
        if height == 0.0 { return empty() }
        hstack(0.0, els![spacer(0.0), caption_buttons(height, Tone::WHITE)]).height(height).background(color(Color::CLEAR).window_zone(Zone::Caption)).fill_all(Align::TOP)
    })
}

/// An icon over the film.
#[track_caller]
pub fn film_button(label: impl Into<Rc<str>>, show: Icon, layout: &PlayerLayout, act: impl Fn() + 'static) -> El {
    let label: Rc<str> = label.into();
    icon(show, if layout.is_big() { 27.0 } else { 25.0 }).min_size(46.0, 46.0).content_shape(Shape::RECT).button(act).accessibility_label(label.clone()).help(label)
}

/// Turns while the film is on its way. With less movement it stands still.
#[track_caller]
pub fn film_ring(size: f64, line: f64) -> El {
    part(move |cx| {
        let (theme, is_still, turns) = (cx.theme(), cx.reduces_motion(), cx.state(|| false));
        zstack(els![
            Shape::Circle.stroke(Tone::WHITE.opacity(0.25), Line::new(line)),
            Shape::Circle.stroke(theme.hero_play, Line::round(line)).trim(0.0, 0.314).rotation(if turns.get() { 270.0 } else { -90.0 })
                .animation((!is_still).then(|| Animation::linear(1.0).repeat_forever(false)), turns.get()),
        ]).frame(size, size).padding(4.0)
            .on_appear(move || if !is_still { turns.set(true) })
            .says(Says { label: Some(tr!("Loading").into()), role: Some(Role::Progress), is_whole: true, ..Says::default() })
    })
}
/// As large as it is between two pictures.
pub const RING: (f64, f64) = (38.0, 4.0);
