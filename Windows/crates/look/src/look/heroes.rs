//! The large picture at the top of a page, and the line of facts on it.

use std::rc::Rc;

use pplay_logic::look::{Measures, Theme};
use pplay_logic::shell::TitleRef;
use pplay_pictures::{ArtShape, Cut};
use pplay_ui::{Act, Align, Axis, Color, Cx, El, Font, H, Path, Says, Shape, Size, Unit, View, els, fits, hstack, part, point, size, text, vstack, zstack};

use crate::env::LookCx;
use crate::look::{Letters, Medium, named_icon};
use crate::motion::{PageOrigin, TellsPlace};
use crate::pictures::TitlePicture;

/// The large picture at the top of a page, with its shade and the lower edge its theme gives it. Below the bar at the top it is a card between the
/// margins.
///
/// `Hero { on_tap: Some(act), ..Hero::new(title, height, words) }.el()`
#[derive(Clone)]
pub struct Hero {
    pub title: TitleRef,
    /// Off while more may become known of its pictures.
    pub is_decided: bool,
    pub height: f64,
    /// For a card of this width, wherever it is.
    pub card: Option<f64>,
    pub anchor: Unit,
    /// Its picture stays until the artwork is there.
    pub before: Option<PageOrigin>,
    /// For a click on the artwork, where no words or buttons are.
    pub on_tap: Option<Act>,
    /// The artwork is this high and goes over into the page, in themes where it can.
    pub spread: Option<f64>,
    /// At its lower left.
    pub content: El,
}

impl Hero {
    pub fn new(title: TitleRef, height: f64, content: El) -> Hero {
        Hero { title, is_decided: true, height, card: None, anchor: pplay_ui::unit(0.5, 0.2), before: None, on_tap: None, spread: None, content }
    }

    /// The name stands over it.
    fn art(&self, size: Size, shape: ArtShape) -> El {
        TitlePicture::new(self.title.clone(), size).wide().shape(shape).anchor(self.anchor).before(self.before.clone()).without_name().decided(self.is_decided).urgent().el()
    }

    fn tapped(&self, art: El) -> El { match self.on_tap.clone() { Some(act) => art.content_shape(Shape::RECT).on_tap(move || act()), None => art } }

    /// Everything has the card's corners, so nothing has to be cut while the page moves.
    fn as_card(&self, size: Size, theme: &Theme, measures: &Measures) -> El {
        // The picture's corners are parts of a circle. The shades go half a point past them, or bright artwork shines through along the edge.
        let shape = Shape::circular(theme.card_corner());
        let fades = theme.card_fades(measures.has_wide_hero());
        let pictures = zstack(els![self.art(size, ArtShape::Card).tells_place(), fades.iter().enumerate().map(|(number, fade)| shape.clone().inset(-0.5).fill(fade.fill()).id(number)).collect::<Vec<_>>()]);
        let card = zstack(els![self.tapped(pictures), self.content.clone().fg(theme.hero_text)]).align(Align::BOTTOM_LEADING).frame(size.w, self.height);
        let card = match theme.poster_border { Some(border) => card.overlay(shape.border(border.tone, border.width).allows_hit_testing(false)), None => card };
        let card = if theme.hero_is_torn { card.overlay_at(Align::BOTTOM, torn_edge(theme.card_corner()).fill(theme.background).height(7.0).offset(0.0, 0.5).accessibility_hidden(true)) } else { card };
        card.width(measures.page())
    }

    /// The words and buttons are where the card has them. What comes below them lies over the rest of the artwork.
    fn melting(&self, size: Size, theme: &Theme, measures: &Measures) -> El {
        self.content.clone().fg(theme.hero_text).frame_at(size.w, self.height, Align::BOTTOM_LEADING).background_at(Align::TOP, self.tapped(self.art(size, ArtShape::Melting).tells_place())).width(measures.page())
    }
}

impl View for Hero {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures) = (cx.theme(), cx.measures());
        let (size, shape) = hero_art(&measures, self.height, self.card, self.spread, &theme);
        if shape == ArtShape::Melting { self.melting(size, &theme, &measures) } else { self.as_card(size, &theme, &measures) }
    }
}

/// How large the artwork at the top of a page is, and how it is cut.
/// - `card`: how wide it is, for a card wherever it is.
/// - `spread`: how high it is in themes where it goes over into the page.
pub fn hero_art(measures: &Measures, height: f64, card: Option<f64>, spread: Option<f64>, theme: &Theme) -> (Size, ArtShape) {
    let width = card.unwrap_or_else(|| measures.column());
    match spread { Some(spread) if theme.melts_art() => (size(width, spread), ArtShape::Melting), _ => (size(width, height), ArtShape::Card) }
}

/// What the store makes for the page of a title, so that it can be asked for before the page is there.
pub fn title_cut(measures: &Measures, theme: &Theme, scale: f64) -> Cut {
    let ((size, shape), anchor) = (hero_art(measures, measures.title_hero(), None, measures.title_spread(), theme), measures.title_anchor());
    Cut::artwork(size, shape, scale, point(anchor.x, anchor.y), theme)
}

/// Half circles along the lower edge, where a ticket was torn off.
/// - `corner`: where the edge has round ends, it is whole there.
pub fn torn_edge(corner: f64) -> Shape {
    Shape::path(move |area| {
        let (mut path, mut middle) = (Path::new(), area.x + 15.0 + corner);
        let last = area.max_x() + if corner > 0.0 { -corner - 6.0 } else { 10.0 };
        while middle <= last {
            // Only the upper half of each, as the rest would lie outside.
            let (left, right) = ((middle - 6.0).max(area.x), (middle + 6.0).min(area.max_x()));
            if right > left {
                path.move_to(middle - 6.0, area.max_y());
                path.arc(point(middle, area.max_y()), 6.0, 6.0, 180.0, 360.0, true).close();
            }
            middle += 20.0;
        }
        path
    })
}

/// Genre, length and year, or what is known of them, and then what IMDb and Metacritic think. Where there is little room, the last ones stay.
#[derive(Clone, PartialEq)]
pub struct Facts {
    pub facts: Vec<String>,
    /// "8.4"
    pub imdb: Option<String>,
    /// "82"
    pub metacritic: Option<String>,
}

impl View for Facts {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, gap) = (cx.theme(), 15.0, 9.0);
        let line = |first: usize| {
            let shown = &self.facts[first.min(self.facts.len())..];
            let mut all: Vec<El> = vec![];
            for (place, fact) in shown.iter().enumerate() { if place > 0 { all.push(dot().id(("dot", place))) } all.push(text(fact.as_str()).line_limit(1).id(("fact", place))) }
            if let Some(imdb) = &self.imdb { if !shown.is_empty() { all.push(dot().id("dot1")) } all.push(imdb_rating(imdb, size).id("imdb")) }
            if let Some(score) = &self.metacritic { if !shown.is_empty() || self.imdb.is_some() { all.push(dot().id("dot2")) } all.push(metacritic_rating(score).id("metacritic")) }
            hstack(gap, all).id(first)
        };
        let mut ways: Vec<El> = (0..self.facts.len().max(1)).map(line).collect();
        // Very large text in a small window.
        if let Some(score) = &self.metacritic {
            ways.push(vstack(6.0, els![
                hstack(gap, els![
                    self.facts.last().map(|last| text(last.as_str()).line_limit(1)),
                    (!self.facts.is_empty() && self.imdb.is_some()).then(dot),
                    self.imdb.as_ref().map(|imdb| imdb_rating(imdb, size)),
                ]),
                metacritic_rating(score),
            ]).align(H::Leading).id("two"));
        }
        let words: Vec<String> = self.facts.iter().cloned().chain(self.imdb.iter().map(|imdb| format!("IMDb {imdb}"))).chain(self.metacritic.iter().map(|score| format!("Metacritic {score}"))).collect();
        fits(Some(Axis::Across), ways).lettering(size, Medium).fg(theme.hero_muted).says(Says { label: Some(words.join(", ").into()), is_whole: true, ..Says::default() })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// Between two facts on one line.
#[track_caller]
pub fn dot() -> El { Shape::Circle.el().frame(3.0, 3.0).opacity(0.75) }

/// A rating and the site's yellow badge, which looks the same in every theme.
#[track_caller]
fn imdb_rating(value: &str, size: f64) -> El {
    let value: Rc<str> = value.into();
    part(move |cx| {
        let (theme, scale) = (cx.theme(), cx.scaled(1.0));
        let mut font = Font::system(size * scale, 900);
        if let pplay_ui::Face::System { width, .. } = &mut font.face { *width = 75 }
        hstack(7.0 * scale, els![
            text(value.clone()).fg(theme.hero_text),
            text("IMDb").font(font).fg(Color::BLACK).pad_x(5.0 * scale).pad_y(scale).back(Color::rgb(0.961, 0.773, 0.094), Shape::rounded(3.5 * scale)),
        ]).line_limit(1).fixed_size()
    })
}

/// The critics' score and Metacritic's round mark, which looks the same in every theme too.
#[track_caller]
fn metacritic_rating(value: &str) -> El {
    let value: Rc<str> = value.into();
    part(move |cx| {
        let (theme, side) = (cx.theme(), cx.scaled(19.0));
        hstack(side * 6.0 / 19.0, els![text(value.clone()).fg(theme.hero_text), named_icon("mark-metacritic", side, side)]).line_limit(1).fixed_size()
    })
}
