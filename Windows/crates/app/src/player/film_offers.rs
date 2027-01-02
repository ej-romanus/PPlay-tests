//! What can be done with the place where the film is: the buttons that stand on the film by themselves.

use pplay_logic::player::WayBack;
use pplay_logic::title::TitleWords;
use pplay_logic::player::controls::PlayerLayout;
use pplay_logic::player::skips::SkipOffer;
use pplay_logic::player::touch::{TouchNotes, Trouble};

use crate::player::{OnFilm, PlayerState};
use crate::prelude::*;

/// An icon and a word on the film.
#[track_caller]
fn film_line(before: Option<Icon>, words: String, after: Option<Icon>) -> El {
    hstack(10.0, els![before.map(|show| icon(show, 21.0)), text(words).lettering(16.0, Bold).monospaced_digit().line_limit(1), after.map(|show| icon(show, 21.0))]).film_words()
}

/// Leaves out the opening, the recap or the credits. It is there with the controls and without them.
pub struct SkipButton { pub state: Rc<PlayerState>, pub layout: PlayerLayout, pub shows_controls: bool }

impl SkipButton {
    fn words(&self, offer: SkipOffer) -> String {
        match offer {
            SkipOffer::Skip(_) if self.state.companion.skipper.takes_opening.get() => tr!("Skip recap and intro"),
            SkipOffer::Skip(part) => part.kind.skip(),
            SkipOffer::Back(part) => part.kind.go_back(),
        }
    }
}

impl View for SkipButton {
    fn body(&self, cx: &mut Cx) -> El {
        let (skipper, layout) = (&self.state.companion.skipper, self.layout);
        let offer = if self.shows_controls || skipper.stands_alone.get() { skipper.offer.get() } else { None };
        let button = offer.map(|offer| {
            let (words, companion, is_back) = (self.words(offer), self.state.companion.clone(), matches!(offer, SkipOffer::Back(_)));
            let said = words.clone();
            film_line(is_back.then_some(Icon::Back), words, (!is_back).then_some(Icon::Next)).press_button(move || companion.skip())
                .transition(Transition::Opacity).on_appear(move || announce(&said))
        });
        zstack(els![button]).animation(Motion::quick(cx.reduces_motion()), offer).text_up_to(TextSize::XXX_LARGE)
            .pad_trailing(layout.side()).pad_bottom(TouchNotes::foot(&layout, self.shows_controls)).fill_all(Align::BOTTOM_TRAILING)
    }
}

/// The other corner: a better source, the episode that was left, or the place where the film was.
pub struct WaysBack { pub state: Rc<PlayerState>, pub layout: PlayerLayout, pub shows_controls: bool }

impl View for WaysBack {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, layout, shows_controls) = (&self.state, self.layout, self.shows_controls);
        let trouble = state.model.trouble.get().filter(|_| state.showing.is_some() && state.model.phase.get() == pplay_logic::player::Phase::Ready && !state.model.waits_for_internet());
        let way_back = state.companion.way_back.get();
        if let Some(trouble) = trouble { return self.for_trouble(trouble).id("trouble") }
        let episode = state.showing.as_ref().and_then(|showing| showing.left.with(|left| left.as_ref().map(|left| left.episode.clone())));
        if let Some(episode) = episode.filter(|_| way_back != WayBack::None && state.fingers.came_from.with(Option::is_none)) {
            let is_here = way_back == WayBack::Alone || way_back == WayBack::WithControls && shows_controls;
            let button = is_here.then(|| {
                let name = episode.number().map_or_else(|| TitleWords::name(&episode.covered()), |number| number.to_string());
                let (words, companion) = (TouchNotes::way_back(&name), state.companion.clone());
                let said = words.clone();
                film_line(Some(Icon::Back), words, None).press_button(move || companion.go_back()).transition(Transition::Opacity).on_appear(move || announce(&said))
            });
            return zstack(els![button]).animation(Motion::quick(cx.reduces_motion()), is_here).at_film_foot(&layout, shows_controls).id("episode");
        }
        let place = state.fingers.came_from.get();
        let button = place.map(|place| {
            let state = state.clone();
            film_line(Some(Icon::Back), TouchNotes::return_words(place), None).press_button(move || { state.fingers.go_back(); state.touch() }).transition(Transition::Opacity)
        });
        zstack(els![button]).animation(Motion::FADE, place).at_film_foot(&layout, shows_controls).id("return")
    }
}

impl WaysBack {
    /// The stream stalls, or is too slow, so there is another one to go to.
    fn for_trouble(&self, trouble: Trouble) -> El {
        let state = self.state.clone();
        vstack(1.0, els![text(trouble.words()).lettering(14.0, Medium), text(trouble.offer()).lettering(16.0, Bold)]).align(H::Leading).line_limit(1).film_words()
            .press_button(move || state.leave_source()).at_film_foot(&self.layout, self.shows_controls).transition(Transition::Opacity).on_appear(move || announce(&trouble.words()))
    }
}

/// All there is on a locked screen, for a moment after it was touched.
pub struct LockedScreen { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for LockedScreen {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_still, is_held, shows) = (cx.theme(), cx.reduces_motion(), cx.state(|| false), self.state.fingers.shows_unlock.get());
        let fingers = self.state.fingers.clone();
        let button = shows.then(|| {
            let (unlocks, presses, acts, held) = (fingers.clone(), fingers.clone(), fingers.clone(), is_held.get());
            let (accent, corner) = (theme.accent, theme.corner);
            hstack(10.0, els![icon(Icon::Lock, 22.0), text(tr!("Hold to unlock")).lettering(16.0, Bold).line_limit(1)]).film_words()
                // It fills up while it is held.
                .overlay_at(Align::LEADING, geometry(move |area, _| color(accent).opacity(0.35).width(if held { area.size.w } else { 0.0 }).fill_width(H::Leading))
                    .clip_shape(Shape::rounded(corner)).allows_hit_testing(false))
                .scale(if held && !is_still { 0.97 } else { 1.0 }).content_shape(Shape::RECT)
                .on_hold_pressing(TouchNotes::PATIENCE, TouchNotes::SLACK, move || unlocks.unlock(), move |held| {
                    with_animation(Animation::linear(if held { TouchNotes::PATIENCE } else { 0.15 }), || is_held.set(held));
                    if held { presses.keeps_unlock() } else { presses.lets_unlock_go() }
                })
                .says(Says { label: Some(tr!("Unlock the screen").into()), role: Some(Role::Button), is_whole: true, actions: vec![(tr!("Unlock the screen").into(), Rc::new(move || acts.unlock()) as Act)].into(), ..Says::default() })
                .transition(Transition::Opacity)
        });
        zstack(els![button]).animation(Motion::FADE, shows).text_up_to(TextSize::XXX_LARGE).pad_bottom(TouchNotes::unlock_foot(&self.layout)).fill_all(Align::BOTTOM)
    }
}
