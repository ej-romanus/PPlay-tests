//! The picture of a film, a series or an episode, wherever there is one.

use std::rc::Rc;

use pplay_logic::pictures::WantedStill;
use pplay_logic::shell::TitleRef;
use pplay_pictures::{ArtShape, Drawing, EpisodeStills, PictureKind, TitlePictures, TitleWay, WantedPicture};
use pplay_ui::{Cx, El, Size, Unit, View};

use crate::motion::PageOrigin;
use crate::pictures::{Artwork, searched_picture};

/// The picture of a film or series, wherever there is one. When there is none, one is drawn.
///
/// `TitlePicture::new(title, size).wide().shape(ArtShape::Card).before(origin).el()`
#[derive(Clone, PartialEq)]
pub struct TitlePicture {
    pub title: TitleRef,
    pub kind: PictureKind,
    pub size: Size,
    pub shape: ArtShape,
    pub anchor: Unit,
    /// Shows its picture while this one isn't there yet.
    pub before: Option<PageOrigin>,
    /// The number of an episode that has no picture of its own.
    pub number: Option<String>,
    /// Off where the name stands over the picture or beside it.
    pub writes_name: bool,
    /// More may become known of the title in a moment.
    pub is_decided: bool,
    pub is_urgent: bool,
    /// Its own poster has another shape than posters have. One that was found elsewhere hasn't.
    pub is_fitted: bool,
}

impl TitlePicture {
    /// A poster.
    pub fn new(title: TitleRef, size: Size) -> TitlePicture {
        TitlePicture { title, kind: PictureKind::Poster, size, shape: ArtShape::Poster, anchor: Unit::CENTER, before: None, number: None, writes_name: true, is_decided: true, is_urgent: false, is_fitted: false }
    }
    /// The wide artwork. A poster stands in for it, but never the other way round.
    pub fn wide(self) -> Self { TitlePicture { kind: PictureKind::Wide, ..self } }
    pub fn shape(self, shape: ArtShape) -> Self { TitlePicture { shape, ..self } }
    pub fn anchor(self, anchor: Unit) -> Self { TitlePicture { anchor, ..self } }
    pub fn before(self, before: Option<PageOrigin>) -> Self { TitlePicture { before, ..self } }
    pub fn number(self, number: Option<String>) -> Self { TitlePicture { number, ..self } }
    pub fn without_name(self) -> Self { TitlePicture { writes_name: false, ..self } }
    pub fn writes_name(self, writes_name: bool) -> Self { TitlePicture { writes_name, ..self } }
    pub fn decided(self, is_decided: bool) -> Self { TitlePicture { is_decided, ..self } }
    pub fn urgent(self) -> Self { TitlePicture { is_urgent: true, ..self } }
    pub fn fitted(self, is_fitted: bool) -> Self { TitlePicture { is_fitted, ..self } }
}

impl View for TitlePicture {
    fn body(&self, _: &mut Cx) -> El {
        let me = self.clone();
        searched_picture(TitlePictures::shared(), WantedPicture::new(&self.title, self.kind).decided(self.is_decided), move |search, on_missing| {
            // The list takes a while, so the drawn one doesn't wait for its answer.
            let is_between = search.is_asking() && search.left.first() != Some(&TitleWay::Listed);
            Artwork {
                address: search.address.clone(), size: me.size, shape: me.shape, anchor: me.anchor, before: me.before.clone(),
                drawing: (!is_between && me.is_decided).then(|| Drawing::new(&me.title).with(me.writes_name, me.number.clone())), has_more: !search.left.is_empty(),
                number: me.number.as_deref().map(Rc::from), is_urgent: me.is_urgent, whole_over: (me.is_fitted && search.address == me.title.poster).then(|| me.title.name.as_str().into()), on_missing: Some(on_missing),
            }.el()
        })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// An episode's own picture, or the title's with the episode's number on it.
#[derive(Clone)]
pub struct EpisodePicture {
    pub wanted: WantedStill,
    pub title: TitleRef,
    pub size: Size,
    pub shape: ArtShape,
    /// The episode's number, where it is to be shown on a picture that isn't its own.
    pub number: Option<String>,
    /// Off where the name stands beside it.
    pub writes_name: bool,
}

impl View for EpisodePicture {
    fn body(&self, _: &mut Cx) -> El {
        let me = self.clone();
        searched_picture(EpisodeStills::shared(), self.wanted.clone(), move |search, on_missing| {
            if search.is_over() { return TitlePicture::new(me.title.clone(), me.size).wide().shape(me.shape).number(me.number.clone()).writes_name(me.writes_name).el() }
            Artwork {
                drawing: (!search.is_asking()).then(|| Drawing::new(&me.title).with(me.writes_name, me.number.clone())), has_more: !search.left.is_empty(), on_missing: Some(on_missing),
                ..Artwork::new(search.address.clone(), me.size, me.shape)
            }.el()
        })
    }
    fn same(&self, other: &Self) -> bool {
        self.wanted == other.wanted && self.title == other.title && self.size == other.size && self.shape == other.shape && self.number == other.number && self.writes_name == other.writes_name
    }
}
