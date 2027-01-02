//! Where a card's picture is in the window, and what a page grows out of.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pplay_base::net::Url;
use pplay_logic::core::{Poster, PosterShape};
use pplay_logic::look::{Look, Measures, MeasuresKind, Tone};
use pplay_logic::shell::TitleRef;
use pplay_pictures::Pictures;
use pplay_ui::{Act, Align, Cx, El, EnvKey, Placed, Rect, Shape, Size, Unit, View, els, part, zstack};

use crate::env::LookCx;
use crate::look::{PlainPress, PosterView};
use crate::motion::{Glances, Previews, Showcase};
use crate::pictures::TitlePicture;

/// Where a card's picture is in the window. It is only looked up when someone asks, so a page that scrolls does nothing for it.
#[derive(Clone, Default)]
pub struct CardPlace(/** The views that tell this place, the newest last. While a bar changes its shape there can be more than one. */ Rc<RefCell<Vec<(u64, Placed)>>>);

impl PartialEq for CardPlace { fn eq(&self, other: &Self) -> bool { Rc::ptr_eq(&self.0, &other.0) } }

impl CardPlace {
    /// `None` for a picture that isn't there or has no size yet.
    pub fn area(&self) -> Option<Rect> { self.0.borrow().iter().rev().filter_map(|one| one.1.global()).find(|area| area.w > 1.0 && area.h > 1.0) }
    fn add(&self, id: u64, place: &Placed) { self.remove(id); self.0.borrow_mut().push((id, place.clone())) }
    fn remove(&self, id: u64) { self.0.borrow_mut().retain(|one| one.0 != id) }
}

/// The place of the card around this. Its picture says where it is.
pub static CARD_PLACE: EnvKey<Option<CardPlace>> = EnvKey::new(|| None);
/// The same for the menu around the card, which is outside of it.
pub static MENU_PLACE: EnvKey<Option<CardPlace>> = EnvKey::new(|| None);

pub trait TellsPlace {
    /// Put this on a card's picture, so that its page can grow out of it.
    fn tells_place(self) -> El;
}

impl TellsPlace for El {
    #[track_caller]
    fn tells_place(self) -> El {
        thread_local! { static NEXT: Cell<u64> = const { Cell::new(0) }; }
        part(move |cx| {
            let (card, menu) = (cx.env(&CARD_PLACE), cx.env(&MENU_PLACE));
            let (place, id) = (cx.place(), *cx.keep(|| NEXT.replace(NEXT.get() + 1)));
            if card.is_none() && menu.is_none() { return self.clone() }
            let all: Vec<CardPlace> = [&*card, &*menu].into_iter().flatten().cloned().collect();
            let (gone, here) = (all.clone(), place.clone());
            self.clone().placed(&place).on_appear(move || all.iter().for_each(|one| one.add(id, &here))).on_disappear(move || gone.iter().for_each(|one| one.remove(id)))
        })
    }
}

/// What a page grew out of, and goes back into.
#[derive(Clone)]
pub struct PageOrigin {
    /// Where the picture was, in the window.
    pub area: Rect,
    /// The same picture once more, of the same size.
    pub art: El,
    pub corner: f64,
    /// Its colour is the page's.
    pub poster: Option<Url>,
    /// Of whom it is, where that is known.
    pub title: Option<TitleRef>,
    /// The picture is as wide as a film's, so it can stand at the top of any page until the page has its own.
    pub is_still: bool,
    /// The page's colour from the first moment.
    pub tint: Option<Tone>,
}

/// The same picture at the same place.
impl PartialEq for PageOrigin {
    fn eq(&self, other: &Self) -> bool {
        self.area == other.area && self.corner == other.corner && self.poster == other.poster && self.title == other.title && self.is_still == other.is_still && self.tint == other.tint
    }
}

impl PageOrigin {
    /// Whether the picture can stand at the top of the page. A poster would be cut to pieces there on wide artwork.
    pub fn stands_in(&self, measures: &Measures) -> bool { self.is_still || measures.kind() == MeasuresKind::Phone && !measures.has_wide_hero() }

    /// The picture as large as another place needs it, exactly as the page cuts its own, so that nothing moves when that takes over.
    /// - `corner`: of that place.
    /// - `anchor`: the part that stays, `Measures::title_anchor` on a title's page.
    #[track_caller]
    pub fn art_filling(&self, size: Size, corner: f64, anchor: Unit) -> El {
        let scale = (size.w / self.area.w).max(size.h / self.area.h);
        let away = ((size.w - self.area.w * scale) * anchor.x, (size.h - self.area.h * scale) * anchor.y);
        let picture = self.art.clone().frame(self.area.w, self.area.h);
        zstack(els![
            // A little larger, for where the one over it has its own round corners.
            picture.clone().scale(1.04),
            // Without the line that posters have in some themes.
            picture.clip_shape(Shape::RECT.inset(if self.is_still { 0.0 } else { 2.0 })),
        ]).align(Align::TOP_LEADING).scale_at(scale, Unit::TOP_LEADING).offset(away.0, away.1).frame_at(size.w, size.h, Align::TOP_LEADING).clip_shape(Shape::rounded(corner))
    }

    /// The title's colour, or as long as nobody knows that, the one of the page it is opened from.
    pub fn tint_of(poster: Option<&Url>, look: &Look) -> Option<Tone> {
        if Pictures::shared().is_tinted(poster) { Pictures::shared().known_tint(poster) } else { look.tint.peek() }
    }
}

/// Opens the page of a title out of something: Swift's `@Environment(\.openTitle)`. The app sets it for each place.
#[derive(Clone)]
pub struct OpenTitle(Rc<dyn Fn(TitleRef, Option<PageOrigin>)>);
impl PartialEq for OpenTitle { fn eq(&self, other: &Self) -> bool { Rc::ptr_eq(&self.0, &other.0) } }

impl OpenTitle {
    pub fn new(open: impl Fn(TitleRef, Option<PageOrigin>) + 'static) -> OpenTitle { OpenTitle(Rc::new(open)) }
    /// - `origin`: what it grows out of. Without one it is simply there.
    pub fn open(&self, title: TitleRef, origin: Option<PageOrigin>) { (self.0)(title, origin) }
}

pub static OPEN_TITLE: EnvKey<OpenTitle> = EnvKey::new(|| OpenTitle::new(|_, _| {}));

/// A picture that leads to a title's page. The page grows out of it.
///
/// `title_card(title, art, label).still().on_open(…)`, or `poster_card(&poster, size)` for a poster.
/// - `art`: the picture alone, for while the page grows.
#[track_caller]
pub fn title_card(title: TitleRef, art: impl Fn() -> El + 'static, label: impl Into<El>) -> TitleCard {
    TitleCard { title, is_still: false, preview: None, on_open: None, art: Rc::new(art), label: label.into(), mark: None }
}

/// A poster that leads to its title's page.
pub fn poster_card(poster: &Poster, size: Size) -> TitleCard {
    let (title, is_fitted) = (TitleRef::from(poster), poster.shape != PosterShape::Poster);
    let (shown, pictured) = (title.clone(), title.clone());
    TitleCard {
        title, is_still: false, preview: Some(poster.clone()), on_open: None, art: Rc::new(move || TitlePicture::new(pictured.clone(), size).fitted(is_fitted).el()),
        label: PosterView::new(Some(shown)).size(size).new_badge(pplay_logic::home::Newness::is_new(poster.day.as_deref())).fitted(is_fitted).el(), mark: None,
    }
}

#[derive(Clone)]
pub struct TitleCard {
    title: TitleRef,
    /// A still, rather than a poster.
    is_still: bool,
    /// A pointer that rests on it sees more of this.
    preview: Option<Poster>,
    /// Before it opens.
    on_open: Option<Act>,
    art: Rc<dyn Fn() -> El>,
    label: El,
    /// In its upper right corner.
    mark: Option<El>,
}

impl TitleCard {
    pub fn still(self) -> TitleCard { TitleCard { is_still: true, ..self } }
    pub fn preview(self, preview: Option<Poster>) -> TitleCard { TitleCard { preview, ..self } }
    pub fn on_open(self, act: impl Fn() + 'static) -> TitleCard { TitleCard { on_open: Some(Rc::new(act)), ..self } }
    pub fn mark(self, mark: Option<El>) -> TitleCard { TitleCard { mark, ..self } }
}

impl View for TitleCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (place, theme, opens) = ((*cx.keep(CardPlace::default)).clone(), cx.theme(), cx.env(&OPEN_TITLE));
        // `None` when its picture isn't there.
        let origin: Rc<dyn Fn() -> Option<PageOrigin>> = {
            let (place, art, title, is_still, corner) = (place.clone(), self.art.clone(), self.title.clone(), self.is_still, if self.is_still { theme.still_corner } else { theme.poster_corner });
            Rc::new(move || place.area().map(|area| PageOrigin { area, art: art(), corner, poster: title.poster.clone(), title: Some(title.clone()), is_still, tint: PageOrigin::tint_of(title.poster.as_ref(), Look::shared()) }))
        };
        let go: Rc<dyn Fn(Option<PageOrigin>)> = { let (on_open, title) = (self.on_open.clone(), self.title.clone()); Rc::new(move |origin| { if let Some(act) = &on_open { act() } opens.open(title.clone(), origin) }) };
        let open = { let (go, origin) = (go.clone(), origin.clone()); move || { Glances::shared().close(); go(origin()) } };
        let label = self.label.clone();
        let label = match &self.mark { Some(mark) => label.overlay_at(Align::TOP_TRAILING, mark.clone()), None => label };
        let card = PlainPress::LIFT.button(open.clone(), label.env(&CARD_PLACE, Some(place.clone())));
        // A poster's colour comes with the poster. Elsewhere it has to be there before the page is.
        let wants_tint = self.title.poster.clone().filter(|_| self.is_still);
        let card = card.task_id(wants_tint.clone(), move || { let poster = wants_tint.clone(); async move { if let Some(poster) = poster { let _ = Pictures::shared().tint(&poster).await; } } });
        let (previews, looks) = (origin.clone(), go.clone());
        let card = card.previews(self.preview.clone(), move || previews(), move |origin| looks(Some(origin)));
        if !Showcase::is_on() { return card }
        let (id, preview) = (self.title.id.clone(), self.preview.clone());
        card.on_appear(move || {
            let (origin, go) = (origin.clone(), go.clone());
            Showcase::shared().know(&id, open.clone(), place.clone(), preview.clone().map(|preview| Rc::new(move || { let go = go.clone(); let origin = origin.clone(); Glances::shared().rest(&preview, move || origin(), move |origin| go(Some(origin))) }) as Act));
        })
    }
}



