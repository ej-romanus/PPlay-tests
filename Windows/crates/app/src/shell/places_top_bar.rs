//! The bar at the top of the window.

use crate::account::AccountMenu;
use crate::desktop::{TitleBar, caption_buttons};
use crate::prelude::*;
use crate::shell::{PlaceWords, TopForm};

/// The places at the top: the account, the places in the middle, PPlay's mark, and the window's own buttons. The pages begin below it and go
/// under its lower edge, so it needs no blur.
pub struct PlacesTopBar;

impl PlacesTopBar {
    /// What the window's buttons and the mark take beside what the account's button has on the other side of the row.
    fn lead(margin: f64) -> f64 { (TitleBar::buttons() + PlacesTopBar::END - margin).max(0.0) + 28.0 + 12.0 - TopForm::CORNER }
    /// Between the mark and the window's own buttons.
    const END: f64 = 14.0;
}

impl View for PlacesTopBar {
    fn body(&self, cx: &mut Cx) -> El {
        let (look, places, measures, is_still, eyes) = (Look::shared(), Places::shared(), cx.measures(), cx.reduces_motion(), cx.eyes());
        // Follows the page with a movement of its own, as pages come and go without any.
        let shown = cx.state(|| true);
        let theme = eyes.see(look.bar_theme());
        let names: Vec<String> = TopChoice::ALL.iter().filter(|choice| **choice != TopChoice::Place(Place::Search)).map(PlaceWords::name).collect();
        let (margin, buttons) = (measures.margin(), TitleBar::buttons());
        let form = TopForm::fitting(measures.window.w - 2.0 * margin, PlacesTopBar::lead(margin).max(0.0), &TopForm::widths(&names, &theme));
        let is_at_start = places.is_at_start(places.current());
        let row = hstack(form.spacing, TopChoice::ALL.iter().enumerate().map(|(index, choice)| TopButton { choice: *choice, number: index + 1, form }.el().id(index)).collect())
            .animation(Motion::bar(is_still), places.top_choice());
        zstack(els![
            row,
            hstack(12.0, els![corner(&theme, shown.get(), is_still), spacer(0.0), mark(24.0, theme.ink, theme.muted)])
                .pad_leading(margin).pad_trailing(if buttons > 0.0 { buttons.max(margin - PlacesTopBar::END) + PlacesTopBar::END } else { margin }),
            hstack(0.0, els![spacer(0.0), caption_buttons(Measures::TOP_BAR, theme.text)]),
        ])
            .height(Measures::TOP_BAR)
            .background(ground(look, &theme))
            .on_change_initial(is_at_start, move |was, is| if was == is { shown.set(*is) } else { let is = *is; with_animation(Motion::FADE, || shown.set(is)) })
            .in_theme(theme)
            // Like the system's own bars, it stays as it is with larger text and in a very large window.
            .text_up_to(TextSize::LARGE).env(&LETTERS, 1.0)
            .says(Says { label: Some(tr!("Main").into()), ..Says::default() })
            .fill_all(Align::TOP)
    }
}

/// The colour at the top of the page below, with a soft lower edge. It is also what the window is moved by.
fn ground(look: &'static Look, theme: &Theme) -> El {
    let tone = if look.is_past_glow.get() && look.bar_tone.get().is_none() { theme.background } else { theme.glow };
    color(tone).window_zone(pplay_window::Zone::Caption)
        .overlay_at(Align::BOTTOM, fill(linear(&[tone.color(), tone.opacity(0.0).color()], Unit::TOP, Unit::BOTTOM)).height(Measures::TOP_BAR_EDGE).offset(0.0, Measures::TOP_BAR_EDGE).allows_hit_testing(false))
        .animation(Motion::FADE, tone)
}

/// The account, or the way back from a page. The disc behind them stays, and only what is on it changes.
fn corner(theme: &Theme, is_at_start: bool, is_still: bool) -> El {
    let change = if is_still { Transition::Opacity } else { Transition::scale(0.7).and(Transition::Opacity) };
    zstack(els![
        is_at_start.then(|| AccountMenu { size: 40.0, disc: Tone::BLACK.opacity(0.0), ink: theme.text }.el().transition(change.clone())),
        (!is_at_start).then(|| icon_button(tr!("Back"), Icon::Back, 26.0, || Places::shared().go_back()).fg(theme.text).transition(change)),
    ]).frame(44.0, 44.0).background(Shape::Circle.fill(theme.faint(0.12)).padding(2.0))
        // Its disc begins at the margin.
        .pad_leading(-2.0)
}

#[derive(PartialEq)]
struct TopButton { choice: TopChoice, number: usize, form: TopForm }

impl View for TopButton {
    fn body(&self, cx: &mut Cx) -> El {
        let (places, theme) = (Places::shared(), cx.theme());
        let (choice, form) = (self.choice, self.form);
        let (is_current, is_search) = (places.top_choice() == choice, choice == TopChoice::Place(Place::Search));
        let face = if is_search {
            // As in the bar at the bottom, everyone knows what it is.
            icon(Icon::Search, TopForm::SEARCH)
        } else if form.has_icons && !is_current {
            icon(choice.icon(), TopForm::ICON)
        } else {
            text(choice.name()).font(theme.fixed_font(form.size, SemiBold)).line_limit(1).fixed_size()
        };
        // Nothing takes the room of the pill where it isn't.
        let pill = is_current.then(|| Shape::rounded(theme.bar_corner.min(20.0)).fill(theme.text).matched("pill"));
        face.fg(if is_current { theme.background } else { theme.text })
            .pad_x(if is_search { form.room.min(10.0) } else { form.room }).min_size(44.0, 40.0)
            .background(zstack(els![pill])).min_height(44.0).content_shape(Shape::RECT)
            .press_button(move || Places::shared().choose_top(choice))
            .help(format!("{} (Ctrl+{})", choice.name(), self.number))
            .says(Says { label: Some(choice.name().into()), role: Some(Role::Tab), is_selected: Some(is_current), is_whole: true, ..Says::default() })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}
