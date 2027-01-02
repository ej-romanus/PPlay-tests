//! All of a title's artwork, of which its page only has room for a part.

use std::cell::Cell;

use pplay_logic::title::{Unroll, WholeArtwork as Way};
use pplay_pictures::{PictureKind, TitlePictures, WantedPicture};

use crate::prelude::*;

/// It unrolls out of that part while the page around it goes dark, and the next click rolls it up again. A hand can also pull it away. Lies over the page.
#[derive(Clone)]
pub struct WholeArtwork {
    pub title: TitleRef,
    pub name: String,
    pub is_decided: bool,
    /// Where the page has its part.
    pub place: CardPlace,
    /// Of that part.
    pub anchor: Unit,
    /// Everything is back in its place.
    pub on_end: Act,
}

#[derive(Clone, Copy)]
struct Turns {
    found: State<Option<(Picture, Rect)>>,
    is_seen: State<bool>,
    is_open: State<bool>,
    is_leaving: State<bool>,
    /// The page goes darker at once, as the picture can take a while.
    is_answering: State<bool>,
    /// How far a hand has pulled it from its place.
    pulled: State<Point>,
}

impl Turns {
    fn far(&self) -> f64 { let by = self.pulled.get(); by.x.hypot(by.y) }

    fn ends(self, after: f64, on_end: Act) { spawn(async move { pplay_base::sleep(Duration::from_secs_f64(after)).await; on_end() }); }

    fn close(self, is_still: bool, on_end: Act) {
        if self.is_leaving.peek() { return }
        self.is_leaving.set(true);
        // Nothing has come yet.
        if self.found.peek().is_none() { with_animation(Animation::ease_out(0.12), || self.is_answering.set(false)); return self.ends(0.12, on_end) }
        with_animation(if is_still { Animation::ease_out(0.2) } else { Animation::spring(0.36, 0.0) }, || { self.is_open.set(false); self.is_answering.set(false); self.pulled.set(point(0.0, 0.0)) });
        let wait = if is_still { 0.0 } else { 0.22 };
        with_animation(Animation::ease_in(0.16).delay(wait), || self.is_seen.set(false));
        self.ends(wait + 0.16, on_end)
    }

    async fn open(self, me: WholeArtwork, room: Size, scale: f64, is_still: bool) {
        with_animation(Animation::ease_out(0.12), || self.is_answering.set(true));
        // As sharp as it can be shown here.
        let wanted = WantedPicture::new(&me.title, PictureKind::Wide).decided(me.is_decided);
        let picture = TitlePictures::shared().first(&wanted, Cut::whole(room, scale)).await;
        let (Some(picture), Some(from)) = (picture, me.place.area()) else { return self.close(is_still, me.on_end) };
        // Closed meanwhile.
        if self.is_leaving.peek() { return }
        self.found.set(Some((picture, from)));
        // It has to be there once before it can move.
        pplay_base::sleep(Duration::from_millis(20)).await;
        if self.is_leaving.peek() { return }
        with_animation(Animation::ease_out(0.16), || self.is_seen.set(true));
        with_animation(if is_still { Animation::ease_out(0.2) } else { Animation::spring(0.44, 0.0) }, || { self.is_open.set(true); self.is_answering.set(false) });
    }
}

impl View for WholeArtwork {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, scale, is_still) = (cx.theme(), cx.measures(), cx.display_scale(), cx.reduces_motion());
        let turns = Turns {
            found: cx.state(|| None), is_seen: cx.state(|| false), is_open: cx.state(|| false), is_leaving: cx.state(|| false), is_answering: cx.state(|| false), pulled: cx.state(|| point(0.0, 0.0)),
        };
        // How far the hand had come when it took hold, so that the picture begins to move from its place without a jump.
        let taken = cx.keep(|| Cell::new(None::<Point>));
        let (far, is_open, is_leaving) = (turns.far(), turns.is_open.get(), turns.is_leaving.get());
        let dark = Way::dark(is_open, turns.is_answering.get(), far);
        let (found, anchor, corner) = (turns.found.get(), self.anchor, if measures.has_top_bar() { theme.card_corner() } else { 0.0 });
        let (pulled, is_seen, name) = (turns.pulled.get(), turns.is_seen.get(), tr!("Artwork of %@", self.name));
        let shown = geometry(move |area, _| {
            let Some((picture, from)) = found.clone() else { return empty() };
            let (corner_at, own) = (area.global.origin(), size(picture.width as f64, picture.height as f64));
            let cut = Cut::new(from.size(), 1.0).with_anchor(point(anchor.x, anchor.y));
            let way = Unroll::new(own, from, cut.anchor_of(own), measures.art_room()).moved(point(-corner_at.x, -corner_at.y));
            let middle = unit((way.to.x + way.to.w / 2.0) / area.size.w.max(1.0), (way.to.y + way.to.h / 2.0) / area.size.h.max(1.0));
            let roll = moving(&[if is_open || is_still { 1.0 } else { 0.0 }], move |now| {
                let now = way.at(now[0]);
                image(picture.clone(), 1.0).stretched().frame(now.all.w, now.all.h).offset(now.all.x - now.seen.x, now.all.y - now.seen.y).frame_at(now.seen.w, now.seen.h, Align::TOP_LEADING)
                    .clip_shape(Shape::rounded(corner)).offset(now.seen.x, now.seen.y).fill_all(Align::TOP_LEADING)
            });
            let roll = roll.opacity(if is_seen { 1.0 } else { 0.0 });
            // It gets smaller around its own middle.
            if is_still { roll } else { roll.scale_at(Way::scale(far), middle).offset(pulled.x, pulled.y) }
        });
        let (ends, tapped, escaped, spoken) = (self.on_end.clone(), self.on_end.clone(), self.on_end.clone(), self.on_end.clone());
        let me = self.clone();
        zstack(els![color(if theme.is_light() { Tone::BLACK } else { theme.background }).opacity(dark), shown]).content_shape(Shape::RECT)
            .on_tap(move || turns.close(is_still, tapped.clone()))
            // Whoever swipes it away means the same.
            .on_drag(DragSpec::after(14.0).global(), move |drag| match drag.phase {
                DragPhase::Began | DragPhase::Moved => {
                    if !turns.is_open.peek() || turns.is_leaving.peek() { return }
                    let start = taken.get().unwrap_or(point(drag.dx, drag.dy));
                    taken.set(Some(start));
                    turns.pulled.set(point(drag.dx - start.x, drag.dy - start.y));
                }
                DragPhase::Ended | DragPhase::Cancelled => {
                    taken.set(None);
                    let (by, goes_on) = (turns.pulled.peek(), (drag.dx + drag.speed.x * 0.25).hypot(drag.dy + drag.speed.y * 0.25));
                    if drag.phase == DragPhase::Ended && Way::is_thrown(turns.is_open.peek(), by.x.hypot(by.y), goes_on) { turns.close(is_still, ends.clone()) }
                    else if !turns.is_leaving.peek() { with_animation(Animation::spring(0.32, 0.12), || turns.pulled.set(point(0.0, 0.0))) }
                }
            })
            .background(empty().on_shortcut(Shortcut::new(Key::Escape), move || turns.close(is_still, escaped.clone())))
            .allows_hit_testing(!is_leaving)
            .says(Says { label: Some(name.into()), role: Some(Role::Image), is_whole: true, actions: Rc::new([(tr!("Close").into(), Rc::new(move || turns.close(is_still, spoken.clone())) as Act)]), ..Says::default() })
            .task(move || turns.open(me.clone(), measures.art_room().size(), scale, is_still))
    }
}
