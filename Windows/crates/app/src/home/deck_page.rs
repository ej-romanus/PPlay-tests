//! "What shall I watch?": one title at a time as a large card that one swipes away, keeps or opens. Nothing here moves by itself.

use std::cell::Cell;
use std::sync::Arc;

use pplay_logic::home::{DeckEnd, DeckPage as Table, DeckPlace, DeckSide, DeckSwipe, HomeFeatured, HomeShelf};
use rustc_hash::FxHashMap;

use crate::prelude::*;

pub struct DeckPage { pub is_on_screen: bool }

impl View for DeckPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, is_on_screen, page) = (Core::shared(), self.is_on_screen, (*cx.keep(|| Table::new(Core::shared()))).clone());
        let (measures, is_still, tints) = (cx.measures(), cx.reduces_motion(), cx.state(FxHashMap::<String, Tone>::default));
        let (place, front) = (DeckPlace::new(&measures), page.deck.with(|deck| deck.front().cloned()));
        let acts = Acts { page: page.clone(), is_still };
        let content = if front.is_none() && page.flying.with(Vec::is_empty) { els![page.has_looked.get().then(|| nothing(&page).pad_top(60.0)), spacer(0.0)] } else {
            els![cards(&acts, place, &measures), buttons(&acts, front.as_ref()).max_width_at(420.0, H::Center).height(DeckPlace::BUTTONS), spacer(0.0)]
        };
        let table: Vec<String> = page.deck.with(|deck| deck.table().map(|title| title.id.clone()).collect());
        let (tint, about) = (front.as_ref().and_then(|front| tints.with(|tints| tints.get(&front.id).copied()).or_else(|| Pictures::shared().known_tint(front.poster.as_ref()))), core.about.with(Arc::as_ptr) as usize);
        let rows = HomeShelf::shared().rows().iter().filter(|row| !row.items.is_empty()).count();
        let (fills, learns, asks, posters) = (page.clone(), page.clone(), page.clone(), page.clone());
        vstack(0.0, els![head(&acts, &measures), content]).pad_top(measures.top()).fill_all(Align::TOP)
            .background(Ground { tint, is_on_screen }.el())
            .background(if is_on_screen && front.is_some() { keys(&acts) } else { empty() })
            // Home may still have been loading.
            .on_change_initial(rows, move |_, _| fills.fill())
            // What is known already came for another page, and wouldn't come again.
            .on_change_initial((about, table.clone(), is_on_screen), move |_, (_, _, is_on_screen)| { learns.learn(*is_on_screen); if *is_on_screen { asks.ask() } })
            .task_id(table, move || {
                let page = posters.clone();
                async move {
                    let titles: Vec<Poster> = page.deck.peek_with(|deck| deck.table().cloned().collect());
                    for title in titles {
                        let Some(poster) = title.poster.filter(|_| tints.peek_with(|tints| !tints.contains_key(&title.id))) else { continue };
                        if let Some(tint) = Pictures::shared().tint(&poster).await { tints.update(|tints| { tints.insert(title.id, tint); }) }
                    }
                }
            })
            .escapes(Some(Rc::new(|| Places::shared().go_back())), is_on_screen)
    }
    fn same(&self, other: &Self) -> bool { self.is_on_screen == other.is_on_screen }
}

/// What the page does.
#[derive(Clone)]
struct Acts { page: Rc<Table>, is_still: bool }

impl Acts {
    fn moved(&self, act: impl FnOnce()) { if self.is_still { act() } else { with_animation(Animation::ease_out(0.28), act) } }
    fn take(&self, side: DeckSide) { self.moved(|| { self.page.take(side); }); self.read_next() }
    fn undo(&self) { self.moved(|| self.page.undo()); self.read_next() }
    fn play(&self, title: &Poster) { Stage::shared().play(&TitleRef::from(title), PlayWishes::default(), Core::shared()) }

    /// Whoever hears the page is told of the card that is in front now.
    fn read_next(&self) {
        if !MainWindow::shared().system().reads_aloud { return }
        let page = self.page.clone();
        spawn(async move {
            millis(400).await;
            if let Some(name) = page.deck.peek_with(|deck| deck.front().map(|front| front.name.clone())) { announce(&name) }
        });
    }
}

// MARK: What is on it

fn head(acts: &Acts, measures: &Measures) -> El {
    let (can_undo, undoes) = (!acts.page.deck.with(|deck| deck.gone().is_empty()), acts.clone());
    let name = tr!("What shall I watch?");
    hstack(4.0, els![
        text(name.as_str()).title_lettering_for(26.0, &name).line_limit(1).minimum_scale_factor(0.6).says(Says { role: Some(Role::Heading), ..Says::default() }),
        spacer(8.0),
        icon_button(tr!("Undo"), Icon::Turn, 24.0, move || undoes.undo()).opacity(if can_undo { 1.0 } else { 0.0 }).disabled(!can_undo).accessibility_hint(tr!("Brings the last title back")).animation(Animation::ease_out(0.15), can_undo),
    ]).text_up_to(TextSize::XXX_LARGE).height(DeckPlace::HEAD).pad_x(measures.margin())
}

/// Only the one in front moves with a hand. When it goes, the others move up, and their pictures have been there for a while.
fn cards(acts: &Acts, place: DeckPlace, measures: &Measures) -> El {
    let (page, core) = (&acts.page, Core::shared());
    let (table, flying, back): (Vec<Poster>, _, _) = (page.deck.with(|deck| deck.table().cloned().collect()), page.flying.get(), page.back.get());
    let front = table.first().map(|front| front.id.clone());
    let out = flying.iter().map(|one| &one.title).filter(|title| !table.iter().any(|one| one.id == title.id));
    let saved = |id: &str| core.saved.with(|saved| saved.contains(id));
    let all = for_each(out.chain(table.iter()), |title| title.id.clone(), |title| {
        let (depth, is_front) = (table.iter().position(|one| one.id == title.id).unwrap_or(0), front.as_ref() == Some(&title.id));
        let out = if is_front { None } else { flying.iter().find(|one| one.title.id == title.id) };
        // One that comes back flies in from outside, and nothing shines through it on its way.
        let from = back.as_ref().filter(|back| back.title.id == title.id).map(|back| back.side);
        DeckCard {
            title: title.clone(), about: page.known.with(|known| known.get(&title.id).cloned()), is_kept: out.map_or_else(|| saved(&title.id), |out| out.was_kept), size: place.card, window: measures.window.w, depth,
            gone: out.map(|out| out.side), from, can_play: core.gives_sources(), acts: acts.clone(),
        }.el().accessibility_hidden(!is_front).allows_hit_testing(is_front).z_index(if out.is_none() { -(depth as f64) } else { 1.0 })
            .transition(if from.is_some() && !acts.is_still { Transition::Apart { coming: Rc::new(Transition::Identity), going: Rc::new(Transition::Opacity) } } else { Transition::Opacity })
    });
    zstack(all).frame(place.card.w, place.card.h).pad_top(6.0).pad_bottom(DeckPlace::BEHIND + 6.0)
}

fn buttons(acts: &Acts, front: Option<&Poster>) -> El {
    let (core, left, right, plays) = (Core::shared(), acts.clone(), acts.clone(), acts.clone());
    let is_kept = front.is_some_and(|front| core.saved.with(|saved| saved.contains(&front.id)));
    hstack(0.0, els![
        deck_button(Table::word(DeckSide::Left, is_kept), Icon::Close, false, move || left.take(DeckSide::Left)),
        core.gives_sources().then(|| deck_button(tr!("Play"), Icon::Play, true, move || if let Some(front) = plays.page.deck.peek_with(|deck| deck.front().cloned()) { plays.play(&front) })),
        deck_button(Table::word(DeckSide::Right, is_kept), if is_kept { Icon::Check } else { Icon::Plus }, false, move || right.take(DeckSide::Right)),
    ]).align(V::Top).disabled(front.is_none()).text_up_to(TextSize::XXX_LARGE)
}

/// A disc with a word below it.
#[track_caller]
fn deck_button(words: String, show: Icon, is_main: bool, act: impl Fn() + 'static) -> El {
    let act: Act = Rc::new(act);
    part(move |cx| {
        let (theme, act) = (cx.theme(), act.clone());
        let edge = if is_main { theme.main_edge() } else { Some(theme.line) };
        let sign = changing_icon(show, 24.0).fg(if is_main { theme.on_main() } else { theme.text }).frame(56.0, 56.0);
        let disc = if is_main { sign.back(theme.main_back(), Shape::Circle) } else { sign.back(theme.surface, Shape::Circle) };
        vstack(7.0, els![
            match edge { Some(edge) => disc.overlay(Shape::Circle.border(edge, if is_main { 2.0 } else { 1.0 })), None => disc },
            text(words.as_str()).lettering(13.0, SemiBold).line_limit(1).minimum_scale_factor(0.7).fg(theme.text),
        ]).fill_width(H::Center).content_shape(Shape::RECT).press_button(move || act())
    })
}

fn nothing(page: &Rc<Table>) -> El {
    let ((title, words, has_more), deals) = (page.nothing(), page.clone());
    let style = |look: ButtonLook| ThemeButton::new(look).height(50.0).fills();
    notice(Icon::Cards, title, words, els![
        has_more.then(|| style(ButtonLook::Main).button(move || with_animation(Animation::ease_out(0.2), || deals.deal()), text(tr!("Show more titles")))),
        style(if has_more { ButtonLook::Quiet } else { ButtonLook::Main }).button(|| Places::shared().leave_deck(), text(tr!("Back to Home"))),
    ]).pad_x(24.0)
}

/// The colour of the card in front, as on a title's page. It never changes while a card is under a hand.
#[derive(PartialEq)]
struct Ground { tint: Option<Tone>, is_on_screen: bool }

impl View for Ground {
    fn body(&self, _: &mut Cx) -> El {
        let theme = Look::shared().theme(self.tint);
        fill(pplay_ui::linear(&[theme.glow.color(), theme.background.color(), theme.background.color()], Unit::TOP, Unit::BOTTOM)).animation(Motion::FADE, self.tint)
            // The bars have it too.
            .on_change_initial((self.is_on_screen, self.tint), |_, (is_on_screen, tint)| if *is_on_screen { let look = Look::shared(); look.tint.set(*tint); look.is_past_glow.set(false) })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// For a keyboard. The arrows are there only while this page is.
fn keys(acts: &Acts) -> El {
    let (left, right, plays, undoes) = (acts.clone(), acts.clone(), acts.clone(), acts.clone());
    part(move |cx| {
        let (left, right, plays, undoes) = (left.clone(), right.clone(), plays.clone(), undoes.clone());
        let front = { let page = plays.page.clone(); move || page.deck.peek_with(|deck| deck.front().cloned()) };
        let (shows, open): (_, OpenTitle) = (front.clone(), (*cx.env(&OPEN_TITLE)).clone());
        let opens = { let open = open.clone(); move || if let Some(front) = shows() { open.open(TitleRef::from(&front), None) } };
        let enters = opens.clone();
        empty().on_shortcut(Shortcut::new(Key::Left), move || left.take(DeckSide::Left))
            .on_shortcut(Shortcut::new(Key::Right), move || right.take(DeckSide::Right))
            .on_shortcut(Shortcut::new(Key::Up), opens)
            .on_shortcut(Shortcut::new(Key::Enter), move || if !pplay_base::untracked(|| Core::shared().gives_sources()) { enters() } else if let Some(front) = front() { plays.play(&front) })
            .on_shortcut(Shortcut::ctrl('z'), move || undoes.undo())
    })
}

// MARK: A card

/// The large poster on a card. By itself, so that a hand that moves the card doesn't make it anew.
#[derive(PartialEq)]
struct DeckPoster { title: TitleRef, size: Size }

impl View for DeckPoster {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, small, scale, title) = (cx.theme(), cx.measures().poster(), cx.display_scale(), &self.title);
        // The small one that Home showed, for as long as the large one isn't there.
        let before = Pictures::shared().ready(title.poster.as_ref(), &Cut::artwork(small, ArtShape::Poster, scale, point(0.5, 0.5), &theme)).map(|_| PageOrigin {
            area: rect(0.0, 0.0, small.w, small.h), art: TitlePicture::new(title.clone(), small).el(), corner: theme.poster_corner, poster: title.poster.clone(), title: None, is_still: false, tint: None,
        });
        // What is cut off lies under the words.
        TitlePicture::new(title.clone(), self.size).shape(ArtShape::Card).anchor(Unit::TOP).before(before).el()
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// One of the cards. It has its own movement, so nothing else of the page is worked out again while a hand moves it.
struct DeckCard {
    title: Poster,
    about: Option<Arc<About>>,
    is_kept: bool,
    size: Size,
    /// How wide the window is.
    window: f64,
    /// 0 in front.
    depth: usize,
    /// It is on its way out to this side.
    gone: Option<DeckSide>,
    /// The side that it comes back from.
    from: Option<DeckSide>,
    can_play: bool,
    acts: Acts,
}

const RETURNS: Animation = Animation::spring(0.35, 0.15);

/// Of one card.
#[derive(Clone)]
struct Moving {
    moved: State<Point>,
    is_pale: State<bool>,
    /// Where it is while it moves by itself, for the hand that catches it.
    shown: Rc<Cell<Point>>,
    /// Where the hand that is on it took hold of it. `None` while there is none.
    caught: Rc<Cell<Option<Point>>>,
    speed: Rc<Cell<Size>>,
    place: CardPlace,
}

impl Moving {
    fn let_go(&self) { with_animation(RETURNS, || self.moved.set(point(0.0, 0.0))) }
}

impl View for DeckCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, is_still, nowhere) = (cx.theme(), self.size, cx.reduces_motion(), point(0.0, 0.0));
        let start = self.from.map(|side| DeckSwipe::exit(side, size.w, self.window, Size::default(), Size::default())).map_or(nowhere, |far| point(far.w, far.h));
        let moving = Moving {
            moved: cx.state(|| start), is_pale: cx.state(|| false), shown: (*cx.keep(|| Rc::new(Cell::new(start)))).clone(), caught: (*cx.keep(Rc::<Cell<Option<Point>>>::default)).clone(), speed: (*cx.keep(Rc::<Cell<Size>>::default)).clone(),
            place: (*cx.keep(CardPlace::default)).clone(),
        };
        let open: OpenTitle = (*cx.env(&OPEN_TITLE)).clone();
        let (title, corner, place) = (TitleRef::from(&self.title), theme.card_corner(), moving.place.clone());
        let opens: Act = { let title = title.clone(); Rc::new(move || {
            let origin = place.area().map(|area| PageOrigin {
                area, art: TitlePicture::new(title.clone(), size).shape(ArtShape::Card).el(), corner, poster: title.poster.clone(), title: None, is_still: false, tint: PageOrigin::tint_of(title.poster.as_ref(), Look::shared()),
            });
            open.open(title.clone(), origin)
        }) };
        let glance = HomeFeatured { title: title.clone(), about: self.about.clone(), kept: None };
        let (shape, edge) = (Shape::circular(corner), theme.poster_border.map_or((theme.line, 1.0), |border| (border.tone, border.width)));
        let across = moving.moved.get().x;
        let card = zstack(els![
            DeckPoster { title, size }.el().tells_place(),
            shape.clone().inset(-0.5).fill(theme.poster_fade().fill()),
            self.words(&glance, &theme),
            self.promise(across, is_still, &theme),
        ]).align(Align::BOTTOM).frame(size.w, size.h).overlay(shape.border(edge.0, edge.1).allows_hit_testing(false))
            // It goes pale as one thing, or the poster's own title would show through the shade.
            .grouped().env(&CARD_PLACE, Some(moving.place.clone())).content_shape(Shape::RECT);
        let card = card.on_drag(DragSpec::after(0.0).global(), self.hand(&moving, is_still, opens.clone()));
        let card = if is_still { card } else {
            let (card, moved, shown) = (card.rotation_at(DeckSwipe::turn(across), Unit::BOTTOM), moving.moved.get(), moving.shown.clone());
            moving_by(moved, move |now| { shown.set(now); card.clone().offset(now.x, now.y) })
        };
        let (down, scale) = Table::behind(self.depth);
        let (appears, goes, window) = (moving.clone(), moving.clone(), self.window);
        let (names, keeps, leaves, plays) = (Table::word(DeckSide::Right, self.is_kept), self.acts.clone(), self.acts.clone(), (self.acts.clone(), self.title.clone()));
        let mut actions: Vec<(Rc<str>, Act)> = vec![(names.into(), Rc::new(move || keeps.take(DeckSide::Right))), (tr!("Not tonight").into(), Rc::new(move || leaves.take(DeckSide::Left)))];
        if self.can_play { actions.push((tr!("Play").into(), Rc::new(move || plays.0.play(&plays.1)))) }
        let label = std::iter::once(self.title.name.clone()).chain(glance.facts()).chain(glance.story()).collect::<Vec<_>>().join(", ");
        card.frame(size.w, size.h).scale_at(scale, Unit::BOTTOM).offset(0.0, down).opacity(if moving.is_pale.get() { 0.0 } else { 1.0 })
            .on_appear(move || if appears.moved.peek() != nowhere { appears.let_go() })
            .on_change(self.gone, move |_, gone| {
                let Some(gone) = *gone else { return with_animation(RETURNS, || { goes.moved.set(nowhere); goes.is_pale.set(false) }) };
                with_animation(Animation::ease_out(0.28), || if is_still { goes.is_pale.set(true) } else {
                    let from = goes.moved.peek();
                    let far = DeckSwipe::exit(gone, size.w, window, pplay_ui::size(from.x, from.y), goes.speed.get());
                    goes.moved.set(point(far.w, far.h))
                })
            })
            .says(Says { label: Some(label.into()), role: Some(Role::Button), is_whole: true, actions: actions.into(), ..Says::default() })
    }
}

#[track_caller]
fn moving_by(moved: Point, make: impl Fn(Point) -> El + 'static) -> El { moving(&[moved.x, moved.y], move |now| make(point(now[0], now[1]))) }

impl DeckCard {
    /// Each has its room from the start, so nothing moves when more is known.
    fn words(&self, glance: &HomeFeatured, theme: &Theme) -> El {
        let logo = glance.about.as_ref().and_then(|about| about.logo.clone()).or_else(|| self.title.logo.clone());
        let (facts, imdb, story) = (glance.facts(), glance.imdb(), glance.story());
        vstack(10.0, els![
            TitleName::new(self.title.name.as_str(), logo, 34.0, self.size.w - 40.0).centred(true),
            zstack(els![text(" ").lettering(15.0, Regular), (!facts.is_empty() || imdb.is_some()).then(|| Facts { facts, imdb, metacritic: None })]),
            text(story.unwrap_or_else(|| " ".to_owned())).lettering(14.0, Medium).line_room(2).text_align(H::Center),
        ]).fg(theme.hero_text).text_up_to(TextSize::X_LARGE).pad_x(20.0).pad_bottom(20.0)
    }

    /// What letting go will do. Each side has its word from the start, so that one never sees the other's on the way.
    fn promise(&self, across: f64, is_still: bool, theme: &Theme) -> El {
        let side = self.gone.or(if across > 0.0 { Some(DeckSide::Right) } else if across < 0.0 { Some(DeckSide::Left) } else { None });
        let seen = if is_still { 0.0 } else { DeckSwipe::word(across) };
        let word = |of: DeckSide, tone: Tone, ground: Tone| {
            text(Table::word(of, self.is_kept)).lettering(19.0, Bold).fg(tone).line_limit(1).minimum_scale_factor(0.7).pad_x(18.0).height(46.0).back(ground, Shape::Capsule).opacity(if side == Some(of) { seen } else { 0.0 })
        };
        zstack(els![word(DeckSide::Right, theme.on_accent, theme.accent), word(DeckSide::Left, Tone::WHITE, Tone::BLACK.opacity(0.8))]).pad_x(16.0).pad_top(26.0).fill_all(Align::TOP).allows_hit_testing(false)
    }

    /// It follows from the first point on. What hardly moved was a click.
    fn hand(&self, moving: &Moving, is_still: bool, open: Act) -> impl Fn(Drag) + 'static + use<> {
        let (moving, gone, width, acts) = (moving.clone(), self.gone, self.size.w, self.acts.clone());
        move |drag| {
            if gone.is_some() { return }
            if drag.phase == DragPhase::Cancelled { moving.caught.set(None); return moving.let_go() }
            // It may have been on its way back when the hand took it.
            let from = moving.caught.get().unwrap_or_else(|| moving.shown.get());
            let now = point(from.x + drag.dx, from.y + drag.dy);
            if drag.phase != DragPhase::Ended { moving.caught.set(Some(from)); return moving.moved.set(now) }
            moving.caught.set(None);
            if drag.dx.abs() < Table::TAP && drag.dy.abs() < Table::TAP { moving.let_go(); return open() }
            // Without movement the buttons lead.
            if is_still { return moving.moved.set(point(0.0, 0.0)) }
            let speed = size(drag.speed.x, drag.speed.y);
            match DeckSwipe::end(size(now.x, now.y), speed, width) {
                DeckEnd::Back => moving.let_go(),
                DeckEnd::Open => { open(); moving.let_go() }
                DeckEnd::Away(side) => { moving.speed.set(speed); acts.take(side) }
            }
        }
    }
}

pub trait LeadsToDeck {
    /// Leads to the stack from the end of Home's first row head, where there is room for a word.
    fn leads_to_deck(self, is_first: bool) -> El;
}

impl LeadsToDeck for El {
    #[track_caller]
    fn leads_to_deck(self, is_first: bool) -> El {
        if !is_first { return self }
        self.overlay_at(Align::TOP_TRAILING, part(|cx| {
            let measures = cx.measures();
            if !measures.has_top_bar() { return empty() }
            // In line with the row's name, which has less room above it.
            word_button(tr!("What shall I watch?"), 15.0, || Places::shared().open_deck()).pad_trailing(measures.margin()).offset(0.0, -11.0)
        }))
    }
}
