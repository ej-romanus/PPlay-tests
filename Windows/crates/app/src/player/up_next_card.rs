//! The next episode or film in the corner, while the one before it ends. Or the question whether anyone is still there.

use pplay_logic::pictures::WantedStill;
use pplay_logic::player::controls::PlayerLayout;
use pplay_logic::player::next::{CardKind, NextButton as Part, NextCard, NextShown, UpNextCard as Card};
use pplay_logic::player::touch::TouchNotes;
use pplay_logic::shell::Showing;
use pplay_logic::title::TitleWords;

use crate::player::{OnFilm, PlayerState};
use crate::prelude::*;

pub struct UpNextCard { pub state: Rc<PlayerState>, pub layout: PlayerLayout, pub shows_controls: bool }

/// What the card and the page at the end say of what comes.
pub fn with_next<T>(showing: Option<&Rc<Showing>>, ask: impl FnOnce(Option<NextShown>) -> T) -> T {
    let Some(showing) = showing else { return ask(None) };
    let name = showing.next_name();
    ask(Some(NextShown { lacks_next: showing.lacks_next(), next_name: &name, goes_to_film: showing.goes_to_film() }))
}

impl UpNextCard {
    fn next(&self) -> Option<Episode> { self.state.showing.as_ref()?.next.get().map(|next| next.covered().into_owned()) }
    fn name(&self) -> String { with_next(self.state.showing.as_ref(), Card::name) }
}

impl View for UpNextCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, layout, shows_controls) = (self.state.clone(), self.layout, self.shows_controls);
        let (card, companion, is_still) = (state.companion.up_next.card.get(), state.companion.clone(), cx.reduces_motion());
        let kind = Card::kind(card, state.after.titles.with(|titles| !titles.is_empty()), shows_controls);
        // In a low window the card would lie over the buttons in the middle.
        let is_short = shows_controls && layout.is_low();
        let next = self.next();
        let spoken = Card::spoken(card, kind, next.as_ref().map(TitleWords::name).as_deref());
        let shown = match card {
            Some(NextCard::Next { seconds, is_in_credits }) => next.map(|next| {
                if is_short || kind == CardKind::Line { pill(Card::words(seconds, Some(&self.name())), seconds, move || companion.play_next()).id("line") }
                else { self.bare(&next, seconds, is_in_credits).id("card") }
            }),
            Some(NextCard::Asking { episodes }) => Some(self.asks(episodes).id("asks")),
            Some(NextCard::Over { .. }) => (kind == CardKind::Over).then(|| { let state = state.clone(); pill(tr!("What to watch next"), None, move || state.show_after()).id("over") }),
            None => None,
        };
        zstack(els![shown.map(|el| el.transition(Transition::Opacity))]).animation(Motion::quick(is_still), kind)
            .on_change_initial(kind, move |before, now| if Card::is_news(*before, *now) && let Some(words) = &spoken { announce(words) })
            .text_up_to(TextSize::XXX_LARGE).pad_x(layout.side()).pad_bottom(TouchNotes::foot(&layout, shows_controls)).fill_all(Align::BOTTOM_TRAILING)
    }
}

/// A number that counts down. The digits that stay don't move.
#[track_caller]
fn counts(words: String, _seconds: Option<i64>) -> El { text(words).monospaced_digit() }

#[track_caller]
fn pill(words: String, seconds: Option<i64>, act: impl Fn() + 'static) -> El {
    hstack(10.0, els![counts(words, seconds).lettering(16.0, Bold).line_limit(1), icon(Icon::Next, 21.0)]).film_words().press_button(act)
}

impl UpNextCard {
    /// Without a box, as everything that only offers something.
    fn bare(&self, next: &Episode, seconds: Option<i64>, is_in_credits: bool) -> El {
        let (showing, companion) = (self.state.showing.clone(), self.state.companion.clone());
        let (small, at) = (size(124.0, 70.0), next.clone());
        let film = showing.as_ref().and_then(|showing| showing.film_of(next));
        let details = showing.as_ref().and_then(|showing| showing.details.get());
        let picture = if let Some(film) = film { Some(TitlePicture::new(film, small).wide().shape(ArtShape::SmallStill).without_name().el()) } else {
            showing.as_ref().and_then(|showing| showing.pictured()).map(|title| EpisodePicture {
                wanted: WantedStill::of(&at, details.as_ref().map(|details| details.genres.as_slice()).unwrap_or_default()), title, size: small, shape: ArtShape::SmallStill,
                number: at.episode.map(|number| number.to_string()), writes_name: true,
            }.el())
        };
        // Its end says which season it is.
        let more = showing.as_ref().and_then(|showing| showing.series_of(next)).or_else(|| details.as_ref().and_then(|details| TitleWords::finale(next, details)));
        let dismisses = companion.clone();
        vstack(12.0, els![
            hstack(13.0, els![
                picture,
                vstack(3.0, els![
                    counts(Card::words(seconds, Some(&self.name())), seconds).lettering(14.0, Medium),
                    text(TitleWords::name(next)).lettering(16.0, Bold).line_limit(2).fixed(false, true),
                    more.map(|more| text(more).lettering(14.0, Medium).line_limit(2).fixed(false, true)),
                ]).align(H::Leading).on_film().fill_width(H::Leading),
            ]).says(Says { is_whole: true, ..Says::default() }),
            hstack(8.0, els![
                NextButton { seconds, act: Rc::new(move || companion.play_next()) }.el(),
                ThemeButton::new(ButtonLook::Film).height(46.0).fills().padding(10.0).button(move || dismisses.up_next.dismiss(), text(Card::hide(is_in_credits))),
            ]),
        // A click that misses its buttons doesn't pause the film.
        ]).align(H::Leading).max_width(320.0).content_shape(Shape::RECT).on_tap(|| {})
    }

    /// Then what has played wasn't only episodes.
    fn is_about_films(&self) -> bool {
        self.state.showing.as_ref().is_some_and(|showing| showing.goes_to_film() || showing.title.with(|title| title.as_ref().is_some_and(|title| !title.is_series())))
    }

    fn asks(&self, episodes: i64) -> El {
        let (companion, state) = (self.state.companion.clone(), self.state.clone());
        let words = if self.is_about_films() { tr!("Nobody has touched PPlay for a while.") } else { Card::asking(episodes) };
        boxed(vstack(12.0, els![
            vstack(4.0, els![
                text(tr!("Still watching?")).lettering(18.0, Bold).says(Says { role: Some(Role::Heading), ..Says::default() }),
                part(move |cx| text(words.clone()).lettering(15.0, Regular).line_spacing(2.0).fg(cx.theme().muted)),
            ]).align(H::Leading).pad_x(6.0).pad_top(4.0),
            hstack(8.0, els![
                ThemeButton::new(ButtonLook::Main).height(46.0).fills().padding(10.0).button(move || companion.play_next(), text(tr!("Keep watching"))),
                ThemeButton::new(ButtonLook::Quiet).height(46.0).padding(24.0).button(move || state.close(), text(tr!("Stop"))),
            ]),
        ]).align(H::Leading))
    }
}

/// A question has to be read, whatever the film shows behind it.
fn boxed(content: El) -> El {
    part(move |cx| {
        let theme = cx.theme().on_panel();
        let shape = Shape::rounded(theme.panel_corner);
        // Nothing of a line of subtitles behind it.
        content.clone().fg(theme.text).padding(12.0).max_width(344.0).back(Tone::BLACK.opacity(0.88), shape.clone()).overlay(shape.clone().border(theme.line, 1.0))
            .content_shape(shape).on_tap(|| {}).env(&THEME, theme)
    })
}

/// Fills up from the left until the next episode starts by itself.
pub struct NextButton { /// `None` when it waits for a click.
    pub seconds: Option<i64>, pub act: Act }

impl View for NextButton {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_still, seconds, act) = (cx.theme(), cx.reduces_motion(), self.seconds, self.act.clone());
        // The most there were, so that it fills evenly whenever it came up.
        let whole = cx.state(|| seconds.unwrap_or(0));
        let most = whole.get().max(seconds.unwrap_or(0));
        let filled = Part::part(seconds, whole.get());
        let (shape, back) = (Shape::rounded(theme.corner.min(23.0)), theme.hero_main());
        // It begins anew without running back.
        let fills = (!is_still && seconds.is_some_and(|seconds| seconds != most)).then(|| Animation::linear(1.0));
        caption(tr!("Play now"), Icon::Play, 18.0).lettering(16.0, Bold).line_limit(1).minimum_scale_factor(0.75).fg(theme.on_hero_main()).pad_x(10.0)
            .flex(Flexible { max_w: Some(f64::INFINITY), min_h: Some(46.0), ..flexible() })
            .background(zstack(els![
                color(back).opacity(if seconds.is_none() { 1.0 } else { 0.62 }),
                geometry(move |area, _| color(back).width(area.size.w * filled).fill_width(H::Leading).animation(fills, (filled * 1e6) as i64)),
            ]).align(Align::LEADING).clip_shape(shape.clone())).content_shape(shape).press_button(move || act())
            .on_change(seconds, move |_, seconds| whole.set(whole.peek().max(seconds.unwrap_or(0))))
    }
}
