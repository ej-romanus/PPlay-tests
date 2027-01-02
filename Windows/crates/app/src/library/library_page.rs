//! What the viewer kept, in an order of theirs.

use std::cell::RefCell;
use std::sync::Arc;

use pplay_logic::core::TypeName;
use pplay_logic::home::HomeShelf;
use pplay_logic::library::{Keeping, LibraryFilter, LibraryOrder, LibraryPage as Words, LibraryPicking, LibraryShown, PosterGrid, Reel, Seen};
use pplay_logic::queue::FilmQueue;
use pplay_pictures::{PictureFinder, PictureKind, TitlePictures, WantedPicture};

use crate::library::{KeptPoster, ReelPage, poster_grid};
use crate::prelude::*;
use crate::search::{SearchField, chip_row};

pub struct LibraryPage {}

/// What the page keeps.
#[derive(Clone)]
struct Kept {
    finder: Rc<LibraryShown>,
    filter: State<LibraryFilter>,
    /// The titles in an order that the core doesn't have. The old list stays until the new one is ready.
    sorted: State<Option<Arc<Vec<KeptTitle>>>>,
    /// How often the order was changed.
    turns: State<i64>,
    /// `None` while a click opens a title.
    picking: State<Option<LibraryPicking>>,
    /// What a title is picked from, while that is going on.
    reel: State<Option<Rc<Reel>>>,
    is_focused: State<bool>,
    is_still: bool,
}

impl Kept {
    fn pick(&self, is_on: bool, first: Option<&str>) {
        self.is_focused.set(false);
        let mut next = LibraryPicking::default();
        if let Some(first) = first { next.tap(first) }
        with_animation(Motion::page(self.is_still), || self.picking.set(is_on.then_some(next)))
    }
}

fn setting() -> KeptSetting<LibraryOrder> { KeptSetting::new(LibraryOrder::KEY, LibraryOrder::LastWatched) }
fn open_library(r#type: Option<String>) { Core::shared().send(CoreCommand::OpenLibrary { r#type, sort: None }) }

impl View for LibraryPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, measures, is_still, order) = (Core::shared(), cx.measures(), cx.reduces_motion(), setting().get());
        let kept = Kept {
            finder: (*cx.keep(Rc::<LibraryShown>::default)).clone(), filter: cx.state(LibraryFilter::default), sorted: cx.state(|| None), turns: cx.state(|| 0), picking: cx.state(|| None), reel: cx.state(|| None),
            is_focused: cx.state(|| false), is_still,
        };
        let library = core.library.get();
        let titles = if order == LibraryOrder::LastWatched { library.items.clone() } else { kept.sorted.get().unwrap_or_default() };
        let filter = kept.filter.get();
        let shown = kept.finder.of(&titles, &filter);
        let (is_blank, is_picking) = (Words::is_blank(core, order, kept.sorted.with(Option::is_some)), kept.picking.with(Option::is_some));
        let needs_all = Words::needs_all(&filter, is_picking, order);
        // There were placeholders before.
        let was_blank = cx.keep(|| std::cell::Cell::new(false));
        if is_blank { was_blank.set(true) }

        let bar = is_picking.then(|| PickingBar { titles: shown.clone(), is_whole: !library.more, kept: kept.clone() }.el().transition(if is_still { Transition::Opacity } else { Transition::Move(Side::Bottom).and(Transition::Opacity) }));
        let reel = kept.reel.get().map(|reel| { let closes = kept.reel; ReelPage { reel, close: Rc::new(move || with_animation(Animation::ease_out(0.18), || closes.set(None))) }.el().transition(Transition::Opacity) });
        let (only, empties, finds, words) = (kept.clone(), kept.clone(), kept.clone(), filter.words().to_owned());
        let (sorts, listed, names) = (kept.sorted, library.items.clone(), library.items.clone());
        let (wants_all, more, has_none, asked) = (needs_all && library.more, library.more, library.items.is_empty(), library.r#type.clone());
        let ids: Vec<String> = shown.iter().map(|title| title.id.clone()).collect();
        NamedPage {
            limit: Some(measures.grid()), aside: Some(heading(&kept, &measures, &shown, order, has_none, is_blank)),
            ..NamedPage::new(tr!("Library"), content(&kept, &library, &shown, &filter, is_blank, library.more && !needs_all, was_blank.get(), &measures))
        }.el().env(&TOP_JUMPS, kept.turns.get())
            .overlay_at(Align::BOTTOM, vstack(0.0, els![bar]))
            .overlay(vstack(0.0, els![reel]))
            .on_change(ids, { let shown = shown.clone(); move |_, _| if only.picking.peek_with(Option::is_some) { only.picking.update(|picking| if let Some(picking) = picking { picking.keep_only(&shown) }) } })
            .on_change(has_none, move |_, is_empty| if *is_empty {
                empties.picking.set(None);
                // The last one of its type is gone.
                if Core::shared().library.peek_with(|library| library.r#type.is_some()) { open_library(None) }
            })
            .on_appear(|| if Core::shared().library.peek_with(|library| library.sort.is_none()) { open_library(None) })
            .on_change_initial((wants_all, asked), |_, (wants_all, _)| if *wants_all { Core::shared().send(CoreCommand::WholeLibrary {}) })
            .task_id((order, more, if order == LibraryOrder::LastWatched || more { 0 } else { Arc::as_ptr(&library.items) as usize }), move || {
                let titles = listed.clone();
                async move {
                    if order == LibraryOrder::LastWatched { return sorts.set(None) }
                    if !more { let next = order.sort(titles).await; sorts.set(Some(next)) }
                }
            })
            // Only for whoever looks for a name.
            .task_id(if words.is_empty() { 0 } else { Arc::as_ptr(&library.items) as usize }, move || {
                let (finder, titles, looks) = (finds.finder.clone(), names.clone(), !words.is_empty());
                async move { if looks { finder.prepare(&titles).await } }
            })
    }
    fn same(&self, _: &Self) -> bool { true }
}

#[allow(clippy::too_many_arguments)]
fn content(kept: &Kept, library: &Library, shown: &Arc<Vec<KeptTitle>>, filter: &LibraryFilter, is_blank: bool, more: bool, was_blank: bool, measures: &Measures) -> Vec<El> {
    let core = Core::shared();
    let has_failed = core.account.with(|account| account.library_failed);
    if library.items.is_empty() && !is_blank { return if library.sort.is_none() { vec![] } else if has_failed { els![LibraryLost] } else { els![nothing_saved(measures)] } }
    let count = if is_blank { None } else { Words::count(library, filter, shown.len(), core.saved.with(|saved| saved.len())) };
    let posters = if is_blank { Some(BlankGrid.el()) } else if !shown.is_empty() { Some(KeptGrid { items: shown.clone(), more, kept: kept.clone() }.el().fades_in(was_blank)) }
        else { (!library.more).then(|| nothing(library, filter, kept)) };
    let (text, leaves) = (kept.filter, kept.is_focused);
    let field = SearchField {
        prompt: tr!("Search your library").into(), label: tr!("Search your library").into(),
        ..SearchField::new(Bind::new(move || text.with(|filter| filter.text.clone()), move |words| text.update(|filter| filter.text = words)), kept.is_focused.bind(), move || leaves.set(false))
    };
    els![
        field.el().pad_x(measures.margin()),
        chips(library, kept).allows_hit_testing(!is_blank),
        has_failed.then(|| remark(tr!("Your account’s library didn’t load, so this is what the device remembers."))),
        count_line(count, measures),
        posters,
    ]
}

// MARK: Above the posters

fn heading(kept: &Kept, measures: &Measures, shown: &[KeptTitle], order: LibraryOrder, is_empty: bool, is_blank: bool) -> El {
    let (is_picking, has_some) = (kept.picking.with(Option::is_some), !is_empty || is_blank);
    let reel = Rc::new(Reel::new(shown));
    let ideas = (!is_picking && Words::offers(&reel)).then(|| {
        // They lead away from the library, or pick from what the chips and the search leave.
        let (has_words, picks) = (measures.page() >= 1000.0, kept.clone());
        els![
            idea(tr!("What shall I watch?"), Icon::Cards, has_words, || Places::shared().open_deck()),
            idea(tr!("Pick for me"), Icon::Turn, has_words, move || { picks.is_focused.set(false); with_animation(Animation::ease_out(0.18), || picks.reel.set(Some(reel.clone()))) }).accessibility_hint(tr!("Picks a title you haven’t watched yet")),
        ]
    });
    let (selects, turns, sorted) = (kept.clone(), kept.turns, kept.sorted);
    let chosen = move |next: LibraryOrder| {
        if next == setting().peek() { return }
        if sorted.peek_with(Option::is_none) { sorted.set(Some(Core::shared().library.peek_with(|library| library.items.clone()))) }
        setting().set(next);
        turns.update(|turns| *turns += 1);
    };
    let select = has_some.then(|| {
        text(if is_picking { tr!("Done") } else { tr!("Select") }).lettering(15.0, SemiBold).line_limit(1).fixed_size().flex(Flexible { min_w: Some(44.0), min_h: Some(44.0), ..flexible() })
            .press_button(move || selects.pick(!is_picking, None)).allows_hit_testing(!is_blank).accessibility_hint(if is_picking { String::new() } else { tr!("Picks several titles to mark or remove them") })
    });
    hstack(6.0, els![
        ideas.into_iter().flatten().collect::<Vec<_>>(),
        (!is_picking && has_some).then(|| sort_menu(order, chosen).allows_hit_testing(!is_blank)),
        (!is_picking).then(|| icon_button(tr!("What you’ve watched"), Icon::Stats, 22.0, || Places::shared().open_past())),
        select,
    ])
}

#[track_caller]
fn idea(name: String, show: Icon, has_words: bool, act: impl Fn() + 'static) -> El {
    if has_words { ThemeButton::new(ButtonLook::Quiet).height(40.0).padding(14.0).button(act, caption(name, show, 18.0)) } else { icon_button(name, show, 22.0, act) }
}

/// The order, beside the page's name.
fn sort_menu(order: LibraryOrder, set: impl Fn(LibraryOrder) + 'static) -> El {
    let set = Rc::new(set);
    menu(move || {
        LibraryOrder::ALL.iter().map(|one| { let (one, set) = (*one, set.clone()); MenuItem::new(one.words(), move || set(one)).on(one == order) }).collect()
    }, move |cx, is_open| {
        let words = hstack(6.0, els![text(order.words()).lettering(15.0, SemiBold).line_limit(1), icon(Icon::Down, 16.0)]);
        let muted = cx.theme().muted;
        PlainPress::PRESS.face(cx, words.fg(muted).min_height(44.0), is_open)
    }).says(Says { label: Some(tr!("Order").into()), value: Some(order.words().into()), is_whole: true, ..Says::default() })
}

/// It has its place before there is anything to say.
fn count_line(words: Option<String>, measures: &Measures) -> El {
    let is_there = words.is_some();
    let margin = measures.margin();
    part(move |cx| rolling(words.as_deref().unwrap_or(" "), Some(words.clone())).lettering(14.0, Regular).fg(cx.theme().muted).pad_x(margin).pad_y(-6.0)).accessibility_hidden(!is_there)
}

fn chips(library: &Library, kept: &Kept) -> El {
    let mut chips = vec![];
    if library.types.len() != 1 {
        let types = if library.types.is_empty() { vec![None] } else { library.types.clone() };
        for one in types {
            let (is_on, id, name) = (one == library.r#type, one.clone().unwrap_or_default(), one.as_deref().map_or_else(|| tr!("All"), TypeName::of));
            chips.push(chip(name, is_on, move || open_library(one.clone())).id(id));
        }
        chips.push(spacer(0.0).width(8.0).id("gap"));
    }
    let (filter, now) = (kept.filter, kept.filter.with(|filter| filter.seen));
    for &seen in Seen::ALL { chips.push(chip(pplay_base::tr_known(seen.raw()), now == Some(seen), move || filter.update(|filter| filter.seen = if filter.seen == Some(seen) { None } else { Some(seen) })).id(seen.raw())) }
    chip_row(chips).pad_y(-3.0)
}

// MARK: Where there is nothing

/// Nothing in the library fits.
fn nothing(library: &Library, filter: &LibraryFilter, kept: &Kept) -> El {
    let ((title, text_), words, all, has_type) = (Words::nothing(filter), filter.words().to_owned(), kept.filter, library.r#type.is_some());
    let (has_words, style) = (!words.is_empty(), |look: ButtonLook| ThemeButton::new(look).height(50.0).fills());
    notice(Icon::Search, title, text_, els![
        has_words.then(|| style(ButtonLook::Main).button(move || Places::shared().search(&words), text(tr!("Search everywhere")))),
        style(if has_words { ButtonLook::Quiet } else { ButtonLook::Main }).button(move || { all.set(LibraryFilter::default()); if has_type { open_library(None) } }, text(tr!("Show everything"))),
    ]).pad_x(24.0).pad_top(40.0)
}

fn nothing_saved(measures: &Measures) -> El {
    let (title, words) = Words::empty(true);
    let (is_guest, style) = (Core::shared().account.with(|account| account.state == AccountState::Guest), |look: ButtonLook| ThemeButton::new(look).height(50.0).fills());
    notice_with(Icon::Library, Some(EmptyScene::new(Icon::Library, HomeShelf::shared().posters())), title, words, els![
        style(ButtonLook::Main).button(|| Places::shared().show(Place::Home), text(tr!("Find something"))),
        is_guest.then(|| style(ButtonLook::Quiet).button(|| Places::shared().open(SettingsStep::Account), text(tr!("Sign in")))),
    ]).pad_x(24.0).pad_top(if measures.kind() == MeasuresKind::Phone { 110.0 } else { 90.0 })
}

/// Nothing came from the account, and the device remembers nothing either. That isn't an empty library.
struct LibraryLost;

impl View for LibraryLost {
    fn body(&self, cx: &mut Cx) -> El {
        let (tries, (title, words)) = (cx.state(|| false), Words::lost(cx.is_offline()));
        let again = ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || { tries.set(true); Core::shared().refresh() }, text(tr!("Try again"))).disabled(tries.get());
        notice(Icon::Cloud, title, words, vec![again]).pad_x(24.0).pad_top(90.0)
            .task_id(tries.get(), move || async move { if tries.peek() { pplay_base::sleep(Duration::from_secs_f64(Words::LOST_RESTS)).await; tries.set(false) } })
    }
    fn same(&self, _: &Self) -> bool { true }
}

// MARK: The posters

/// While the titles are on their way. They come into the same places.
struct BlankGrid;

impl View for BlankGrid {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, margin, grid) = (cx.theme(), cx.measures().margin(), PosterGrid::of(&cx.measures(), &cx.theme()));
        poster_grid(grid, theme.gap, (0..Words::BLANK).map(|place| PosterView::new(None).size(grid.poster).line(None).el().id(place)).collect()).pad_x(margin)
            .says(Says { label: Some(tr!("Loading").into()), is_whole: true, ..Says::default() })
    }
    fn same(&self, _: &Self) -> bool { true }
}

struct KeptGrid { items: Arc<Vec<KeptTitle>>, more: bool, kept: Kept }

impl View for KeptGrid {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, margin, is_still, grid) = (cx.theme(), cx.measures().margin(), cx.reduces_motion(), PosterGrid::of(&cx.measures(), &cx.theme()));
        // What was on the page before.
        let last = cx.keep(|| RefCell::new(Vec::<String>::new()));
        let ids: Vec<String> = self.items.iter().map(|title| title.id.clone()).collect();
        // A title that goes or comes back is seen to do so. Another list is simply there.
        let is_small = LibraryPicking::is_small(&last.borrow().iter().map(String::as_str).collect::<Vec<_>>(), &ids.iter().map(String::as_str).collect::<Vec<_>>());
        *last.borrow_mut() = ids.clone();
        let picking = self.kept.picking.get();
        let mut posters = for_each(self.items.iter(), |title| title.id.clone(), |title| {
            PickablePoster { title: title.clone(), size: grid.poster, is_picked: picking.as_ref().map(|picking| picking.ids().contains(&title.id)), kept: self.kept.clone() }.el().transition(Transition::Opacity)
        });
        if self.more { posters.push(color(Tone::BLACK.opacity(0.0)).height(1.0).on_appear(|| Core::shared().send(CoreCommand::MoreOfLibrary {})).accessibility_hidden(true).id(("more", self.items.len()))) }
        poster_grid(grid, theme.gap, posters).animation(if is_small { Motion::page(is_still) } else { None }, ids).pad_x(margin)
    }
}

/// A poster of the library's page. While titles are picked it stays as it is, and what picks it lies over it, so that a click can't open it and
/// nothing blinks.
struct PickablePoster {
    title: KeptTitle,
    size: Size,
    /// `None` while a click opens it.
    is_picked: Option<bool>,
    kept: Kept,
}

impl View for PickablePoster {
    fn body(&self, cx: &mut Cx) -> El {
        let (is_picking, is_picked, is_still) = (self.is_picked.is_some(), self.is_picked == Some(true), cx.reduces_motion());
        let (selects, id) = (self.kept.clone(), self.title.id.clone());
        let mark = is_picking.then(|| PickMark { title: self.title.clone(), size: self.size, is_picked, kept: self.kept.clone() }.el().transition(Transition::Opacity));
        KeptPoster { select: Some(Rc::new(move || selects.pick(true, Some(&id)))), ..KeptPoster::new(self.title.clone(), self.size) }.el()
            .allows_hit_testing(!is_picking).accessibility_hidden(is_picking).overlay(zstack(els![mark]))
            .scale(if is_picked && !is_still { 0.95 } else { 1.0 }).animation(Motion::quick(is_still), is_picked)
    }
    fn same(&self, other: &Self) -> bool { self.title == other.title && self.size == other.size && self.is_picked == other.is_picked }
}

struct PickMark { title: KeptTitle, size: Size, is_picked: bool, kept: Kept }

impl View for PickMark {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_picked, picking, id) = (cx.theme(), self.is_picked, self.kept.picking, self.title.id.clone());
        let shape = theme.poster_shape();
        let ring = zstack(els![
            Shape::Circle.fill(if is_picked { theme.accent } else { theme.veil(0.45) }),
            Shape::Circle.border(Tone::WHITE, 2.0).opacity(if is_picked { 0.0 } else { 0.9 }),
            is_picked.then(|| icon(Icon::Check, 18.0).fg(theme.on_accent)),
        ]).frame(28.0, 28.0).padding(8.0);
        zstack(els![
            shape.clone().fill(Tone::BLACK.opacity(if is_picked { 0.45 } else { 0.0 })),
            shape.border(theme.accent, 3.0).opacity(if is_picked { 1.0 } else { 0.0 }),
            ring,
        ]).align(Align::BOTTOM_TRAILING).frame(self.size.w, self.size.h)
            // The name under the picture picks it too.
            .fill_all(Align::TOP).content_shape(Shape::RECT)
            .press_button(move || picking.update(|picking| if let Some(picking) = picking { picking.tap(&id) }))
            .says(Says { label: Some(self.title.name.as_str().into()), value: Some(self.title.spoken_place().into()), is_selected: is_picked.then_some(true), is_whole: true, ..Says::default() })
    }
}

/// What can be done with several titles that were picked, over the lower edge of the page.
struct PickingBar {
    /// Everything on the page.
    titles: Arc<Vec<KeptTitle>>,
    /// All of the library is there, and not only its first pages.
    is_whole: bool,
    kept: Kept,
}

impl View for PickingBar {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, asks, core) = (cx.theme(), cx.measures(), cx.state(|| false), Core::shared());
        let Some(picking) = self.kept.picking.get() else { return empty() };
        let (picked, all) = (Rc::new(picking.picked(&self.titles)), picking.has_all(&self.titles));
        let films = Rc::new(LibraryPicking::films(&picked));
        let (has_films, are_seen, count) = (!films.is_empty(), !films.is_empty() && films.iter().all(|film| film.watched), picked.len());
        let style = || ThemeButton::new(ButtonLook::Quiet).height(40.0).padding(16.0);
        let is_done: Act = { let kept = self.kept.clone(); Rc::new(move || kept.pick(false, None)) };
        // The note comes into the place of this bar.
        let listed = |titles: &[KeptTitle]| titles.iter().map(KeptTitle::listed).collect::<Vec<_>>();
        let taps: Act = { let (state, titles) = (self.kept.picking, self.titles.clone()); Rc::new(move || state.update(|picking| if let Some(picking) = picking { picking.tap_all(&titles) })) };
        let remove: Act = { let (done, picked) = (is_done.clone(), picked.clone()); Rc::new(move || { done(); Keeping::shared().remove_many(listed(&picked), Core::shared()) }) };
        let removes: Act = { let remove = remove.clone(); Rc::new(move || if count >= LibraryPicking::ASKED { asks.set(true) } else if count > 0 { remove() }) };
        let queue = { let (done, films) = (is_done.clone(), films.clone()); move || { done(); Keeping::shared().queue(films.iter().map(TitleRef::from).collect(), FilmQueue::shared(), Core::shared()) } };
        let mark = { let (done, films) = (is_done.clone(), films.clone()); move || { done(); Keeping::shared().mark(listed(&films), !are_seen, Core::shared()) } };
        let (seen, off) = (if has_films { 1.0 } else { 0.35 }, !has_films);
        let (shape, words) = (Shape::rounded(theme.corner.min(20.0)), if count == 0 { tr!("Pick titles") } else { tr!("%lld picked", count = count) });
        let line = hstack(4.0, els![
            style().button({ let taps = taps.clone(); move || taps() }, text(if all { tr!("None") } else { tr!("All") })).disabled(!self.is_whole),
            spacer(0.0),
            rolling(words, Some(count)).lettering(15.0, SemiBold).fg(theme.muted).line_limit(1).minimum_scale_factor(0.7),
            spacer(0.0),
            core.gives_sources().then(|| icon_button(tr!("Add to queue"), Icon::Rows, 24.0, queue).disabled(off).opacity(seen)),
            icon_button(if are_seen { tr!("Mark as not watched") } else { tr!("Mark as watched") }, if are_seen { Icon::Eyeoff } else { Icon::Eye }, 24.0, mark).disabled(off).opacity(seen),
            style().button({ let removes = removes.clone(); move || removes() }, text(tr!("Remove"))).disabled(count == 0).accessibility_label(tr!("Remove from library")),
        ]);
        // The keys belong to the search field while someone types.
        let keys = if self.kept.is_focused.get() { empty() } else {
            let is_whole = self.is_whole;
            // The heading has the button for the way out.
            empty().on_shortcut(Shortcut::new(Key::Escape), move || is_done()).on_shortcut(Shortcut::ctrl('a'), move || if is_whole { taps() }).on_shortcut(Shortcut::new(Key::Delete), move || removes())
        };
        line.background(keys).fg(theme.text).pad_x(10.0).pad_y(6.0).back(theme.sheet, shape.clone()).overlay(shape.border(theme.line, 1.0).allows_hit_testing(false)).max_width_at(460.0, H::Center)
            .pad_x(measures.margin()).pad_bottom(24.0).text_up_to(TextSize::ACCESSIBILITY1)
            .dialog(asks.bind(), move || {
                let remove = remove.clone();
                Dialog::new(tr!("Remove %@ from your library?", tr!("%lld titles", count = count))).button(tr!("Remove"), ButtonRole::Destructive, move || remove()).button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
    }
}

// MARK: Before it is opened

/// The library is ready before it is opened for the first time, with the pictures that are seen first.
#[track_caller]
pub fn warms_library() -> El {
    part(|cx| {
        let (theme, measures, scale) = (cx.theme(), cx.measures(), cx.display_scale());
        // Not while a film plays, which needs the connection for itself.
        let is_free = Core::shared().phase.get() == Phase::Ready && !Stage::shared().covers();
        empty().task_id(is_free, move || {
            let cut = Cut::artwork(PosterGrid::of(&measures, &theme).poster, ArtShape::Poster, scale, point(0.5, 0.5), &theme);
            async move {
                if !is_free { return }
                for title in Words::warm(Core::shared()).await {
                    if let Some(address) = TitlePictures::shared().search(&WantedPicture::new(&TitleRef::from(&title), PictureKind::Poster)).address { Pictures::shared().picture(&address, cut.clone(), Haste::Low).await; }
                }
            }
        })
    })
}
