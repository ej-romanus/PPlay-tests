//! Asks what the viewer thought of a title.

use std::cell::Cell;

use crate::prelude::*;
use pplay_logic::home::{Opinions, Thumb};
use pplay_logic::letterboxd::Letterboxd;
use pplay_logic::title::{Burst, OpinionLine as Words};

/// Asks what the viewer thought of a title: not for me, one thumb up, or two. The lit one takes it back.
pub struct OpinionLine {
    pub title: Poster,
    /// Letterboxd only knows films.
    pub is_film: bool,
    /// "What did you think?"
    pub prompt: String,
}

impl OpinionLine {
    /// Many stars there are two thumbs here, as long as the viewer says nothing else.
    fn rating(&self) -> Option<f64> { Letterboxd::shared().films().film(&self.title.name, self.title.release.as_deref())?.rating }

    /// - `round`: counts the taps, as only the last one is told.
    fn tap(title: &Poster, thumb: Thumb, round: &Rc<Cell<u64>>) {
        let (opinions, title, round) = (Opinions::shared(), title.clone(), round.clone());
        let next = Words::next(opinions.of(&title.id), thumb);
        opinions.say(next, &title);
        let mine = round.get() + 1;
        round.set(mine);
        spawn(async move { if opinions.answer(next, &title, Core::shared()).await && round.get() == mine { announce(&tr!("More like %@ is on Home", title.name)) } });
    }
}

impl View for OpinionLine {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_large, round) = (cx.theme(), cx.text_size().is_accessibility(), cx.keep(|| Rc::new(Cell::new(0))));
        let said = Opinions::shared().of(&self.title.id);
        let lit = Words::lit(said, self.is_film, if self.is_film { self.rating() } else { None });
        let thumbs = for_each([Thumb::Not, Thumb::Like, Thumb::Love], |thumb| *thumb as usize, |thumb| {
            let (title, round) = (self.title.clone(), (*round).clone());
            ThumbButton { thumb, is_lit: lit == Some(thumb), is_said: said == Some(thumb), is_pale: lit.is_some_and(|lit| lit != thumb), act: Rc::new(move || OpinionLine::tap(&title, thumb, &round)) }.el()
        });
        let parts = els![
            text(self.prompt.as_str()).lettering(16.0, SemiBold).fg(theme.text).fixed(false, true),
            // The icons would grow out of their discs.
            hstack(8.0, thumbs).text_up_to(TextSize::XXX_LARGE),
        ];
        if is_large { vstack(8.0, parts).align(H::Leading) } else { hstack(14.0, parts) }
    }
}

struct ThumbButton {
    thumb: Thumb,
    is_lit: bool,
    /// The viewer lit it here, and not with stars on Letterboxd.
    is_said: bool,
    /// Another one is lit.
    is_pale: bool,
    act: Act,
}

/// How a thumb moves once it is tapped.
struct Turn;

impl Turn {
    /// Down in so many seconds, and then back with a spring.
    const DOWN: f64 = 0.1;
    const WHOLE: f64 = 0.6;

    /// From 0 to 1, where 1 is as far as it goes, and back.
    fn way(time: f64) -> f64 {
        if time <= 0.0 || time >= Turn::WHOLE { return 0.0 }
        if time < Turn::DOWN { let part = time / Turn::DOWN; return part * part * (3.0 - 2.0 * part) }
        // `Spring(duration: 0.34, bounce: 0.3)`
        let (pace, damping, time) = (std::f64::consts::TAU / 0.34, 0.7_f64, time - Turn::DOWN);
        let swing = pace * (1.0 - damping * damping).sqrt();
        (-damping * pace * time).exp() * ((swing * time).cos() + damping * pace / swing * (swing * time).sin())
    }
}

impl View for ThumbButton {
    fn body(&self, cx: &mut Cx) -> El {
        // How long ago it was tapped, in seconds.
        let (theme, is_still, time) = (cx.theme(), cx.reduces_motion(), cx.state(|| 0.0));
        let (thumb, is_lit, act, name) = (self.thumb, self.is_lit, self.act.clone(), Words::name(self.thumb));
        let label = moving(&[time.get()], move |now| {
            let (time, way) = (now[0], Turn::way(now[0]));
            let (surface, accent) = (theme.surface, theme.accent);
            changing_icon(icon_of(Words::icon(thumb, is_lit)), 23.0).fg(if is_lit { theme.ink } else { theme.text })
                .scale(1.0 - 0.15 * way).rotation(if thumb == Thumb::Not { -12.0 * way } else { 0.0 }).frame(44.0, 44.0).back(surface, Shape::Circle)
                .overlay(if thumb == Thumb::Love && time > 0.0 && time < Burst::WHOLE { burst(time, accent) } else { empty() })
        });
        label.press_button(move || {
            if !is_lit && !is_still {
                time.set(0.0);
                with_animation(Animation::linear(Turn::WHOLE), || time.set(Turn::WHOLE));
            }
            act()
        }).opacity(if self.is_pale { 0.45 } else { 1.0 }).animation(Motion::FADE, self.is_pale)
            .says(Says { label: Some(name.as_str().into()), is_selected: Some(is_lit), hint: self.is_said.then(|| tr!("Takes it back").into()), ..Says::default() }).help(name)
    }
}

/// Eight dots that fly out of two thumbs.
/// - `time`: in seconds.
#[track_caller]
pub fn burst(time: f64, tone: Tone) -> El {
    zstack((0..Burst::COUNT).map(|place| {
        let (at, size, opacity) = Burst::dot(place, time);
        Shape::Circle.fill(tone).frame(4.0, 4.0).scale(size).opacity(opacity).offset(at.x, at.y).id(place)
    }).collect()).allows_hit_testing(false).accessibility_hidden(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumb_goes_down_and_comes_back() {
        assert!(Turn::way(0.0) == 0.0 && Turn::way(Turn::WHOLE) == 0.0 && Turn::way(0.2) < 0.35);
        // Nothing jumps where the spring takes over, or at the end.
        assert!((Turn::way(0.0999) - 1.0).abs() < 0.01 && (Turn::way(0.1) - 1.0).abs() < 0.01 && Turn::way(0.5999).abs() < 0.01);
    }
}
