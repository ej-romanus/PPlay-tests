//! A title's page grows out of the picture that was clicked, and goes back into it.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use pplay_base::exec::{millis, seconds};
use pplay_base::net::Url;
use pplay_base::{Signal, clock, spawn};
use pplay_logic::look::{Fade, Look, Measures, Theme};
use pplay_logic::shell::{PageMotion, PulledPage};
use pplay_pictures::{Cut, Haste, Pictures};
use pplay_ui::{Align, Animation, Cx, El, H, Picture, Rect, Shape, Size, Transition, Unit, View, els, empty, fill, geometry, image, moving, part, rect, vstack, with_animation, zstack};

use crate::env::{LookCx, Themes};
use crate::look::title_cut;
use crate::motion::{Glances, Motion, PageOrigin};
use crate::pictures::Melts;

/// Lets a title's page grow out of the picture that was clicked, and go back into it.
///
/// The page itself comes and goes in one step below a sheet in its colour, so nothing of the app's moves while it is laid out.
pub struct Openings { now: Signal<Option<Opening>>, next: Cell<u64> }

pplay_base::shared!(Openings);

#[derive(Clone, PartialEq)]
pub struct Opening {
    pub id: u64,
    pub origin: PageOrigin,
    /// It covers the page, rather than only the picture.
    pub is_large: bool,
    /// The picture can be seen on it.
    pub shows_art: bool,
    pub is_there: bool,
    /// What the page has below its artwork is hinted at.
    pub shows_blanks: bool,
    /// The page that opened is there.
    pub has_shown: bool,
    /// The page that closed is gone. Whoever clicks now means what is below the sheet.
    pub is_leaving: bool,
}

thread_local! { static IS_STILL: Cell<bool> = const { Cell::new(false) }; }

impl Openings {
    /// So many seconds until the sheet covers everything. It ends for certain, as a spring doesn't: the page is laid out right after it, and
    /// that would hold up the last points of the way.
    pub const GROWTH: f64 = 0.27;
    pub const COVERED: f64 = 0.29;
    pub const GROWING: Animation = Animation::timing(0.22, 0.9, 0.3, 1.0, Openings::GROWTH);
    pub const SHRINKING: Animation = Animation::spring(0.32, 0.04);

    fn new() -> Openings { Openings { now: Signal::new(None), next: Cell::new(0) } }

    pub fn now(&self) -> Option<Opening> { self.now.get() }
    /// Whether something moves, for who only asks once.
    pub fn is_busy(&self) -> bool { self.now.peek_with(Option::is_some) }
    /// Nothing moves, or only the end of something that another page may cut short.
    pub fn is_free(&self) -> bool { self.now.peek_with(|now| now.as_ref().is_none_or(|now| now.is_leaving || now.has_shown && !now.is_there)) }

    /// Neither for someone who wants less motion, nor while the screen is read aloud, which would read what goes away again.
    pub fn is_wanted() -> bool { !IS_STILL.get() }
    /// The app tells what the computer's settings say.
    pub fn set_still(is_still: bool) { IS_STILL.set(is_still) }

    fn change(&self, id: u64, change: impl FnOnce(&mut Opening)) { self.now.update(|now| if let Some(now) = now.as_mut().filter(|now| now.id == id) { change(now) }) }
    fn is_now(&self, id: u64) -> bool { self.now.peek_with(|now| now.as_ref().is_some_and(|now| now.id == id)) }

    /// - `stays`: the page starts with the picture at its top.
    /// - `show`: puts the page there. It is called once, whatever happens.
    pub fn open(&'static self, origin: PageOrigin, stays: bool, show: impl FnOnce() + 'static) {
        if !self.is_free() || !Openings::is_wanted() { return show() }
        let (id, tint) = (self.next.replace(self.next.get() + 1), origin.tint);
        self.now.set(Some(Opening { id, origin, is_large: false, shows_art: true, is_there: true, shows_blanks: false, has_shown: false, is_leaving: false }));
        spawn(async move {
            // It has to be on screen in its first place before it can leave it.
            millis(20).await;
            // The bar goes over to the page's colour together with it.
            with_animation(Openings::GROWING, || { self.change(id, |now| now.is_large = true); Look::shared().tint.set(tint); Look::shared().is_past_glow.set(false) });
            // A picture that stands at the top of the page as well stays all the way.
            if !stays { with_animation(Animation::ease_in(0.24), || self.change(id, |now| now.shows_art = false)) }
            with_animation(Animation::ease_out(0.12).delay(0.15), || self.change(id, |now| now.shows_blanks = true));
            seconds(Openings::COVERED).await;
            with_animation(None, show);
            self.change(id, |now| now.has_shown = true);
            // The page takes a moment to lay out, and until then there is nothing to see of it.
            millis(30).await;
            Openings::quiet().await;
            self.fade(id, 0.2).await;
        });
    }

    /// - `hide`: takes the page away. It is called once, whatever happens.
    pub fn close(&'static self, origin: PageOrigin, hide: impl FnOnce() + 'static) {
        if !self.is_free() || !Openings::is_wanted() { return hide() }
        // With the picture from the start, where the page has its own. Without it there would be an empty page for a moment.
        let id = self.next.replace(self.next.get() + 1);
        self.now.set(Some(Opening { id, origin, is_large: true, shows_art: true, is_there: false, shows_blanks: false, has_shown: false, is_leaving: false }));
        spawn(async move {
            millis(20).await;
            with_animation(Animation::ease_out(0.1), || self.change(id, |now| now.is_there = true));
            millis(110).await;
            with_animation(None, hide);
            self.change(id, |now| now.is_leaving = true);
            millis(30).await;
            // From here on another page can have taken its place after every pause.
            if !self.is_now(id) { return }
            // Into the card, and all the way: a spring is close to its end long before it is there.
            with_animation(Openings::SHRINKING, || self.change(id, |now| now.is_large = false));
            millis(400).await;
            // What the card has over its picture comes back softly.
            self.fade(id, 0.1).await;
        });
    }

    async fn fade(&self, id: u64, time: f64) {
        if !self.is_now(id) { return }
        with_animation(Animation::ease_out(time), || self.change(id, |now| now.is_there = false));
        seconds(time + 0.01).await;
        if self.is_now(id) { self.now.set(None) }
    }

    /// Waits until the app has time again, after pages were laid out. It never waits long.
    pub async fn quiet() {
        for _ in 0..12 {
            let start = clock::now();
            millis(16).await;
            if clock::now().duration_since(start) < Duration::from_millis(34) { return }
        }
    }
}

/// What `Places` opens and closes pages with. Set it once: `places.set_motion(Some(Rc::new(GrowingPages)))`.
pub struct GrowingPages;

impl PageMotion for GrowingPages {
    fn open(&self, origin: Rc<dyn Any>, stays: bool, show: Box<dyn FnOnce()>) {
        match origin.downcast::<PageOrigin>() { Ok(origin) => Openings::shared().open((*origin).clone(), stays, show), Err(_) => show() }
    }
    fn close(&self, origin: Rc<dyn Any>, _pulled: Option<PulledPage>, leave: Box<dyn FnOnce()>) {
        match origin.downcast::<PageOrigin>() { Ok(origin) => Openings::shared().close((*origin).clone(), leave), Err(_) => leave() }
    }
    fn close_glance(&self) { Glances::shared().close() }
}

/// How round the sheet is on its way between a card and the page: soon much rounder than either, as a window's own corners are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetCorners { /** Of the card, on the way, and of the page. */ pub small: f64, pub middle: f64, pub end: f64 }

impl SheetCorners {
    /// - `part`: 0 in the card, 1 as the page. A spring goes a little past both.
    pub fn radius(&self, part: f64) -> f64 {
        let part = part.clamp(0.0, 1.0);
        if part > 0.94 { self.middle + (self.end - self.middle) * ((part - 0.94) / 0.06).min(1.0) } else { self.small + (self.middle - self.small) * (part * 4.0).min(1.0) }
    }
}

/// The sheet in the page's colour, with the picture at its top. It lies over the pages and below the bar.
#[track_caller]
pub fn opening_sheet() -> El {
    geometry(|window, _| {
        let whole = window.global;
        part(move |cx| {
            let Some(now) = Openings::shared().now() else { return empty() };
            let (is_there, blocks, id) = (now.is_there, !now.is_leaving, now.id);
            // A second click would open a second page.
            Sheet { now, whole }.el().opacity(if is_there { 1.0 } else { 0.0 }).content_shape(Shape::RECT).allows_hit_testing(blocks).id(id).in_theme({
                let tint = Openings::shared().now().and_then(|now| now.origin.tint);
                cx.eyes().see(Look::shared().theme(tint))
            })
        })
    }).accessibility_hidden(true)
}

struct Sheet { now: Opening, whole: Rect }

fn moved(area: Rect, by: Rect) -> Rect { rect(area.x - by.x, area.y - by.y, area.w, area.h) }

impl View for Sheet {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, scale, is_large) = (cx.theme(), cx.measures(), cx.display_scale(), self.now.is_large);
        let area = moved(if is_large { self.whole } else { self.now.origin.area }, self.whole);
        let corners = SheetCorners { small: self.now.origin.corner, middle: 28.0, end: 0.0 };
        let part = if is_large { 1.0 } else { 0.0 };
        zstack(els![
            sheet_corner(corners, part, pplay_ui::linear(&[theme.glow.color(), theme.background.color(), theme.background.color()], Unit::TOP, Unit::BOTTOM)).frame(area.w, area.h).offset(area.x, area.y),
            self.picture(corners, part, &theme, &measures, scale),
            // In an upright window the artwork is only half of the page.
            (!measures.has_wide_hero()).then(|| self.blanks(&measures)),
        ]).align(Align::TOP_LEADING).fill_all(Align::TOP_LEADING)
    }
}

/// A fill with corners between those of the card and those of the page.
#[track_caller]
fn sheet_corner(corners: SheetCorners, part: f64, with: impl Into<pplay_ui::Fill>) -> El { let with = with.into(); moving(&[part], move |now| Shape::rounded(corners.radius(now[0])).fill(with.clone())) }

impl Sheet {
    /// It goes to where the page has its artwork, and takes on what the page lays over that, so that nothing changes when the page takes over.
    fn picture(&self, corners: SheetCorners, part: f64, theme: &Theme, measures: &Measures, scale: f64) -> El {
        let (now, is_large) = (&self.now, self.now.is_large);
        let spread = if theme.melts_art() { measures.title_spread() } else { None };
        let mut top = measures.title_art();
        if let Some(spread) = spread { top.h = spread }
        let art = if is_large { top } else { moved(now.origin.area, self.whole) };
        // Between the margins it is a card on the sheet.
        let own = SheetCorners { small: corners.small, middle: theme.card_corner(), end: theme.card_corner() };
        let shown = |is: bool| if is { 1.0 } else { 0.0 };
        // Where the page has an upright part of the artwork, and what was clicked a wide one, both would be seen in two sizes.
        let upright = now.origin.title.as_ref().filter(|_| !measures.has_wide_hero() && now.origin.is_still && now.origin.area.w > now.origin.area.h).and_then(|title| title.background.clone());
        let fades: Vec<Fade> = if spread.is_none() { theme.card_fades(measures.has_wide_hero()) } else { vec![] };
        let inside = zstack(els![
            now.origin.art_filling(art.size(), 0.0, measures.title_anchor()),
            upright.map(|address| PageArt { address, cut: title_cut(measures, theme, scale), size: art.size() }.el().opacity(shown(is_large))),
            fades.into_iter().enumerate().map(|(number, fade)| fill(fade.fill()).opacity(shown(is_large)).id(number)).collect::<Vec<_>>(),
        ]).frame(art.w, art.h);
        moving(&[part], move |now| inside.clone().clip_shape(Shape::rounded(own.radius(now[0])))).melts(is_large, spread.is_some()).opacity(shown(now.shows_art)).offset(art.x, art.y)
    }

    fn blanks(&self, measures: &Measures) -> El {
        let top = measures.title_art().max_y() + 18.0;
        vstack(18.0, els![title_blank(None, 54.0), title_blank(None, 14.0), title_blank(Some(180.0), 14.0)]).align(H::Leading).pad_x(measures.margin()).width(self.whole.w)
            .opacity(if self.now.shows_blanks { 1.0 } else { 0.0 }).offset(0.0, top)
    }
}

/// In the place of words that are on their way.
#[track_caller]
pub fn title_blank(width: Option<f64>, height: f64) -> El {
    part(move |cx| { let theme = cx.theme(); Shape::rounded(theme.small_corner.min(height / 2.0)).fill(theme.surface).max_width(width.unwrap_or(f64::INFINITY)).height(height).accessibility_hidden(true) })
}

/// The artwork as the page itself has it. Until that is there, there is nothing.
struct PageArt { address: Url, cut: Cut, size: Size }

impl View for PageArt {
    fn body(&self, cx: &mut Cx) -> El {
        let (picture, address, cut) = (cx.state(|| None::<Picture>), self.address.clone(), self.cut);
        zstack(els![picture.get().map(|picture| image(picture, 1.0).fills(Unit::TOP).transition(Transition::Opacity))]).frame_size(self.size).task(move || {
            let address = address.clone();
            async move { let found = Pictures::shared().picture(&address, cut, Haste::VeryHigh).await; with_animation(Motion::FADE, || picture.set(found)) }
        })
    }
}
