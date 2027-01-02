//! The first page: what the viewer was watching, and the rows of their add-ons.

use crate::calendar::ComingUpRow;
use crate::downloads::ReadyRow;
use crate::home::{HomeCards, HomeLack, HomeRow, HomeTurns, KeptCard, LeadsToDeck, MadeRowView, StartCard, blank_hero, blank_section, home_section};
use crate::prelude::*;
use crate::queue::QueueRow;
use crate::shell::OpensAhead;
use crate::title::downloaded;
use pplay_base::{Calendar, tidy::Today};
use pplay_logic::calendar::{ComingSoon, ComingUp};
use pplay_logic::home::{EndlessRows, HomePage as Page, HomePart, HomeShelf, HomeShown, MadeRow, SeenRows, ShelfState, Slot};
use pplay_logic::title::DearData;
use pplay_pictures::{PictureFinder, PosterRows, TitlePictures, WantedPicture};
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// The first page: what the viewer was watching, and the rows of their add-ons.
pub struct HomePage {
    /// Films or series alone.
    pub only: Option<HomeKind>,
    pub is_on_screen: bool,
    pub open_addons: Act,
    pub open_downloads: Act,
}

/// What the cards above the rows depend on. The rows move aside for them.
#[derive(Clone, PartialEq)]
struct Cards { state: ShelfState, is_offline: bool }

/// What plays without a connection. `None` while there is one, so that the progress of a download never draws Home again then.
fn on_device(part: &HomePart) -> Option<Rc<FxHashSet<String>>> {
    if !Core::shared().is_offline.get() { return None }
    let kept = part.kept.with(|kept| kept.iter().filter(|kept| downloaded(&kept.next())).map(|kept| kept.id().to_owned()).collect::<Vec<_>>());
    let featured = part.featured.get().into_iter().chain(part.others.with(|others| others.to_vec())).filter(|one| downloaded(&one.title)).map(|one| one.title.id);
    Some(Rc::new(kept.into_iter().chain(featured).collect()))
}

/// What Home makes by itself. `None` while it has nothing else to show either.
fn endless(only: Option<HomeKind>) -> Option<&'static EndlessRows> {
    let shelf = HomeShelf::shared();
    shelf.order.with(|order| Page::makes_rows(order, shelf.state.get())).then(|| EndlessRows::of(only))
}

impl View for HomePage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, shelf, only, is_on_screen) = (Core::shared(), HomeShelf::shared(), self.only, self.is_on_screen);
        let (measures, is_still, part) = (cx.measures(), cx.reduces_motion(), shelf.part(only));
        // How high the words over the picture are, with the room around them.
        let words = cx.state(|| 0.0);
        let found = cx.state(|| None::<Tone>);
        // What the large card was turned to, once it is at rest. `None` for the first one.
        let turned = cx.state(|| None::<TitleRef>);
        // Nothing can play yet, so the card for that is there. Its button is seen without scrolling.
        let (starts, start_height) = (cx.state(|| false), cx.state(|| 0.0));
        let (state, can_play, featured) = (shelf.state.get(), shelf.can_play.get(), part.featured.get());

        let poster = turned.get().or_else(|| featured.as_ref().map(|featured| featured.title.clone())).and_then(|title| title.poster);
        let tint = Pictures::shared().known_tint(poster.as_ref()).or_else(|| found.get());

        // Higher than usual when large text needs it, and lower where the card for the first day has to be seen below it.
        let needed = Page::needed(words.get(), &measures);
        let room = Page::start_room(start_height.get(), 0.0, &measures);
        let hero = Page::hero(&measures, part.kept.with(|kept| !kept.is_empty()), needed, starts.get().then_some(room));
        let start = starts.get().then(|| StartCard { has_account: core.account.with(|account| account.state != AccountState::Guest) }.el()
            .on_geometry_change(|geo| geo.size.h, move |high| { let high = *high; with_animation(Motion::page(is_still), || start_height.set(high)) })
            .transition(Transition::Opacity));
        // With very large text, the picture has no room left above it.
        let (above, below) = if room < needed { (start, None) } else { (None, start) };

        let top = Page::has_top(part, state).then(|| {
            let blank = featured.is_none();
            hands_over(!blank, || match featured {
                Some(featured) => HomeTurns {
                    featured, others: part.others.get(), can_play, on_device: on_device(part), height: hero, is_on_screen, open_downloads: self.open_downloads.clone(), words, turned,
                }.el(),
                None => empty(),
            }, || blank_hero(hero))
        });
        let rows = HomeRows { only, start: below, open_addons: self.open_addons.clone(), open_downloads: self.open_downloads.clone() }.el();
        let content = vstack(0.0, els![above.map(|start| start.pad_top(12.0).pad_bottom(20.0)), top, rows.pad_top(Page::below_hero(&measures))]).align(H::Leading);

        let next = if can_play { part.kept.with(|kept| kept.first().map(|kept| kept.next())) } else { None };
        let needs_start = Page::needs_start(core, shelf);
        HeroPage { is_on_screen, ..HeroPage::new(hero, content) }.el().themed(tint)
            .background(AsksForRows { only }.el())
            // Mostly it goes on with the last one.
            .opens_ahead(next, is_on_screen)
            .on_appear(move || if let Some(only) = only { shelf.look_into(only) })
            .on_change_initial(needs_start, move |_, needs| { let needs = *needs; with_animation(Motion::page(is_still), || starts.set(needs)) })
            .task_id(poster.clone(), move || {
                let poster = poster.clone();
                async move { let tone = match poster { Some(poster) => Pictures::shared().tint(&poster).await, None => None }; found.set(tone) }
            })
            .on_change_initial((is_on_screen, tint), |_, (is_on_screen, tint)| if *is_on_screen { Look::shared().tint.set(*tint) })
    }
}

/// Has Home make its own rows, for the viewer as they are now. By itself, as it reads much that nothing on the page shows.
#[derive(PartialEq)]
struct AsksForRows { only: Option<HomeKind> }

impl View for AsksForRows {
    fn body(&self, _: &mut Cx) -> El {
        let (core, only) = (Core::shared(), self.only);
        // A page that was open all night asks again on another day.
        let _ = Today::shared().start();
        let viewer = Page::viewer(core, HomeShelf::shared());
        color(Tone::BLACK.opacity(0.0)).frame(0.0, 0.0).accessibility_hidden(true)
            .on_change_initial(viewer, move |_, viewer| if let Some(viewer) = viewer { EndlessRows::of(only).open(viewer.clone(), &core.seen_titles()) })
            .on_change(core.is_offline.get(), move |_, is_offline| if !is_offline { EndlessRows::of(only).try_again(&core.seen_titles()) })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// What stands below the large card: what the viewer should know, what they were watching, the add-ons' rows, and between and below them those that Home
/// makes by itself.
struct HomeRows {
    only: Option<HomeKind>,
    /// The card for the first day.
    start: Option<El>,
    open_addons: Act,
    open_downloads: Act,
}

impl HomeRows {
    fn coming(&self) -> Vec<ComingUp> {
        let (core, shelf) = (Core::shared(), HomeShelf::shared());
        if !shelf.order.with(|order| Page::shows_coming(self.only, order)) { return vec![] }
        core.saved.with(|saved| ComingUp::week(&ComingSoon::shared().episodes(), saved, Today::shared().start(), &Calendar::viewers()))
    }

    /// The rows below "Continue watching".
    fn slots(&self, part: &HomePart, has_kept: bool, seen: &Rc<SeenRows>, endless: Option<&'static EndlessRows>, measures: &Measures, theme: &Theme, scale: f64) -> Vec<El> {
        let (rows, to_watch, coming) = (part.rows.get(), part.to_watch.get(), self.coming());
        let (made, arranged) = (endless.map(|endless| endless.rows()).unwrap_or_default(), HomeShelf::shared().order.get());
        let (ranked, first) = (Page::ranked(&rows), Page::leads_to_deck(has_kept, &rows));
        let usual = Slot::all(&rows, &made, !coming.is_empty(), !to_watch.is_empty());
        let ids: Rc<[String]> = seen.order(usual.iter().map(Slot::id).collect(), &arranged).into();
        let slots = Slot::in_order(&usual, &ids);
        let arranged = Rc::new(arranged);
        slots.iter().enumerate().map(|(place, slot)| {
            let id = slot.id();
            let row = match slot {
                Slot::Addon(row) => HomeRow { row: (*row).clone(), ahead: HomeShown::ahead(Some(&row.id), &rows, 2).into(), is_ranked: ranked.contains(&row.id.as_str()) }.el()
                    .leads_to_deck(first == Some(row.id.as_str())),
                Slot::Coming => ComingUpRow { coming: coming.clone() }.el(),
                Slot::Library => MadeRowView {
                    row: MadeRow { id: "library".into(), name: Page::library_name(), items: to_watch.clone(), is_wide: false }, open: Some(Rc::new(|| Places::shared().choose(Place::Library))),
                }.el(),
                Slot::Made(row) => {
                    let id = row.id.clone();
                    MadeRowView { row: (*row).clone(), open: None }.el().on_appear(move || if let Some(endless) = endless { endless.reached(&id, &Core::shared().seen_titles()) })
                }
            };
            let next = makes_next(slot.posters(&ranked, &to_watch), PosterRows::below(&slots, place, |slot| slot.posters(&ranked, &to_watch)), measures, theme, scale);
            let (came, left, ids, arranged, name, gone) = (seen.clone(), seen.clone(), ids.clone(), arranged.clone(), id.clone(), id.clone());
            row.background(next).on_appear(move || came.came(&name, &ids, &arranged)).on_disappear(move || left.left(&gone)).id(id)
        }).collect()
    }
}

impl View for HomeRows {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, shelf, measures, theme, scale, is_still) = (Core::shared(), HomeShelf::shared(), cx.measures(), cx.theme(), cx.display_scale(), cx.reduces_motion());
        let (part, seen) = (shelf.part(self.only), cx.keep(SeenRows::default));
        let (state, can_play, is_offline, kept) = (shelf.state.get(), shelf.can_play.get(), core.is_offline.get(), part.kept.get());
        let (endless, on_device) = (endless(self.only), on_device(part));
        let watching = (!kept.is_empty()).then(|| {
            let cards = for_each(kept.iter().cloned(), |kept| kept.id().to_owned(), |kept| {
                let is_here = on_device.as_ref().is_none_or(|ids| ids.contains(kept.id()));
                KeptCard { kept, can_play, is_here }.el()
            });
            home_section(tr!("Continue watching"), strip(cards)).el().leads_to_deck(true).animation(Motion::HANDING_OVER, on_device.clone()).id("kept")
        });
        let blanks = (state == ShelfState::Loading && part.rows.with(|rows| rows.is_empty())).then(|| {
            // Only an account can have something that was begun.
            let (has_still, count) = Page::blank(core.account.with(|account| account.state == AccountState::SignedIn));
            group(els![has_still.then(|| blank_section(measures.still(), true).id("blank still")), (0..count).map(|place| blank_section(measures.poster(), false).id(("blank", place))).collect::<Vec<_>>()])
        });
        lazy_vstack(measures.row_gap(), els![
            self.start.clone(),
            HomeCards { state, can_play, open_downloads: self.open_downloads.clone() }.all(),
            (is_offline && state != ShelfState::Loading).then(|| ReadyRow { only: self.only }.el()),
            watching,
            (self.only != Some(HomeKind::Series) && can_play).then(|| QueueRow.el()),
            self.slots(part, !kept.is_empty(), &seen, endless, &measures, &theme, scale),
            endless.map(|endless| EndlessFoot { endless }.el().id("foot")),
            blanks,
            HomeLack {
                state, can_play, missing: self.only.filter(|_| part.is_empty()), endless, open_addons: self.open_addons.clone(), open_downloads: self.open_downloads.clone(),
            }.el(),
        ]).align(H::Leading).animation(Motion::page(is_still), Cards { state, is_offline })
    }
}

/// Makes the posters that a flick sideways or a scroll down brings next while one looks at a row, so that they are there at once and don't fade in. It ends
/// when the row is out of sight.
#[track_caller]
fn makes_next(own: &[Poster], below: &[Poster], measures: &Measures, theme: &Theme, scale: f64) -> El {
    let size = measures.poster();
    let next: Arc<[Poster]> = PosterRows::next(own, below, PosterRows::columns(measures.page(), size.w, theme.gap)).cloned().collect();
    let (ids, cut) = (next.iter().map(|poster| poster.id.clone()).collect::<Vec<_>>(), Cut::poster(size, scale, theme));
    memo((ids.clone(), cut), move |cx| {
        let (waits, next) = (cx.is_offline() || cx.is_under_film(), next.clone());
        color(Tone::BLACK.opacity(0.0)).frame(0.0, 0.0).accessibility_hidden(true).task_id((ids.clone(), cut, waits), move || {
            let next = next.clone();
            async move {
                if waits || DearData::shared().is_on() { return }
                // Not for a row that only flies past.
                pplay_base::sleep(PosterRows::WAIT).await;
                let all = next.iter().filter_map(|poster| TitlePictures::shared().search(&WantedPicture::new(&TitleRef::from(poster), pplay_pictures::PictureKind::Poster)).address).collect();
                Pictures::shared().ahead(all, cut).await
            }
        })
    })
}

/// Below everything. While it is in sight, more rows come.
struct EndlessFoot { endless: &'static EndlessRows }

impl View for EndlessFoot {
    fn body(&self, cx: &mut Cx) -> El {
        let (endless, measures) = (self.endless, cx.measures());
        let (count, has_more) = (endless.rows().len(), endless.has_more());
        if has_more { blank_section(measures.poster(), false) } else { color(Tone::BLACK.opacity(0.0)).height(1.0) }
            .task_id((count, has_more), move || async move { endless.more(&Core::shared().seen_titles()) })
    }
    fn same(&self, other: &Self) -> bool { std::ptr::eq(self.endless, other.endless) }
}
