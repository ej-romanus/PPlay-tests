//! The film's artwork under a dark shade, for while there is no picture.

use std::cell::RefCell;
use std::time::Instant;

use pplay_base::clock;

use crate::player::{film_button, film_title_bar, player_space};
use crate::prelude::*;

/// The artwork, the way out, and something in the middle.
#[derive(Clone)]
pub struct FilmBackdrop { pub about: FilmAbout, pub on_close: Act, /// Stands in the middle, centred.
    pub content: El }

impl View for FilmBackdrop {
    fn body(&self, cx: &mut Cx) -> El {
        // Nothing is where the wide artwork should be, so the poster takes its place.
        let lacks_art = cx.state(|| false);
        let (about, on_close, content) = (self.about.clone(), self.on_close.clone(), self.content.clone());
        let middle = content.text_align(H::Center).fill_width(H::Center);
        player_space(move |layout, _| {
            let art = if lacks_art.get() { about.poster.clone() } else { about.art.clone().or_else(|| about.poster.clone()) };
            let on_close = on_close.clone();
            zstack(els![
                color(Tone::BLACK),
                art.map(|art| Drifting { art, size: layout.size, on_missing: Rc::new(move || lacks_art.set(true)) }.el()),
                fill(linear(&[Tone::BLACK.opacity(0.56).into(), Tone::BLACK.opacity(0.66).into(), Tone::BLACK.opacity(0.84).into()], Unit::TOP, Unit::BOTTOM)).allows_hit_testing(false),
                film_title_bar(),
                fits(Some(Axis::Down), els![middle.clone(), scroll(Axis::Down, middle.clone()).el()])
                    .fill_all(Align::CENTER).pad_x(layout.side()).pad_y(layout.top() + 50.0),
                film_button(tr!("Close"), Icon::Close, &layout, move || on_close()).text_up_to(TextSize::XXX_LARGE)
                    .pad_trailing(layout.side() - 6.0).pad_top(layout.top()).says(Says { priority: 1.0, ..Says::default() }),
            ]).align(Align::TOP_TRAILING).fg(Tone::WHITE)
        })
    }
}

/// Comes closer very slowly, so that a wait doesn't look like a standstill. From the search for a source to the first picture there are several of these
/// after each other, and each goes on where the last one was.
#[derive(Clone)]
struct Drifting { art: Url, size: Size, on_missing: Act }

impl Drifting { const LENGTH: f64 = 24.0; const FARTHEST: f64 = 1.08; }

impl View for Drifting {
    fn body(&self, cx: &mut Cx) -> El {
        let (is_still, art) = (cx.reduces_motion(), self.art.clone());
        let left = cx.state(|| Drifting::LENGTH - DriftStart::passed(&art));
        let scale = cx.state(|| Drifting::FARTHEST - (Drifting::FARTHEST - 1.0) * left.peek().max(0.0) / Drifting::LENGTH);
        let on_missing = self.on_missing.clone();
        Artwork { on_missing: Some(Rc::new(move || on_missing())), ..Artwork::new(Some(self.art.clone()), self.size, ArtShape::Plain) }.el()
            .scale(if is_still { 1.0 } else { scale.get() })
            .on_appear(move || {
                let left = left.peek();
                if is_still || left <= 0.0 { return scale.set(Drifting::FARTHEST) }
                with_animation(Animation::linear(left), || scale.set(Drifting::FARTHEST));
            })
    }
    fn same(&self, other: &Self) -> bool { self.art == other.art && self.size == other.size }
}

/// When the artwork that is up began to move.
struct DriftStart { art: Url, began: Instant, seen: Instant }

impl DriftStart {
    fn passed(art: &Url) -> f64 {
        thread_local! { static LAST: RefCell<Option<DriftStart>> = const { RefCell::new(None) }; }
        let now = clock::now();
        LAST.with_borrow_mut(|last| {
            // The same film opened again some time later begins anew.
            if let Some(last) = last.as_mut().filter(|last| last.art == *art && now.saturating_duration_since(last.seen) < Duration::from_secs(60)) {
                last.seen = now;
                return now.saturating_duration_since(last.began).as_secs_f64();
            }
            *last = Some(DriftStart { art: art.clone(), began: now, seen: now });
            0.0
        })
    }
}
