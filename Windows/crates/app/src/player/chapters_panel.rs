//! The film's chapters, to go to one.

use std::collections::BTreeSet;

use pplay_logic::player::controls::{PlayerLayout, TimelinePlace};
use pplay_logic::player::preview::FilmPictures;
use pplay_logic::player::skips::SkipPart;
use pplay_logic::player::{Chapter, Clock};

use crate::player::{PanelShell, PlayerState, preview_picture};
use crate::prelude::*;

pub struct ChaptersPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl ChaptersPanel {
    /// A torrent or a channel has no pictures to give, and a film can turn out to have none.
    fn has_pictures(&self) -> bool {
        let previews = &self.state.companion.previews;
        self.state.model.item.with(FilmPictures::has) && !(previews.is_off() && previews.count() == 0)
    }

    /// Chapters often begin in the dark, so this looks a little further on.
    fn picture_of(chapter: &Chapter) -> i64 { (chapter.start + 4.0_f64.min(((chapter.end - chapter.start) / 2.0).max(0.0))) as i64 }

    /// One without a name says what it is, if the skip times know it.
    pub fn name(chapter: &Chapter, place: usize, parts: &[SkipPart]) -> String {
        if !chapter.title.is_empty() { return chapter.title.clone() }
        let part = parts.iter().find(|part| (part.start - chapter.start).abs() < 3.0 && (part.end - chapter.end).abs() < 6.0);
        part.map_or_else(|| tr!("Chapter %@", place + 1), |part| part.kind.name())
    }

    fn line(&self, place: usize, chapter: &Chapter, is_now: bool, has_pictures: bool, high: f64) -> El {
        let (state, start, second) = (self.state.clone(), chapter.start, ChaptersPanel::picture_of(chapter));
        let name = self.state.companion.skipper.parts.with(|parts| ChaptersPanel::name(chapter, place, parts));
        let (previews, shape) = (self.state.companion.previews.clone(), self.state.model.shape.get());
        part(move |cx| {
            let (theme, state) = (cx.theme(), state.clone());
            let words = text(name.clone()).lettering(16.0, if is_now { Bold } else { Medium }).fg(if is_now { theme.ink } else { theme.text }).text_align(H::Leading).fill_width(H::Leading);
            let time = text(Clock::text(start)).lettering(15.0, Medium).monospaced_digit().fg(theme.muted);
            hstack(14.0, els![
                if has_pictures {
                    group(els![
                        preview_picture(previews.picture(second), 112.0, if is_now { 2.0 } else { 0.0 }, shape),
                        vstack(2.0, els![words, time]).align(H::Leading),
                    ])
                } else {
                    group(els![time.flex(Flexible { min_w: Some(62.0), align: Align::LEADING, ..flexible() }), words])
                },
                is_now.then(|| icon(Icon::Play, 19.0).fg(theme.ink)),
            ]).pad_y(if has_pictures { 6.0 } else { 4.0 }).min_height(high).content_shape(Shape::RECT).press_button(move || { state.model.seek(start); state.close_panel() })
                .says(Says {
                    label: Some(name.clone().into()), value: Some(TimelinePlace::spoken(start).into()), role: Some(Role::Button), is_selected: is_now.then_some(true), is_whole: true, ..Says::default()
                })
        })
    }
}

impl View for ChaptersPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (model, scroller) = (&self.state.model, cx.keep(Scroller::default));
        // Looked up once, or the list would be made anew several times a second.
        let now = cx.keep(|| { let time = model.time.peek(); model.chapters.peek_with(|all| all.iter().rposition(|chapter| chapter.start <= time)) });
        // The lines that can be seen.
        let seen = cx.state(BTreeSet::<usize>::new);
        let (chapters, has_pictures) = (model.chapters.get(), self.has_pictures());
        let high = if has_pictures { 76.0 } else { 48.0 };
        let lines = chapters.iter().enumerate().map(|(place, chapter)| {
            self.line(place, chapter, *now == Some(place), has_pictures, high)
                .on_appear(move || seen.update(|seen| { seen.insert(place); })).on_disappear(move || seen.update(|seen| { seen.remove(&place); })).id(place)
        }).collect();
        let (goes, place, wants, leaves) = (scroller.clone(), *now, self.state.clone(), self.state.clone());
        PanelShell::new(tr!("Chapters"), &self.state, self.layout).whole(true).el(els![
            scroll(Axis::Down, lazy_vstack(0.0, lines)).scroller(&scroller).el().flex(Flexible { max_h: Some(chapters.len() as f64 * high), ..flexible() })
                .task(move || {
                    let goes = goes.clone();
                    async move { pplay_base::exec::yield_now().await; if let Some(place) = place { goes.to_element(place, Unit::CENTER, None) } }
                }),
        // Not for every line that flies past.
        ]).task_id(seen.get(), move || {
            let state = wants.clone();
            async move {
                if !has_pictures { return }
                millis(150).await;
                let pictures = state.model.chapters.peek_with(|chapters| seen.peek().iter().filter_map(|place| chapters.get(*place).map(ChaptersPanel::picture_of)).collect::<Vec<_>>());
                state.companion.previews.want(pictures);
            }
        }).on_disappear(move || leaves.companion.previews.want(Vec::new()))
    }
}
