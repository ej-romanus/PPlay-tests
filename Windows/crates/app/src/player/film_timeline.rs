//! The film's timeline. The time changes several times a second. Only this view reads it, so the other controls are not drawn again each time.

use std::cell::Cell;
use std::time::Instant;

use pplay_base::clock;
use pplay_draw::Picture;
use pplay_logic::player::controls::{FilmTimeline as Line_, LoopMark, PlayerLayout, TimelinePlace, over_finger};
use pplay_logic::player::preview::Scrub;
use pplay_logic::player::{Clock, PlaybackSettings};

use crate::player::{FILM_MUTED, OnFilm, PlayerState, preview_picture};
use crate::prelude::*;

pub struct FilmTimeline {
    pub state: Rc<PlayerState>,
    pub layout: PlayerLayout,
    /// Tells of the pictures that come further up, to the first few who could use them.
    pub teaches: bool,
}

/// What of a hand on the line is remembered.
struct Held { is_held: Signal<bool>, /// It looks for a place, and didn't just press.
    is_looking: Signal<bool>, let_go_at: Cell<Instant> }

impl FilmTimeline {
    fn lets_go(state: &PlayerState) {
        state.companion.previews.set_scrub(None);
        if state.dragging.peek() { state.dragging.set(false) }
    }
}

impl View for FilmTimeline {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, is_still) = (self.state.clone(), cx.reduces_motion());
        let held = cx.keep(|| Held { is_held: Signal::new(false), is_looking: Signal::new(false), let_go_at: Cell::new(clock::now()) });
        let (model, previews) = (&state.model, &state.companion.previews);
        let (duration, scrub) = (model.duration.get(), previews.scrub());
        let time = scrub.as_ref().map(Scrub::to).or_else(|| state.fingers.moves_to()).unwrap_or_else(|| model.time.get());
        let (lands, landed, leaves, looks) = (held.clone(), state.clone(), state.clone(), held.clone());
        let forgets = previews.clone();
        let is_held = held.is_held.get();
        hstack(16.0, els![
            self.track(cx, &held, time, duration),
            (duration > 0.0).then(|| self.clock(time, duration)),
        ]).lettering(14.0, SemiBold).monospaced_digit().line_limit(1).min_height(44.0)
            .task_id(is_held, move || {
                let held = looks.clone();
                async move {
                    held.is_looking.set(false);
                    if !is_held { return }
                    seconds(Line_::LOOKS_AFTER).await;
                    held.is_looking.set(true);
                }
            })
            .on_change(scrub.as_ref().map(Scrub::is_fine), |_, is_fine| if *is_fine == Some(true) { Line_::found() })
            // The picture that was let go of stays until the film is there. Mostly that is at once, and then nothing fades either.
            .on_change(model.is_landing.get(), move |_, is_landing| {
                if *is_landing { return }
                let is_at_once = clock::now().saturating_duration_since(lands.let_go_at.get()).as_secs_f64() < Line_::AT_ONCE;
                with_animation(if is_at_once { None } else { Motion::quick(is_still) }, || landed.companion.previews.has_landed());
            })
            .task_id(previews.landing().map(|landing| landing.scrub), move || {
                let previews = forgets.clone();
                async move {
                    if pplay_base::untracked(|| previews.landing().is_none()) { return }
                    seconds(Line_::LANDS_WITHIN).await;
                    previews.has_landed();
                }
            })
            .on_disappear(move || {
                FilmTimeline::lets_go(&leaves);
                leaves.companion.previews.set_glance(None);
                leaves.companion.previews.has_landed();
            })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.state, &other.state) && self.layout == other.layout && self.teaches == other.teaches }
}

impl FilmTimeline {
    fn clock(&self, time: f64, duration: f64) -> El {
        let (state, shows_place, layout) = (self.state.clone(), SHOWS_PLACE.get(), self.layout);
        let told = Line_::clock(time, duration, shows_place, &layout);
        let now = told.text;
        let whole = told.whole.map(|whole| part(move |cx| text(whole.clone()).fg(cx.theme().dock_text.opacity(0.7))));
        text(told.room).hidden().accessibility_hidden(true).overlay_at(Align::TRAILING, hstack(0.0, els![text(now), whole]).fixed_size()).min_height(44.0)
            .press_button(move || { SHOWS_PLACE.toggle(); state.touch() })
            .says(Says { label: Some(told.label.into()), value: Some(told.value.into()), hint: Some(tr!("Shows the other one").into()), is_whole: true, role: Some(Role::Button), ..Says::default() })
    }

    fn track(&self, cx: &mut Cx, held: &Rc<Held>, time: f64, duration: f64) -> El {
        let (theme, is_still, layout, state, held, teaches) = (cx.theme(), cx.reduces_motion(), self.layout, self.state.clone(), held.clone(), self.teaches);
        let adjusts = state.clone();
        geometry(move |area, _| {
            let (width, height) = (area.size.w, area.size.h);
            let (theme, state, held) = (theme.clone(), state.clone(), held.clone());
            part(move |_| {
                let previews = state.companion.previews.clone();
                let (is_held, scrub) = (held.is_held.get(), previews.scrub());
                // The pointer over it, before anyone presses.
                let glance = if is_held || scrub.is_some() { None } else { previews.glance() };
                let at = width * TimelinePlace::part(time, duration);
                let (drags, follows) = (FilmTimeline::drags(&state, &held, layout, teaches, width, duration), previews.clone());
                line(&state, &theme, at, duration, width, is_held, scrub.as_ref(), glance.as_ref()).frame_at(width, height, Align::LEADING)
                    .animation(Motion::quick(is_still), is_held).animation(Motion::quick(is_still), glance.is_none())
                    .content_shape(Shape::RECT).on_drag(DragSpec::after(0.0), drags)
                    .on_hover_at(move |place| follows.set_glance(place.filter(|_| duration > 0.0).map(|place| Scrub::at(place.x, width, duration))))
                    .overlay(over_line(&state, &held, layout, teaches, at, duration, width, scrub, glance))
            })
        }).height(44.0).disabled(duration <= 0.0)
            .says(Says {
                label: Some(tr!("Timeline").into()), value: Some(Line_::spoken(time, duration).into()), role: Some(Role::Slider), is_whole: true,
                adjusts: Some(Rc::new(move |is_more| {
                    let step = PlaybackSettings::skip_step() as f64;
                    adjusts.model.skip(if is_more { step } else { -step });
                    adjusts.touch();
                })),
                ..Says::default()
            })
    }

    fn drags(state: &Rc<PlayerState>, held: &Rc<Held>, layout: PlayerLayout, teaches: bool, width: f64, duration: f64) -> impl Fn(Drag) + 'static {
        let (state, held) = (state.clone(), held.clone());
        move |hand| pplay_base::untracked(|| {
            let (model, previews) = (&state.model, &state.companion.previews);
            let mut scrub = previews.scrub().unwrap_or_else(|| Scrub::new(model.time.peek(), duration, Line_::reach(&layout)));
            scrub.moves(hand.at.x, Line_::lift(hand.at.y), width);
            match hand.phase {
                DragPhase::Began | DragPhase::Moved => {
                    held.is_held.set(true);
                    previews.has_landed();
                    previews.set_scrub(Some(scrub));
                    if !state.dragging.peek() { state.dragging.set(true) }
                }
                DragPhase::Ended => {
                    if shows_hint(&state, &held, teaches) { Line_::told() }
                    if !scrub.stays() {
                        held.let_go_at.set(clock::now());
                        model.drag(scrub.to(), scrub.is_fine());
                        if model.is_landing.peek() { previews.lands(scrub) }
                    }
                    held.is_held.set(false);
                    FilmTimeline::lets_go(&state);
                    // The pointer still stands there, and would keep its picture over the film.
                    previews.set_glance(None);
                    state.touch();
                }
                // The system took the pointer.
                DragPhase::Cancelled => { held.is_held.set(false); FilmTimeline::lets_go(&state) }
            }
        })
    }
}

static SHOWS_PLACE: KeptSetting<bool> = KeptSetting::new("TimelineShowsLength", false);

fn shows_hint(state: &PlayerState, held: &Held, teaches: bool) -> bool {
    let previews = &state.companion.previews;
    Line_::shows_hint(teaches, held.is_looking.get(), !previews.is_off() && previews.current().is_some())
}

#[allow(clippy::too_many_arguments)]
fn line(state: &Rc<PlayerState>, theme: &Theme, at: f64, duration: f64, width: f64, is_held: bool, scrub: Option<&Scrub>, glance: Option<&Scrub>) -> El {
    let thick = Line_::thick(theme.timeline, is_held, glance.is_some());
    let (gap, marks, accent, knob) = (theme.dock_gap, theme.dock_text, theme.dock_accent, theme.knob);
    let gaps = state.model.chapters.with(|chapters| TimelinePlace::gaps(chapters, duration));
    let parts: Vec<(f64, f64)> = state.companion.skipper.parts.with(|parts| Line_::skip_marks(parts, duration, width).collect());
    let end = move |at: f64| Shape::Capsule.fill(marks).frame(3.0, thick + 10.0).offset(at - 1.5, 0.0);
    zstack(els![
        Shape::Capsule.fill(theme.dock_track).height(thick),
        LoadedPart { state: state.clone(), width, thick }.el(),
        Shape::Capsule.fill(accent).frame(at, thick),
        for_each(gaps, |place| (place * 1e6) as i64, |place| color(gap).frame(3.0, thick).offset(width * place - 1.5, 0.0)),
        zstack(for_each(parts, |part| (part.0 * 100.0) as i64, |(from, wide)| Shape::Capsule.fill(marks).opacity(0.75).frame(wide, 3.0).offset(from, thick / 2.0 + 5.0))).align(Align::LEADING)
            .opacity(if is_held || glance.is_some() { 1.0 } else { 0.0 }),
        glance.map(|glance| Shape::Capsule.fill(marks).frame(3.0, thick + 8.0).offset(width * TimelinePlace::part(glance.to(), duration) - 1.5, 0.0)),
        for_each(Line_::loop_marks(state.fingers.repeats.get(), duration, width).into_iter().enumerate(), |mark| mark.0, |(_, mark)| match mark {
            LoopMark::End(place) => end(place),
            LoopMark::Part(from, to) => Shape::Capsule.fill(accent).opacity(0.45).frame(to - from, thick + 4.0).offset(from, 0.0),
        }),
        Shape::Circle.fill(accent).frame(knob, knob).scale(if is_held { 1.25 } else { 1.0 }).offset(at - knob / 2.0, 0.0),
        scrub.map(|scrub| Shape::Circle.border(marks, 3.0).frame(16.0, 16.0).offset(width * TimelinePlace::part(scrub.from, duration) - 8.0, 0.0)),
    ]).align(Align::LEADING)
}

/// The bubble of the hand that holds the knob, or else the pointer's, or that of the place that the film is on its way to.
#[allow(clippy::too_many_arguments)]
fn over_line(state: &Rc<PlayerState>, held: &Held, layout: PlayerLayout, teaches: bool, at: f64, duration: f64, width: f64, scrub: Option<Scrub>, glance: Option<Scrub>) -> El {
    let previews = &state.companion.previews;
    let hints = shows_hint(state, held, teaches);
    let place = |scrub: &Scrub| width * TimelinePlace::part(scrub.to(), duration);
    let over = |x: f64, is_glance: bool, bubble: El| custom(OverFinger { x, y: Line_::bubble_y(&layout, is_glance) }, els![bubble]).allows_hit_testing(false);
    let shown = if let Some(scrub) = scrub.as_ref().filter(|scrub| !scrub.is_fine() || previews.is_off()) {
        Some(over(at, false, bubble(state, &layout, scrub, previews.current(), false, hints)).id("held"))
    } else if let Some(glance) = &glance {
        Some(over(place(glance), true, bubble(state, &layout, glance, previews.current(), true, false)).id("glance"))
    } else if let Some(landing) = previews.landing().filter(|_| scrub.is_none()) {
        Some(over(place(&landing.scrub), false, bubble(state, &layout, &landing.scrub, landing.picture.clone(), false, hints))
            .transition(Transition::apart(Transition::Identity, Transition::Opacity)).id("landing"))
    } else { None };
    zstack(els![shown])
}

/// The picture and the time at the hand, and the chapter it is in, over the timeline.
fn bubble(state: &PlayerState, layout: &PlayerLayout, scrub: &Scrub, picture: Option<Picture>, is_glance: bool, hints: bool) -> El {
    let model = &state.model;
    let has_picture = picture.is_some() && !state.companion.previews.is_off();
    let told = state.companion.skipper.parts.with(|parts| model.chapters.with(|chapters| Line_::bubble(scrub, parts, chapters, is_glance, has_picture, hints)));
    let (shape, width, has_none) = (model.shape.get(), Line_::bubble_width(layout), picture.is_none());
    part(move |cx| {
        let motion = Motion::quick(cx.reduces_motion());
        vstack(6.0, els![
            picture.clone().filter(|_| told.shows_picture).map(|picture| preview_picture(Some(picture), width, 2.0, shape).transition(Transition::Opacity)),
            vstack(0.0, els![
                text(told.first.clone()).lettering(if told.stays { 15.0 } else { 17.0 }, Bold),
                (!told.more.is_empty()).then(|| text(told.more.clone()).lettering(13.0, SemiBold).fg(FILM_MUTED)),
                told.shows_hint.then(|| text(tr!("Slide up for small steps")).lettering(13.0, Medium).fg(FILM_MUTED).transition(Transition::Opacity)),
            ]).line_limit(1).on_film().pad_y(3.0),
        // Only the first one comes softly. The next ones take its place at once.
        ]).animation(motion, has_none).animation(motion, told.shows_hint)
    })
}

/// Puts one view over the pointer, but never past the ends of the timeline.
#[derive(Clone, Copy, PartialEq)]
pub struct OverFinger { /// The middle of its lower edge.
    pub x: f64, pub y: f64 }

impl Layout for OverFinger {
    fn lay_out(&self, offered: Prop, kids: &mut Kids) -> Arranged {
        let all = size(offered.w.unwrap_or(10.0), offered.h.unwrap_or(10.0));
        let room = Prop::new(Some(all.w), None);
        let places = (0..kids.len()).map(|number| {
            let takes = kids.measure(number, room);
            (point(over_finger(self.x, takes.w, all.w) - takes.w / 2.0, self.y - takes.h), room)
        }).collect();
        Arranged { size: all, places }
    }
    fn same(&self, other: &dyn std::any::Any) -> bool { other.downcast_ref::<OverFinger>() == Some(self) }
}

/// How far the film is loaded, looked at once a second.
struct LoadedPart { state: Rc<PlayerState>, width: f64, thick: f64 }

impl View for LoadedPart {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, loaded, model) = (cx.theme(), cx.state(|| 0.0), self.state.model.clone());
        Shape::Capsule.fill(theme.dock_loaded).frame(self.width * loaded.get(), self.thick).task(move || {
            let model = model.clone();
            async move { loop { loaded.set(TimelinePlace::part(model.buffered.peek(), model.duration.peek())); seconds(Line_::LOOKS).await } }
        })
    }
    fn same(&self, other: &Self) -> bool { self.width == other.width && self.thick == other.thick && Rc::ptr_eq(&self.state, &other.state) }
}

/// The film's time as words, for what else tells of it.
pub fn time_words(time: f64) -> String { Clock::text(time) }
