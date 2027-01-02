//! Back, play and forward, and the sign for a skip.

use std::cell::Cell;

use pplay_logic::player::controls::PlayerLayout;
use pplay_logic::player::touch::Fingers;
use pplay_logic::player::{Phase, PlaybackSettings};

use crate::player::{OnFilm, PlayerState, film_ring};
use crate::prelude::*;

/// Back, play and forward: only the icons, far apart, with a soft shadow so that they show over snow, sky and daylight.
pub struct MiddleButtons { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for MiddleButtons {
    fn body(&self, _: &mut Cx) -> El {
        let (model, step) = (&self.state.model, PlaybackSettings::skip_step());
        hstack(self.layout.middle_gap(), els![self.skip(-1, tr!("Back %lld seconds", count = step)), self.play(), self.skip(1, tr!("Forward %lld seconds", count = step))])
            .on_film()
            // They are large already.
            .env(&TEXT_SIZE, TextSize::LARGE)
            .disabled(model.phase.get() == Phase::Opening && !model.takes_skips())
    }
}

impl MiddleButtons {
    fn play(&self) -> El {
        let (state, model, layout) = (self.state.clone(), &self.state.model, self.layout);
        let (has_ended, is_paused) = (model.phase.get() == Phase::Ended, model.paused.get());
        let (label, show) = if has_ended { (tr!("Play again"), Icon::Refresh) } else if is_paused { (tr!("Play"), Icon::Play) } else { (tr!("Pause"), Icon::Pause) };
        // A pause sign would say that it plays.
        let waits = !has_ended && !is_paused && (model.buffering.get() || !model.showing.get());
        // It changes while the button springs back from the pointer, and would fade from one icon to the other.
        let face = zstack(els![if waits { film_ring(if layout.is_big() { 56.0 } else { 46.0 }, 5.0).accessibility_hidden(true) } else { icon(show, if layout.is_big() { 60.0 } else { 50.0 }) }]).still();
        let label: Rc<str> = label.into();
        face.frame(layout.play(), layout.play()).content_shape(Shape::RECT).press_button(move || { state.model.toggle_play(); state.touch() })
            .says(Says { label: Some(label.clone()), value: waits.then(|| tr!("Loading").into()), ..Says::default() }).help(label)
    }

    fn skip(&self, way: i64, label: String) -> El {
        let (state, label) = (self.state.clone(), Rc::<str>::from(label));
        SkipArrow { way, fingers: state.fingers.clone(), layout: self.layout, size: None }.el()
            .press_button(move || { state.fingers.skip(way, false); state.touch() }).accessibility_label(label.clone()).help(label)
    }
}

/// How far the arrow is turned, how far the seconds are on their way, and how much is seen of them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Turn { angle: f64, way: f64, shown: f64 }

impl Turn {
    const LENGTH: f64 = 0.81;

    /// After so many seconds, for one that began as `self`.
    fn at(self, time: f64) -> Turn {
        // Smooth from one value to the other, as a cubic key frame is.
        let smooth = |from: f64, to: f64, part: f64| { let part = part.clamp(0.0, 1.0); from + (to - from) * part * part * (3.0 - 2.0 * part) };
        let line = |from: f64, to: f64, part: f64| from + (to - from) * part.clamp(0.0, 1.0);
        let angle = if time < 0.13 { smooth(self.angle, 55.0, time / 0.13) } else { 55.0 * snaps_back(time - 0.13) };
        let shown = if time < 0.09 { line(self.shown, 1.0, time / 0.09) } else { line(1.0, 0.0, (time - 0.61) / 0.2) };
        Turn { angle, way: smooth(self.way, 1.0, time / 0.26), shown }
    }
}

/// How much is left of the way after so long, with SwiftUI's snappy spring: half a second, and a small bounce.
fn snaps_back(time: f64) -> f64 {
    let (whole, damping) = (std::f64::consts::TAU / 0.5, 0.85);
    let swing = whole * f64::sqrt(1.0 - damping * damping);
    f64::exp(-damping * whole * time) * ((swing * time).cos() + damping * whole / swing * (swing * time).sin())
}

/// The one sign for a skip, whether a button, a key or a wheel did it. The arrow turns with every skip, and the seconds fly out of it to the side that the film goes to.
/// Quick ones add up.
#[derive(Clone)]
pub struct SkipArrow { /// 1 for forward, -1 for back.
    pub way: i64, pub fingers: Rc<Fingers>, pub layout: PlayerLayout, /// `None` for the player's own.
    pub size: Option<f64> }

impl View for SkipArrow {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_still, step) = (cx.theme(), cx.reduces_motion(), PlaybackSettings::skip_step());
        // The sum is kept while it fades, when the skip is over.
        let (turns, sum, now) = (cx.state(|| 0usize), cx.state(|| 0i64), cx.keep(|| Cell::new(Turn::default())));
        let (way, side) = (self.way, self.way as f64);
        let size = self.size.unwrap_or(if self.layout.is_big() { 46.0 } else { 38.0 });
        let room = self.size.map_or(self.layout.skip(), |size| size + 14.0);
        let (shown, number) = (sum.get(), turns.get());
        let face = move |turn: Turn| {
            let sign = if way < 0 { "−" } else { "+" };
            icon(if way < 0 { Icon::Skipback } else { Icon::Skipforward }, size).rotation(if is_still { 0.0 } else { turn.angle * side })
                .overlay(text(step.to_string()).font(theme.fixed_font(size * 12.0 / 34.0, Bold)).offset(0.0, size * 1.4 / 34.0).opacity(1.0 - turn.shown))
                .overlay(text(format!("{sign}{}", shown.abs())).font(theme.fixed_font(size * 17.0 / 34.0, Bold)).monospaced_digit().fixed_size()
                    .offset(side * size * if is_still { 1.25 } else { 0.2 + 1.05 * turn.way }, 0.0).opacity(turn.shown).accessibility_hidden(true))
                .frame(room, room).content_shape(Shape::RECT)
        };
        let moves = part(move |cx| {
            let (began, is_over, now, face) = (cx.state(|| now.get()), cx.state(|| number == 0), now.clone(), face.clone());
            moving(&[if is_over.get() { Turn::LENGTH } else { 0.0 }], move |time| {
                let turn = if number == 0 { Turn::default() } else { began.peek().at(time[0]) };
                now.set(if time[0] >= Turn::LENGTH { Turn::default() } else { turn });
                face(turn)
            }).on_appear(move || if !is_over.peek() { with_animation(Animation::linear(Turn::LENGTH), || is_over.set(true)) })
        }).id(number);
        // Where it only comes because of a skip, it turns as it comes.
        zstack(els![moves]).on_change_initial(self.fingers.skipped(way), move |_, skipped| if let Some(skipped) = skipped { sum.set(*skipped); turns.update(|turns| *turns += 1) })
    }
    fn same(&self, other: &Self) -> bool { self.way == other.way && self.layout == other.layout && self.size == other.size && Rc::ptr_eq(&self.fingers, &other.fingers) }
}
