//! What is before and after the place on the timeline, with the chapter it is in.

use pplay_draw::Picture;
use pplay_logic::player::controls::PlayerLayout;
use pplay_logic::player::preview::{FilmStrip as Strip, PreviewPicture, Previews};
use pplay_logic::player::{Clock, PlayerModel};

use crate::prelude::*;

pub struct FilmStrip { pub previews: Rc<Previews>, pub model: Rc<PlayerModel>, pub layout: PlayerLayout }

impl View for FilmStrip {
    fn body(&self, cx: &mut Cx) -> El {
        let (layout, previews) = (self.layout, &self.previews);
        let Some(scrub) = previews.scrub().filter(|scrub| scrub.is_fine() && !previews.is_off()) else { return empty() };
        let (theme, shape) = (cx.theme(), self.model.shape.get());
        let chapter = self.model.chapters.with(|all| Strip::chapter(scrub.to(), all).map(|(title, number)| (title.to_owned(), number))).map(|(title, number)| {
            let size = if layout.is_big() { 17.0 } else { 15.0 };
            hstack(10.0, els![(!title.is_empty()).then(|| text(title).lettering(size, Bold)), text(number).lettering(size, Medium).layout_priority(1.0)]).line_limit(1)
                .fg(Tone::WHITE).pad_x(16.0).pad_y(7.0).back(Tone::BLACK.opacity(0.7), Shape::rounded(18.0)).pad_x(layout.side())
        });
        let pictures = for_each(Strip::places(&scrub), |place| *place, |place| {
            let is_middle = Strip::is_middle(place, &scrub);
            preview_picture(previews.picture(place), Strip::width(&layout, is_middle), Strip::border(is_middle), shape)
                .overlay_at(Align::BOTTOM, text(Clock::text(place as f64)).lettering(if is_middle { 16.0 } else { 13.0 }, Bold).monospaced_digit().fg(Tone::WHITE)
                    .pad_x(8.0).pad_y(2.0).back(Tone::BLACK.opacity(0.76), Shape::rounded(theme.small_corner)).pad_bottom(if is_middle { 9.0 } else { 6.0 }))
                .opacity(if Strip::is_there(place, &scrub) { 1.0 } else { 0.0 })
        });
        vstack(if layout.is_big() { 16.0 } else { 11.0 }, els![
            chapter,
            hstack(if layout.is_big() { 12.0 } else { 8.0 }, pictures).animation(Motion::quick(cx.reduces_motion()), scrub.to()),
        ]).width(layout.size.w).pad_bottom(Strip::bottom(&layout)).fill_height(Align::BOTTOM).allows_hit_testing(false).accessibility_hidden(true)
    }
}

/// One small picture. It is dark until there is one.
/// - `shape`: how wide the film is for its height, so that nobody at the edge of a scene is missing. In a list all have the same.
#[track_caller]
pub fn preview_picture(picture: Option<Picture>, width: f64, border: f64, shape: f64) -> El {
    part(move |cx| {
        let frame = Shape::rounded(cx.theme().still_corner);
        color(Tone::BLACK.opacity(0.7)).overlay(zstack(picture.clone().map(|picture| image(picture, 1.0).scaled_to_fill()).into_iter().collect()))
            .frame(width, PreviewPicture::height(width, shape)).clip_shape(frame.clone())
            .when(border > 0.0, |el| el.overlay(frame.border(Tone::WHITE, border)))
    })
}
