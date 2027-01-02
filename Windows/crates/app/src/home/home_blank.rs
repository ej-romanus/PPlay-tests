//! Shapes in real sizes for what isn't there yet, so that nothing moves when it arrives.

use crate::prelude::*;

/// Pictures that are on their way.
#[track_caller]
pub fn blank_strip(size: Size, is_still: bool) -> El {
    part(move |cx| {
        let (theme, measures) = (cx.theme(), cx.measures());
        let count = (measures.page() / (size.w + theme.gap)) as usize + 1;
        strip((0..count).map(|place| if is_still { Artwork::new(None, size, ArtShape::Still).el() } else { PosterView::new(None).size(size).el() }.breathes(place).id(place)).collect())
            .allows_hit_testing(false).accessibility_hidden(true)
    })
}

/// A whole row that is on its way. Nobody knows its name yet, or whether it will be there.
#[track_caller]
pub fn blank_section(size: Size, is_still: bool) -> El {
    part(move |cx| {
        let (theme, measures) = (cx.theme(), cx.measures());
        // As `home_section` has it, so that the pictures come in exactly where these are.
        vstack(11.0, els![
            Shape::rounded(5.0).fill(theme.surface).frame(150.0, 15.0).height((measures.row_head() * 1.26).round()).breathes(0).pad_x(measures.margin()),
            blank_strip(size, is_still),
        ]).align(H::Leading).accessibility_hidden(true)
    })
}

/// The top of Home on the very first launch.
#[track_caller]
pub fn blank_hero(height: f64) -> El {
    part(move |cx| {
        let (theme, measures) = (cx.theme(), cx.measures());
        // On the card, which has the colour of a surface itself.
        let shape = { let theme = theme.clone(); move |width: f64, height: f64, corner: f64| Shape::rounded(corner.min(height / 2.0)).fill(theme.faint(0.1)).frame(width, height) };
        // The Mac's window always has its bar at the top, so this card is never an upright one.
        let words = vstack(14.0, els![shape(250.0, 46.0, theme.small_corner), shape(230.0, 16.0, theme.small_corner), shape(206.0, 46.0, theme.corner * 2.0)])
            .align(H::Leading).flex(Flexible { max_w: Some(440.0), align: Align::LEADING, ..flexible() }).padding(measures.home_inset()).breathes(0);
        zstack(els![Shape::rounded(theme.card_corner()).fill(theme.surface), words]).align(Align::BOTTOM_LEADING)
            .frame(measures.home_card(), height).width(measures.page()).says(Says { label: Some(tr!("Loading").into()), is_whole: true, ..Says::default() })
    })
}
