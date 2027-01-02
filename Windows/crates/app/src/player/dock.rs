//! The timeline and below it what is chosen most, evenly spread. Some themes have a background of their own for it.

use pplay_logic::player::controls::{PlayerLayout, PlayerPanel, PlayerWords};
use pplay_logic::player::{PlayerButton, PlayerTrack};

use crate::player::{FilmTimeline, PlayerState, VolumeControl};
use crate::prelude::*;

pub struct Dock { pub state: Rc<PlayerState>, pub layout: PlayerLayout, /// In this order.
    pub buttons: Vec<PlayerButton> }

/// How much the buttons say. The most that fits.
#[derive(Clone, Copy, PartialEq)]
enum Says_ { Full, Short, None }

impl View for Dock {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, state, layout) = (cx.theme(), &self.state, self.layout);
        let (panel, closes) = (state.panel.get(), state.clone());
        let row = if layout.has_words() { fits(Some(Axis::Across), [Says_::Full, Says_::Short, Says_::None].into_iter().map(|words| self.row(&theme, words)).collect()) } else { self.small_row(&theme) };
        vstack(0.0, els![
            FilmTimeline { state: state.clone(), layout, teaches: true }.el()
                // A part to repeat is found here.
                .allows_hit_testing(matches!(panel, None | Some(PlayerPanel::Speed | PlayerPanel::Moment))).pad_x(if layout.is_compact() { 6.0 } else { 0.0 }),
            row.pad_x(if layout.has_words() { -8.0 } else { 0.0 }).min_height(if layout.has_words() { 46.0 } else { 56.0 }).opacity(if state.is_dragging() { 0.0 } else { 1.0 }),
        ]).pad_top(4.0).pad_x(if layout.is_compact() { 10.0 } else { 14.0 }).pad_bottom(2.0).fg(theme.dock_text).background(back(&theme))
            // A click that misses a button here doesn't hide the controls.
            .content_shape(Shape::RECT).on_tap(move || { closes.panel.set(None); closes.touch() })
            .pad_x(layout.side()).pad_bottom(layout.dock_gap())
    }
}

fn back(theme: &Theme) -> El {
    let Some(dock) = theme.dock else { return empty() };
    if theme.dock_notch > 0.0 {
        let notch = theme.dock_notch;
        return Shape::path(move |area| pplay_pictures::notched(area, notch)).fill(dock);
    }
    let shape = Shape::rounded(theme.dock_corner);
    match theme.dock_border { Some(border) => shape.clone().fill(dock).overlay(shape.border(border.tone, border.width)), None => shape.fill(dock) }
}

impl Dock {
    fn row(&self, theme: &Theme, words: Says_) -> El {
        let mut all = vec![];
        for (at, button) in self.buttons.iter().enumerate() {
            if at > 0 { all.push(spacer(0.0).id(("gap", at))) }
            all.push(self.wide(theme, *button, words).id(*button));
        }
        all.push(spacer(0.0).id("gap"));
        all.push(VolumeControl { state: self.state.clone() }.el().id("volume"));
        hstack(0.0, all)
    }

    /// The words below the icons are all of one size: the largest at which the row has room for them.
    fn small_row(&self, theme: &Theme) -> El {
        let mut ways: Vec<El> = [11.0, 10.0, 9.0].into_iter().enumerate().map(|(way, size)| {
            let mut all = vec![];
            for (at, button) in self.buttons.iter().enumerate() {
                if at > 0 { all.push(spacer(4.0).id(("gap", at))) }
                all.push(self.small(theme, *button, text(self.words(*button, true)).lettering(size, SemiBold).line_limit(1).fixed_size()).id(*button));
            }
            hstack(0.0, all).id(way)
        }).collect();
        // Large letters: columns of one width, and each word as large as its own has room for.
        ways.push(hstack(0.0, for_each(self.buttons.iter().copied(), |button| *button, |button| {
            self.small(theme, button, text(self.words(button, true)).lettering(11.0, SemiBold).line_limit(1).minimum_scale_factor(0.75).fill_width(H::Center))
        })).id("columns"));
        fits(Some(Axis::Across), ways)
    }

    // One button

    /// What is on now, for a screen reader, or nothing for a button that only does something.
    fn value(&self, button: PlayerButton) -> Option<String> {
        let (model, sleep) = (&self.state.model, &self.state.companion.sleep);
        let on = |is_on: bool| Some(if is_on { tr!("On") } else { tr!("Off") });
        let chosen = |all: &Signal<Vec<PlayerTrack>>| all.with(|all| all.iter().find(|track| track.selected).map(PlayerWords::short));
        match button {
            PlayerButton::Speed => Some(PlayerWords::speed(model.choices.with(|choices| choices.speed))),
            PlayerButton::Tracks => Some([chosen(&model.audio), chosen(&model.subtitles)].into_iter().flatten().collect::<Vec<_>>().join(", ")),
            PlayerButton::Picture => Some(model.picture_words()),
            PlayerButton::Chapters => Some(model.chapters.with(Vec::len).to_string()),
            PlayerButton::Moment => on(model.repeats.get()),
            PlayerButton::Sleep => Some(sleep.words()),
            PlayerButton::Fill => on(model.choices.with(|choices| choices.fills)),
            PlayerButton::Sources | PlayerButton::Lock | PlayerButton::Episodes | PlayerButton::Next | PlayerButton::Airplay | PlayerButton::Window | PlayerButton::Turn => None,
        }
    }

    /// Something else than usual, which a colour shows.
    fn is_on(&self, button: PlayerButton) -> bool {
        let (model, sleep) = (&self.state.model, &self.state.companion.sleep);
        match button {
            PlayerButton::Speed => model.choices.with(|choices| choices.speed) != 1.0,
            PlayerButton::Picture => model.picture_words() != tr!("Original"),
            PlayerButton::Moment => model.repeats.get(),
            PlayerButton::Sleep => sleep.choice.with(Option::is_some),
            _ => false,
        }
    }

    fn name_of(&self, button: PlayerButton) -> String {
        match (&self.state.showing, button) { (Some(showing), PlayerButton::Next) => showing.next_name(), _ => button.name() }
    }

    fn words(&self, button: PlayerButton, is_short: bool) -> String {
        let value = || self.value(button).unwrap_or_default();
        match button {
            PlayerButton::Speed if is_short => if self.is_on(button) { value() } else { button.name() },
            PlayerButton::Speed => format!("{} ({})", button.name(), value()),
            PlayerButton::Sleep if self.is_on(button) => value(),
            _ => if is_short { button.short_name() } else { self.name_of(button) },
        }
    }

    fn ink(&self, theme: &Theme, button: PlayerButton) -> Tone { if self.is_on(button) { theme.dock_accent } else { theme.dock_text } }

    fn wide(&self, theme: &Theme, button: PlayerButton, words: Says_) -> El {
        let letters = if self.layout.is_big() { 16.0 } else { 14.0 };
        self.pressable(button, hstack(9.0, els![
            icon(icon_of(button.icon()), 24.0).fg(self.ink(theme, button)),
            (words != Says_::None).then(|| text(self.words(button, words == Says_::Short)).lettering(letters, SemiBold).monospaced_digit().line_limit(1).fixed_size()),
        ]).pad_x(8.0).min_height(46.0))
    }

    fn small(&self, theme: &Theme, button: PlayerButton, word: El) -> El {
        self.pressable(button, vstack(4.0, els![icon(icon_of(button.icon()), 23.0).fg(self.ink(theme, button)), word]).min_size(44.0, 54.0))
    }

    fn pressable(&self, button: PlayerButton, label: El) -> El {
        let (presses, holds, held) = (self.state.clone(), self.state.clone(), button.held());
        let help = match &held { Some(held) => tr!("%@. Hold: %@", button.name(), held.clone()), None => self.name_of(button) };
        hold_button(held, move || holds.hold(button), move || {
            let Some(opens) = PlayerPanel::of(button) else { return presses.act(button) };
            presses.panel.set((presses.panel.peek() != Some(opens)).then_some(opens));
            presses.touch();
        }, label).says(Says { label: Some(self.name_of(button).into()), value: self.value(button).map(Into::into), ..Says::default() }).help(help)
    }
}

/// A button that does something else when it is held.
/// - `held`: what that is, for a screen reader. `None` for nothing.
#[track_caller]
pub fn hold_button(held: Option<String>, hold: impl Fn() + 'static, act: impl Fn() + 'static, label: El) -> El {
    let button = label.press_button(act);
    let Some(held) = held else { return button };
    let hold = Rc::new(hold);
    let says = hold.clone();
    button.on_hold(0.45, 10.0, move || hold()).says(Says { actions: vec![(held.into(), says as Act)].into(), ..Says::default() })
}
