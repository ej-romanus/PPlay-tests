//! Speed is one click from the film: a single row above the dock, and the film stays in view.

use pplay_base::dates;
use pplay_logic::player::controls::{PlayerLayout, PlayerWords};
use pplay_logic::player::touch::Fingers;

use crate::player::{FilmBox, PlayerState};
use crate::prelude::*;

pub struct SpeedBar { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for SpeedBar {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, layout, needs_shapes) = (cx.theme(), self.layout, cx.needs_shapes());
        let now = self.state.model.choices.with(|choices| choices.speed);
        hstack(4.0, for_each(Fingers::SPEEDS, |speed| speed.to_bits(), |speed| {
            let (is_on, state, shape) = (now == speed, self.state.clone(), Shape::rounded(theme.corner.min(23.0)));
            let room = if layout.has_words() { Flexible { min_w: Some(64.0), max_w: Some(64.0), ..flexible() } } else { Flexible { min_w: Some(36.0), max_w: Some(f64::INFINITY), ..flexible() } };
            text(vec![pplay_ui::Run { text: PlayerWords::speed(speed).into(), underline: is_on && needs_shapes, ..Default::default() }]).lettering(15.0, Bold).monospaced_digit().line_limit(1)
                .minimum_scale_factor(0.7).fg(if is_on { theme.on_accent } else { theme.text }).flex(Flexible { min_h: Some(46.0), ..room })
                .background(if is_on { zstack(els![shape.clone().fill(theme.accent), theme.edge.map(|edge| shape.border(edge, 2.0))]) } else { empty() })
                .press_button(move || { state.model.set_speed(speed); state.touch() })
                .says(Says { label: Some(tr!("%@ times", dates::number(speed)).into()), role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default() })
        })).padding(6.0).over_film_box(tr!("Speed").into()).pad_x(layout.side()).pad_bottom(layout.dock_top() + layout.speed_gap()).fill_all(Align::BOTTOM_LEADING)
            .text_up_to(TextSize::XXX_LARGE)
    }
}
