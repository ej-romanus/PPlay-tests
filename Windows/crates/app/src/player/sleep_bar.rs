//! When the film stops by itself.

use pplay_logic::player::controls::PlayerLayout;
use pplay_logic::player::sleep::{SleepBar as Words, SleepChoice, SleepTimer};

use crate::player::{FilmBox, PlayerState};
use crate::prelude::*;

pub struct SleepBar { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for SleepBar {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, layout) = (cx.theme(), self.layout);
        let is_episode = self.state.showing.as_ref().is_some_and(|showing| showing.title.with(|title| title.as_ref().is_some_and(TitleRef::is_series)));
        let button = |choice| self.button(&theme, choice, is_episode);
        let choices = if layout.is_compact() {
            group(els![
                lazy_vgrid(Columns::Count(3), 6.0, 6.0, for_each(SleepTimer::CHOICES, |choice| *choice, |choice| button(Some(choice)))),
                button(None),
            ])
        } else {
            let mut all = for_each(SleepTimer::CHOICES, |choice| *choice, |choice| button(Some(choice)).when(choice == SleepChoice::AtEnd, |one| one.fixed(true, false)));
            all.push(button(None));
            hstack(6.0, all)
        };
        let below = if layout.is_big() { layout.dock_top() + 78.0 } else if layout.is_compact() { (layout.safe.bottom + 6.0).max(40.0) } else { 34.0 };
        vstack(12.0, els![
            text(tr!("Stop playing after")).lettering(18.0, Bold).says(Says { role: Some(Role::Heading), ..Says::default() }),
            choices,
            text(tr!("The sound fades out, playback stops, and your place is saved.")).lettering(14.0, Regular).fg(theme.muted).fixed(false, true),
        ]).align(H::Leading).insets(Insets::new(16.0, 16.0, 14.0, 16.0)).over_film_box(tr!("Sleep timer").into()).max_width(674.0)
            .pad_x(layout.side()).pad_bottom(below).fill_all(Align::BOTTOM).text_up_to(TextSize::XXX_LARGE)
    }
}

impl SleepBar {
    fn button(&self, theme: &Theme, choice: Option<SleepChoice>, is_episode: bool) -> El {
        let (is_on, state, shape) = (self.state.companion.sleep.choice.get() == choice, self.state.clone(), Shape::rounded(theme.corner.min(24.0)));
        hstack(4.0, els![chosen_tick(is_on, 13.0), text(Words::name(choice, is_episode)).lettering(15.0, Bold).line_limit(1).minimum_scale_factor(0.7)])
            .fg(if is_on { theme.on_accent } else { theme.text }).pad_x(8.0).flex(Flexible { max_w: Some(f64::INFINITY), min_h: Some(48.0), ..flexible() })
            .background(zstack(els![shape.clone().fill(if is_on { theme.accent } else { theme.surface }), theme.edge.filter(|_| is_on).map(|edge| shape.border(edge, 2.0))]))
            .press_button(move || { state.companion.sleep.set(choice); state.close_panel() })
            .says(Says { is_selected: is_on.then_some(true), ..Says::default() })
    }
}
