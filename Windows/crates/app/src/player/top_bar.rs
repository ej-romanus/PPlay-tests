//! What the screen can do with the film, what plays and when it ends in the middle, and the way out.

use pplay_base::dates::Style;
use pplay_logic::look::FormatBadge;
use pplay_logic::player::controls::{PlayerLayout, PlayerPanel, PlayerWords, TimelinePlace};
use pplay_logic::player::{FilmLabels, PlayerButton, PlayerButtons, PlayerModel};

use crate::player::{KEPT_BUTTONS, OnFilm, PlayerState, film_button, full_screen_button};
use crate::prelude::*;

pub struct TopBar { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for TopBar {
    fn body(&self, _: &mut Cx) -> El {
        let (layout, kept) = (self.layout, PlayerButtons::new(&KEPT_BUTTONS.get()));
        let has = |button| kept.shown().contains(&button);
        let (has_window, has_turn) = (has(PlayerButton::Window), has(PlayerButton::Turn));
        // How many stand on the left. The title is in the middle of the bar, so it needs the same room on both sides.
        let count = 1 + usize::from(has_window) + usize::from(has_turn);
        let buttons = self.buttons(has_window, has_turn);
        let bar = if layout.is_compact() { vstack(2.0, els![buttons, self.words()]) } else { buttons.overlay(self.words().pad_x(count.max(2) as f64 * 54.0)) };
        bar.fg(Tone::WHITE).pad_x(layout.side() - 6.0).pad_top(layout.top())
    }
}

impl TopBar {
    fn buttons(&self, has_window: bool, has_turn: bool) -> El {
        let (state, layout) = (&self.state, &self.layout);
        let (window, turn, more, close) = (state.clone(), state.clone(), state.clone(), state.clone());
        hstack(if layout.is_compact() { 4.0 } else { 8.0 }, els![
            full_screen_button(layout.is_big()),
            has_window.then(|| film_button(if state.is_elsewhere() { tr!("Leave Picture in Picture") } else { tr!("Picture in Picture") }, Icon::Pip, layout, move || {
                window.model.toggle_small_window();
                window.touch();
            })),
            has_turn.then(|| film_button(PlayerButton::Turn.name(), Icon::Turn, layout, move || turn.act(PlayerButton::Turn))),
            spacer(0.0),
            film_button(tr!("More"), Icon::More, layout, move || {
                more.panel.set((more.panel.peek() != Some(PlayerPanel::More)).then_some(PlayerPanel::More));
                more.touch();
            }),
            film_button(tr!("Close"), Icon::Close, layout, move || close.close()),
        ])
    }

    /// An upright window has more room below than beside.
    fn title(&self, about: &FilmAbout) -> El {
        let (layout, line) = (&self.layout, |words: String, size: f64, weight| text(words).lettering(size, weight));
        match &about.detail {
            _ if !layout.is_compact() => {
                let words: Vec<String> = [Some(about.title.clone()), about.detail.as_deref().map(PlayerWords::episode)].into_iter().flatten().collect();
                line(words.join("  "), if layout.is_big() { 18.0 } else { 16.0 }, Bold).line_limit(1)
            }
            Some(detail) => vstack(1.0, els![line(about.title.clone(), 16.0, Bold), line(PlayerWords::episode(detail), 15.0, SemiBold)]).line_limit(1),
            None => line(about.title.clone(), 16.0, Bold).line_limit(2).text_align(H::Center).fixed(false, true),
        }
    }

    fn words(&self) -> El {
        let (state, about) = (&self.state, self.state.film());
        let (model, left) = (&state.model, state.companion.sleep.left.get());
        let spoken: Vec<String> = [Some(about.title.clone()), about.detail.clone()].into_iter().flatten().collect();
        vstack(1.0, els![
            self.title(&about).minimum_scale_factor(0.85).says(Says { label: Some(spoken.join(", ").into()), role: Some(Role::Heading), is_whole: true, ..Says::default() }),
            hstack(8.0, els![
                EndsAt { state: state.clone() }.el(),
                left.map(|left| hstack(5.0, els![icon(Icon::Moon, 14.0), text(tr!("%@ min", left)).line_limit(1)])
                    .says(Says { label: Some(tr!("Stops in %lld minutes", count = left).into()), is_whole: true, ..Says::default() })),
                Labels { state: state.clone(), is_first: model.duration.get() <= 0.0 && left.is_none() }.el(),
            ]).lettering(13.0, Medium).fixed_size(),
        ]).on_film()
    }
}

/// "4K", Dolby's mark with "Vision", and the same mark with "Atmos". A click opens More, which says more about the film.
struct Labels { state: Rc<PlayerState>, /// Nothing stands before them on their line.
    is_first: bool }

impl Labels {
    fn now(model: &PlayerModel) -> Vec<FormatBadge> {
        model.audio.peek_with(|audio| model.info.peek_with(|info| {
            let rows = info.as_ref().map(|info| info.rows.as_slice()).unwrap_or_default();
            FilmLabels::all(rows.iter().map(|row| (row.name.as_str(), row.value.as_str())), audio.iter().find(|track| track.selected).map(|track| &track.sound))
        }))
    }
}

impl View for Labels {
    fn body(&self, cx: &mut Cx) -> El {
        let (labels, asks, model, is_first) = (cx.state(Vec::<FormatBadge>::new), self.state.clone(), self.state.model.clone(), self.is_first);
        let all = labels.get();
        let spoken = all.iter().map(|label| label.words.clone()).collect::<Vec<_>>().join(", ");
        let is_empty = all.is_empty();
        // The player only says what it does when it is asked. The sound can start a moment after the picture.
        let change = (model.showing.get(), model.audio.with(|audio| audio.iter().find(|track| track.selected).map(|track| track.id)));
        hstack(8.0, for_each(all.into_iter().enumerate(), |(_, label)| label.words.clone(), |(place, label)| {
            hstack(8.0, els![(place > 0 || !is_first).then(dot), format_badge(&label, 13.0).line_limit(1)])
        // Room for the pointer, that nothing else has to make way for.
        })).pad_y(13.0).press_button(move || asks.ask_player()).pad_y(-13.0).opacity(if is_empty { 0.0 } else { 1.0 }).allows_hit_testing(!is_empty).accessibility_hidden(is_empty)
            .says(Says { label: Some(spoken.into()), hint: Some(tr!("Shows which player has the film").into()), is_whole: true, role: Some(Role::Button), ..Says::default() })
            .task_id(change, move || {
                let model = model.clone();
                async move {
                    if !model.showing.peek() { return }
                    for wait in [0.1, 1.0, 3.0] {
                        seconds(wait).await;
                        model.refresh_info();
                        millis(150).await;
                        let now = Labels::now(&model);
                        if !now.is_empty() && now != labels.peek() { labels.set(now) }
                    }
                }
            })
    }
    fn same(&self, other: &Self) -> bool { self.is_first == other.is_first && Rc::ptr_eq(&self.state, &other.state) }
}

/// Worked out again once a minute and whenever something changes, not each time the film moves on.
struct EndsAt { state: Rc<PlayerState> }

impl View for EndsAt {
    fn body(&self, cx: &mut Cx) -> El {
        let (words, model) = (cx.state(String::new), self.state.model.clone());
        let change = (model.duration.get(), model.choices.with(|choices| choices.speed), model.paused.get(), self.state.touches.get());
        text(words.get()).line_limit(1).task_id(change, move || {
            let model = model.clone();
            async move {
                loop {
                    let end = TimelinePlace::end(Date::now(), model.time.peek(), model.duration.peek(), model.choices.peek_with(|choices| choices.speed));
                    words.set(end.map(|end| tr!("Ends at %@", end.formatted(Style::Time))).unwrap_or_default());
                    seconds(60.0).await;
                }
            }
        })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.state, &other.state) }
}
