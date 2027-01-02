//! Rows of pictures, and what stands over and on them.

use std::rc::Rc;

use pplay_logic::shell::TitleRef;
use pplay_pictures::{ArtShape, Icon};
use pplay_ui::{Act, Align, Axis, Cx, El, H, Insets, Role, Says, Scroller, Shape, Size, V, View, els, geometry, hstack, lazy_hstack, part, scroll, text, vstack, zstack};

use crate::env::{LookCx, TextSize, Themes};
use crate::look::{Bold, Letters, Medium, Presses, SemiBold, icon};
use crate::motion::{TellsPlace, filled_part};
use crate::pictures::{Artwork, TitlePicture};
use crate::pointer::with_arrows_by;

/// The name of a row or of a part of a page.
///
/// `row_head(tr!("Popular films")).note(…).open(move || places.push(step))`
#[track_caller]
pub fn row_head(words: impl Into<Rc<str>>) -> RowHead { RowHead { text: words.into(), note: None, open: None } }

#[derive(Clone)]
pub struct RowHead {
    text: Rc<str>,
    /// A few quiet words beside it.
    note: Option<Rc<str>>,
    /// Leads to everything in the row.
    open: Option<Act>,
}

impl RowHead {
    pub fn note(self, note: Option<Rc<str>>) -> RowHead { RowHead { note, ..self } }
    pub fn open(self, act: impl Fn() + 'static) -> RowHead { RowHead { open: Some(Rc::new(act)), ..self } }

    fn name(&self, cx: &mut Cx) -> El {
        let (theme, size) = (cx.theme(), cx.measures().row_head());
        hstack(9.0, els![
            text(self.text.clone()).lettering(size, Bold).tracking(-0.01 * size).layout_priority(1.0),
            self.note.clone().map(|note| text(note).lettering(14.0, Medium).fg(theme.muted).line_limit(1)),
        ]).align(V::FirstBaseline)
    }
}

impl View for RowHead {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, name) = (cx.theme(), cx.measures(), self.name(cx));
        let head = match self.open.clone() {
            Some(open) => hstack(5.0, els![name.text_align(H::Leading), icon(Icon::Right, (measures.row_head() * 0.85).round()).fg(theme.muted)]).min_height(44.0)
                // Room for a finger, without moving what is above and below.
                .press_button(move || open()).pad_y(-10.0).accessibility_hint(pplay_base::tr!("Shows all of them")),
            None => name,
        };
        head.pad_x(measures.margin()).says(Says { role: Some(Role::Heading), ..Says::default() })
    }
}

/// Pictures beside each other, from edge to edge. Under a pointer a row stays where two fingers leave it.
#[track_caller]
pub fn strip(cards: Vec<El>) -> El { strip_out(0.0, None, cards) }

/// - `outset`: the empty room at the sides of each picture, which goes out into the margin.
/// - `guess`: how wide each card is, where all are alike. Those that were never seen have their place from the start then.
#[track_caller]
pub fn strip_out(outset: f64, guess: Option<f64>, cards: Vec<El>) -> El { strip_by(None, outset, guess, cards) }

/// One that something else moves too, such as to the film that one is at.
/// - `width`: of each card.
#[track_caller]
pub fn strip_with(scroller: &Scroller, width: f64, cards: Vec<El>) -> El { strip_by(Some(scroller.clone()), 0.0, Some(width), cards) }

#[track_caller]
fn strip_by(scroller: Option<Scroller>, outset: f64, guess: Option<f64>, cards: Vec<El>) -> El {
    part(move |cx| {
        let (theme, measures) = (cx.theme(), cx.measures());
        let row = lazy_hstack(theme.gap, cards.clone()).align(V::Top);
        let row = match guess { Some(width) => row.guess(width), None => row };
        let margin = measures.margin() - outset;
        with_arrows_by(scroll(Axis::Across, row).margins(Insets::new(0.0, margin, 0.0, margin)).no_bar().spills(), 40.0, scroller.clone())
    })
}

/// How far someone is, inside the picture and with a margin, so that a round corner never cuts it.
/// - `done`: from 0 to 1.
/// - `margin`: 10 usually.
#[track_caller]
pub fn progress_line(done: f64, margin: f64) -> El {
    geometry(move |area, cx| {
        let theme = cx.theme();
        zstack(els![Shape::rounded(2.0).fill(theme.rest()), filled_part(done, area.size.w, theme.hero_play)]).align(Align::LEADING)
    }).height(4.0).pad_x(margin).pad_bottom(margin - 1.0).accessibility_hidden(true)
}

/// A film or series in a row or a grid.
#[derive(Clone, PartialEq)]
pub struct PosterView {
    /// `None` for one that is on its way.
    title: Option<TitleRef>,
    size: Option<Size>,
    /// It came out a short while ago.
    is_new: bool,
    /// Below the picture there is room for how far the viewer is. Most posters have their lettering at the foot, so nothing lies on that.
    has_line: bool,
    /// From 0 to 1, or `None` for one that isn't begun.
    part: Option<f64>,
    /// Its picture is wide or square, and is shown whole.
    is_fitted: bool,
}

impl PosterView {
    pub fn new(title: Option<TitleRef>) -> PosterView { PosterView { title, size: None, is_new: false, has_line: false, part: None, is_fitted: false } }
    /// Without it, it is as large as posters are in this window.
    pub fn size(self, size: Size) -> PosterView { PosterView { size: Some(size), ..self } }
    pub fn new_badge(self, is_new: bool) -> PosterView { PosterView { is_new, ..self } }
    /// With a line below it.
    pub fn line(self, part: Option<f64>) -> PosterView { PosterView { has_line: true, part, ..self } }
    pub fn fitted(self, is_fitted: bool) -> PosterView { PosterView { is_fitted, ..self } }
}

impl View for PosterView {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures) = (cx.theme(), cx.measures());
        let size = self.size.unwrap_or_else(|| measures.poster());
        let name: Rc<str> = self.title.as_ref().map_or(" ", |title| title.name.as_str()).into();
        let art = match &self.title { Some(title) => TitlePicture::new(title.clone(), size).fitted(self.is_fitted).el(), None => Artwork::new(None, size, ArtShape::Poster).el() };
        let mut art = art.tells_place();
        if self.is_new { art = art.overlay_at(Align::TOP_LEADING, poster_badge(pplay_base::tr!("New")).text_up_to(TextSize::XX_LARGE)) }
        if self.has_line {
            let line = self.part.map(|part| zstack(els![Shape::rounded(1.5).fill(theme.faint(0.22)), filled_part(part, size.w, theme.progress())]).align(Align::LEADING).frame(size.w, 3.0).accessibility_hidden(true));
            art = art.pad_bottom(7.0).overlay_at(Align::BOTTOM_LEADING, line.unwrap_or_else(pplay_ui::empty));
        }
        let label = if self.is_new { pplay_base::tr!("%@, new", &*name) } else { name.to_string() };
        vstack(7.0, els![
            art,
            theme.names_posters.then(|| text(name.clone()).lettering(13.0, SemiBold).fg(theme.text).line_limit(1).width_at(size.w, H::Leading)),
        ]).align(H::Leading).says(Says { label: Some(label.into()), is_whole: true, ..Says::default() })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// In the upper corner of a poster, because the names in the artwork are mostly at the bottom.
#[track_caller]
pub fn poster_badge(words: impl Into<Rc<str>>) -> El {
    let words: Rc<str> = words.into();
    part(move |cx| {
        let theme = cx.theme();
        text(words.clone()).lettering(12.0, Bold).fg(theme.on_accent).line_limit(1).minimum_scale_factor(0.7).pad_x(7.0).pad_y(3.0).back(theme.accent, Shape::rounded(theme.small_corner.min(6.0))).padding(6.0)
    })
}
