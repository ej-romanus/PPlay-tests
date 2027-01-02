//! The genres of a list, each over a picture of a title that is known already.

use crate::prelude::*;
use pplay_logic::look::Stop;
use pplay_logic::search::{GenreGrid as Genres, GenrePicture};
use std::sync::Arc;

/// The genres of a list, each over a picture of a title that is known already.
pub struct GenreGrid { pub genres: Vec<Choice>, pub posters: Arc<Vec<Poster>> }

impl View for GenreGrid {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, theme, measures, is_large) = (Core::shared(), cx.theme(), cx.measures(), cx.text_size().is_accessibility());
        let (grid, size) = (cx.keep(Genres::default), Genres::tile(&measures, &theme, is_large));
        let tiles = for_each(self.genres.iter(), |genre| genre.id.clone(), |genre| GenreTile { genre: genre.clone(), picture: grid.picture(&genre.name), size }.el());
        let posters = self.posters.clone();
        lazy_vgrid(Columns::Fixed(vec![size.w; Genres::columns(measures.kind(), is_large)].into()), theme.gap, theme.gap, tiles).align(H::Leading).in_margins()
            .on_change_initial((self.genres.clone(), Genres::titles(core)), move |_, (genres, _)| grid.look(genres, &posters, core))
    }
}

#[derive(PartialEq)]
struct GenreTile { genre: Choice, picture: Option<GenrePicture>, size: Size }

impl View for GenreTile {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, picture, name) = (cx.theme(), self.size, self.picture.as_ref(), tr_known(&self.genre.name));
        let anchor = if picture.is_some_and(|picture| picture.is_wide) { unit(0.78, 0.5) } else { unit(0.5, 0.3) };
        let choice = self.genre.id.clone();
        zstack(els![
            Artwork { anchor, ..Artwork::new(picture.map(|picture| picture.address.clone()), size, ArtShape::Still) },
            // It has the picture's own corners, so nothing has to be cut.
            picture.is_some().then(|| Shape::rounded(theme.still_corner).fill(Fade::fill_of(&[Stop { tone: Tone::BLACK.opacity(0.05), at: 0.2 }, Stop { tone: Tone::BLACK.opacity(0.78), at: 1.0 }], false))),
            text(name.as_str()).lettering(17.0, Bold).line_limit(2).minimum_scale_factor(0.7).text_align(H::Leading).fg(if picture.is_none() { theme.text } else { Tone::WHITE })
                .pad_leading(13.0).pad_trailing(10.0).pad_bottom(11.0),
        ]).align(Align::BOTTOM_LEADING).frame(size.w, size.h)
            .lift_button(move || Places::shared().push(PageStep::Discover { choice: Some(choice.clone()) })).says(Says { label: Some(name.into()), is_whole: true, ..Says::default() })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}
