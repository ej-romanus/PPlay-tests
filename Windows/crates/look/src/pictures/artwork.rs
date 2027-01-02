//! A poster, a still or the picture behind a title.

use std::cell::RefCell;
use std::rc::Rc;

use pplay_base::exec::millis;
use pplay_base::net::Url;
use pplay_logic::look::Theme;
use pplay_pictures::{ArtShape, Cut, Drawing, Haste, Pictures, ShownPicture, notched};
use pplay_ui::{Act, Animation, Cx, El, Line, Picture, Shape, Size, Transition, Unit, View, els, empty, flexible, Flexible, image, point, text, vstack, with_animation, zstack};

use crate::env::{LookCx, TextSize, Themes};
use crate::look::{Letters, SemiBold};
use crate::motion::{Motion, PageOrigin};
use crate::pictures::{drawn_art, episode_number, melt_shade};

/// A poster, a still or the picture behind a title, finished before it is on screen. Its size is known from the start, so nothing moves when it
/// arrives.
///
/// `Artwork::new(address, size, ArtShape::Poster).el()`, or with more: `Artwork { is_urgent: true, ..Artwork::new(…) }.el()`
#[derive(Clone)]
pub struct Artwork {
    pub address: Option<Url>,
    pub size: Size,
    pub shape: ArtShape,
    /// The part that stays when the picture has another shape.
    pub anchor: Unit,
    /// Shows its picture while this one isn't there yet.
    pub before: Option<PageOrigin>,
    /// Stands in for a picture that isn't anywhere. Without it there is only a shape in one colour.
    pub drawing: Option<Drawing>,
    /// Another address can follow, so what stands in waits.
    pub has_more: bool,
    /// The picture is of the whole title, and this is the number of its episode.
    pub number: Option<Rc<str>>,
    /// One of the few that the page is about, so its turn comes before what else is on the page.
    pub is_urgent: bool,
    /// The picture is no poster, such as a channel's logo. All of it is shown inside of a poster's shape, with this name below it.
    pub whole_over: Option<Rc<str>>,
    /// There is a connection, but no picture at the address.
    pub on_missing: Option<Act>,
}

type Key = (Option<Url>, Cut);

/// What the work for a picture depends on.
#[derive(Clone, PartialEq)]
struct Attempt { key: Key, again: bool, /** The store let go of it before this one could keep it. */ is_missing: bool }

impl Artwork {
    pub fn new(address: Option<Url>, size: Size, shape: ArtShape) -> Artwork {
        Artwork { address, size, shape, anchor: Unit::CENTER, before: None, drawing: None, has_more: false, number: None, is_urgent: false, whole_over: None, on_missing: None }
    }

    fn cut(&self, scale: f64, theme: &Theme) -> Cut { Cut::artwork(self.size, self.shape, scale, point(self.anchor.x, self.anchor.y), theme) }

    fn outline(&self, cut: &Cut) -> Shape { if self.shape == ArtShape::Plain { Shape::RECT } else if cut.notch > 0.0 { bitten(cut.notch) } else { Shape::rounded(cut.corner) } }

    /// The same shape in one colour. Its edge is a larger shape behind it, because many of these can move at once, and cutting costs time.
    fn blank(&self, cut: &Cut, theme: &Theme) -> El {
        let outline = self.outline(cut);
        match cut.border {
            Some(border) => zstack(els![outline.clone().fill(border.tone), outline.fill(theme.surface).padding(border.width)]),
            None => outline.fill(theme.surface),
        }
    }

    /// Half of it falls outside, and is cut off.
    fn line(&self, cut: &Cut) -> El { match cut.border { Some(border) => self.outline(cut).stroke(border.tone, Line::new(border.width * 2.0)), None => empty() } }

    fn whole(&self, picture: Picture, name: &Rc<str>, cut: &Cut, theme: &Theme, scale: f64) -> El {
        vstack(6.0, els![
            image(picture, scale).flex(Flexible { max_h: Some(f64::INFINITY), ..flexible() }),
            // Other themes have it below every poster.
            (!theme.names_posters).then(|| text(name.clone()).lettering(13.0, SemiBold).fg(theme.text).line_limit(1).text_up_to(TextSize::XX_LARGE)),
        ]).padding(Cut::ROOM).frame_size(self.size).background(self.blank(cut, theme)).overlay(self.line(cut)).clip_shape(self.outline(cut))
    }
}

impl View for Artwork {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, scale, is_offline) = (cx.theme(), cx.display_scale(), cx.is_offline());
        let (made, shown) = (cx.state(|| None::<(Key, Picture)>), cx.keep(|| RefCell::new(ShownPicture::default())));
        // `offline`: it didn't come because there was no connection.
        let (failed, offline) = (cx.state(|| false), cx.state(|| false));

        let cut = self.cut(scale, &theme);
        // What the store makes.
        let wanted = if self.whole_over.is_some() { Cut::inside_of_poster(self.size, scale, &theme) } else { cut };
        let key: Key = (self.address.clone(), wanted);
        let exact = made.with(|made| made.as_ref().filter(|made| made.0 == key).map(|made| made.1.clone()))
            .or_else(|| Pictures::shared().ready(self.address.as_ref(), &wanted)).or_else(|| shown.borrow().picture(self.address.as_ref(), &wanted));
        // While a window changes its size, the last one stays until the right one is there.
        let old = if self.shape.keeps_the_last() { made.with(|made| made.as_ref().filter(|made| made.0.0 == self.address).map(|made| made.1.clone())) } else { None };

        // While the picture isn't there, or when there is none.
        let unfinished = |failed: bool, offline: bool| match (&self.drawing, &self.before) {
            (Some(drawing), _) if self.address.is_none() || failed && (!self.has_more || offline) => drawn_art(drawing, self.size).overlay(self.line(&cut)).clip_shape(self.outline(&cut)),
            (_, Some(before)) if !failed => before.art_filling(self.size, cut.corner, self.anchor),
            _ => self.blank(&cut, &theme),
        };

        let is_exact = exact.is_some();
        let inside = match (&exact, &self.whole_over) {
            (Some(picture), Some(name)) => self.whole(picture.clone(), name, &cut, &theme, scale).z_index(1.0).id(1),
            _ => match exact.clone().or(old.clone()) {
                Some(picture) => {
                    let picture = image(picture, scale).scaled_to_fill().rounded(cut.corners()).frame_size(self.size);
                    match &self.number {
                        Some(number) => zstack(els![picture, Shape::rounded(cut.corner).fill(pplay_ui::Color::BLACK.opacity(0.5)), episode_number(number.clone(), self.size)]),
                        None => picture,
                    }.z_index(1.0).id(2)
                }
                None if self.shape == ArtShape::Melting => unfinished(failed.get(), offline.get()).mask(melt_shade()).id(3),
                // It stays whole below the picture that comes in, and goes once nothing of it can be seen. If both were half there, the page would
                // shine through.
                None => unfinished(failed.get(), offline.get()).transition(Transition::apart(Transition::Identity, Transition::Opacity.timed(Animation::linear(0.01).delay(0.18)))).id(4),
            },
        };

        let attempt = Attempt { key: key.clone(), again: offline.get() && !is_offline, is_missing: !is_exact };
        let (has_old, on_missing, haste) = (old.is_some(), self.on_missing.clone(), if self.is_urgent { Haste::VeryHigh } else { Haste::Normal });
        zstack(els![inside]).frame_size(self.size).accessibility_hidden(true).task_id(attempt, move || {
            let (key, exact, shown, on_missing) = (key.clone(), exact.clone(), shown.clone(), on_missing.clone());
            async move {
                let Some(address) = key.0.clone() else { return };
                if let Some(exact) = exact { return shown.borrow_mut().keep(exact, &address, key.1) }
                if has_old { millis(200).await }
                failed.set(false);
                let picture = Pictures::shared().picture(&address, key.1, haste).await;
                let is_missing = picture.is_none();
                with_animation(Motion::FADE, || {
                    match picture { Some(picture) => made.set(Some((key, picture))), None => failed.set(true) }
                    offline.set(is_missing && is_offline);
                });
                if is_missing && !is_offline && let Some(tell) = &on_missing { tell() }
            }
        })
    }

    fn same(&self, other: &Self) -> bool {
        self.address == other.address && self.size == other.size && self.shape == other.shape && self.anchor == other.anchor && self.before == other.before && self.drawing == other.drawing
            && self.has_more == other.has_more && self.number == other.number && self.is_urgent == other.is_urgent && self.whole_over == other.whole_over
    }
}

/// A box with a round bite out of each corner, like a ticket. Each size of bite is made once, so that it can be compared.
pub fn bitten(notch: f64) -> Shape {
    thread_local! { static KNOWN: RefCell<Vec<(f64, Shape)>> = const { RefCell::new(Vec::new()) }; }
    KNOWN.with_borrow_mut(|known| {
        if let Some(one) = known.iter().find(|one| one.0 == notch) { return one.1.clone() }
        let shape = Shape::path(move |area| notched(area, notch));
        known.push((notch, shape.clone()));
        shape
    })
}

pub trait PosterShapes {
    /// A poster's outline.
    fn poster_shape(&self) -> Shape;
}
impl PosterShapes for Theme { fn poster_shape(&self) -> Shape { if self.notch > 0.0 { bitten(self.notch) } else { Shape::rounded(self.poster_corner) } } }
