//! Three outlined posters in a fan, for a page that has nothing to show yet.

use pplay_base::net::Url;
use pplay_pictures::{ArtShape, Icon};
use pplay_ui::{Animation, Cx, El, Line, Size, Unit, View, els, size, with_animation, zstack, Shape};

use crate::env::{LookCx, TextSize, Themes};
use crate::look::icon;
use crate::pictures::{Artwork, PosterShapes};

/// It opens once, a click shuffles it, and otherwise it stands still.
#[derive(Clone, PartialEq)]
pub struct EmptyScene { pub icon: Icon, /// Seen faintly in the outlines.
    pub posters: Vec<Url> }

impl EmptyScene { pub fn new(icon: Icon, posters: Vec<Url>) -> EmptyScene { EmptyScene { icon, posters } } }

impl View for EmptyScene {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, is_still) = (cx.theme(), cx.measures(), cx.reduces_motion());
        // Which poster lies in the middle, and which on its left and on its right.
        let (order, is_open) = (cx.state(|| [0usize, 1, 2]), cx.state(|| false));
        let part = if measures.window.h < 600.0 { 0.7_f64 } else { 1.0 };
        let card = size((84.0 * part).round(), (126.0 * part).round());
        let fan = (0..3usize).map(|poster| {
            let place = order.get().iter().position(|one| *one == poster).unwrap_or(0);
            let side = if is_open.get() || is_still { [0.0, -1.0, 1.0][place] } else { 0.0 };
            self.poster(poster, card, &theme).rotation_at(8.0 * side, Unit::BOTTOM).offset(18.0 * part * side, 0.0).id(poster).z_index(if place == 0 { 1.0 } else { 0.0 })
        }).collect::<Vec<_>>();
        zstack(els![fan, icon(self.icon, 34.0 * part).fg(theme.ink).z_index(2.0)]).frame(card.w + 80.0 * part, card.h + 16.0 * part).text_up_to(TextSize::LARGE).content_shape(Shape::RECT)
            .on_tap(move || with_animation((!is_still).then_some(Animation::ease_in_out(0.3)), || order.update(|order| order.rotate_left(1))))
            .on_appear(move || with_animation(Animation::spring(0.4, 0.2).delay(0.15), || is_open.set(true))).accessibility_hidden(true)
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

impl EmptyScene {
    fn poster(&self, place: usize, size: Size, theme: &pplay_logic::look::Theme) -> El {
        let shape = theme.poster_shape();
        zstack(els![
            shape.clone().fill(theme.background),
            self.posters.get(place).map(|poster| Artwork::new(Some(poster.clone()), size, ArtShape::Poster).el().opacity(0.3)),
            shape.stroke(theme.muted.opacity(0.6), Line::new(2.0)),
        ]).frame_size(size)
    }
}
