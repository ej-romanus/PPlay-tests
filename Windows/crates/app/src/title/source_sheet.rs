//! Every source of a film or episode, in a card in the middle of the window.
//!
//! The Swift app can also collect frames for training from here, which only whoever makes its HDR needs. That tool isn't on Windows.

use std::cell::RefCell;

use pplay_logic::downloads::Downloads;
use crate::prelude::*;
use crate::title::SourceRow;
use pplay_logic::title::{GivenUp, SheetAct, SheetLine, SheetNotice, SheetStart, SourceSheet as Listed, SourceWish};

/// Every source of a film or episode: `page.source_sheet(bind, move || SourceSheet { … })`.
#[derive(Clone)]
pub struct SourceSheet {
    pub title: TitleRef,
    /// `None` for a film whose own id is all there is.
    pub video: Option<String>,
    pub about: FilmAbout,
    /// Without it the list doesn't offer to add an add-on.
    pub open_addons: Option<Act>,
    /// "Comes out on March 14", for what nobody can have yet.
    pub coming: Option<String>,
    /// What plays now, for the list over the player.
    pub playing: Option<SourceChoice>,
    /// What was tried there.
    pub given_up: GivenUp,
    /// Without it no source can be downloaded from here. The player has none.
    pub download: Option<Rc<dyn Fn(SourceChoice)>>,
}

impl SourceSheet {
    pub fn new(title: TitleRef, video: Option<String>, about: FilmAbout) -> SourceSheet {
        SourceSheet { title, video, about, open_addons: None, coming: None, playing: None, given_up: GivenUp::default(), download: None }
    }

    /// Of the card. A film can have two hundred sources, so it is as high as there is room for.
    pub fn size(measures: &Measures) -> Size {
        let letters = measures.letters();
        size((640.0 * letters).min(measures.window.w - 80.0).max(480.0), (860.0 * letters).min(measures.window.h - 120.0).max(480.0))
    }
}

pub trait ShowsSources {
    /// Shows the list of sources over the page for as long as `is` says so.
    fn source_sheet(self, is: Bind<bool>, make: impl Fn() -> SourceSheet + 'static) -> El;
}

impl ShowsSources for El {
    #[track_caller]
    fn source_sheet(self, is: Bind<bool>, make: impl Fn() -> SourceSheet + 'static) -> El {
        let (page, make) = (self, Rc::new(make));
        part(move |cx| {
            let (size, make, close) = (SourceSheet::size(&cx.measures()), make.clone(), is.clone());
            page.clone().sheet(is.clone(), size, move || {
                let (sheet, close) = (make(), close.clone());
                let tint = Pictures::shared().known_tint(sheet.title.poster.as_ref().or(sheet.about.poster.as_ref()));
                SheetBody { sheet, close }.el().themed(tint)
            })
        })
    }
}

/// How the list goes, and what is done once it has gone: the player can't come up before.
struct Leaving { close: Bind<bool>, afterwards: RefCell<Option<Act>> }

impl Leaving {
    fn close(&self) { with_animation(Animation::ease_out(0.14), || self.close.set(false)) }
    fn leave(&self, next: Act) { *self.afterwards.borrow_mut() = Some(next); self.close() }
}

const EDGE: f64 = 28.0;

struct SheetBody { sheet: SourceSheet, close: Bind<bool> }

impl View for SheetBody {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let listed = (*cx.keep(|| {
            let sheet = &self.sheet;
            let here = TitleRef { video: sheet.video.clone(), ..sheet.title.clone() };
            Listed::new(Core::shared(), SheetStart {
                title: sheet.title.clone(), video: sheet.video.clone(), about: sheet.about.clone(), coming: sheet.coming.clone(), playing: sheet.playing.clone(), given_up: sheet.given_up.clone(),
                can_download: sheet.download.is_some(), can_add_addons: sheet.open_addons.is_some(),
            }, move || Downloads::shared().finished(&here).is_some())
        })).clone();
        let leaving = cx.keep(|| Leaving { close: self.close.clone(), afterwards: RefCell::default() });
        let gone = leaving.clone();
        let hint = listed.hint(true).map(|hint| text(hint).lettering(13.0, Regular).fg(theme.muted).pad_x(EDGE));
        let has_some = listed.shown.with(|shown| !shown.all().is_empty());
        let content = match listed.nothing() {
            Some(notice) => els![nothing(&listed, &leaving, notice, self.sheet.open_addons.clone())],
            None => els![hint, has_some.then(|| Chips { listed: listed.clone() }), List { listed: listed.clone(), leaving: leaving.clone(), sheet: self.sheet.clone() }],
        };
        vstack(14.0, els![Head { listed, leaving, can_download: self.sheet.download.is_some() }.el().pad_x(EDGE), content]).align(H::Leading).pad_top(22.0).fill_all(Align::TOP).fg(theme.text)
            .background(color(theme.sheet)).on_disappear(move || { let next = gone.afterwards.take(); if let Some(next) = next { next() } })
    }
    // Everything it is opened with stays as it is.
    fn same(&self, _: &Self) -> bool { true }
}

// MARK: Its parts

struct Head { listed: Rc<Listed>, leaving: Rc<Leaving>, can_download: bool }

impl View for Head {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, listed, leaving) = (cx.theme(), &self.listed, self.leaving.clone());
        let quiet = |words: String| text(words).lettering(14.0, Regular).fg(theme.muted);
        let subject = listed.subject();
        let plays_download = listed.plays_download.get();
        debug_assert!(self.can_download || !plays_download);
        hstack(12.0, els![
            vstack(2.0, els![
                text(tr!("Choose a source")).lettering(23.0, Bold).tracking(-0.23).says(Says { role: Some(Role::Heading), ..Says::default() }),
                (!subject.is_empty()).then(|| text(subject).lettering(15.0, SemiBold).line_limit(1)),
                listed.count().map(quiet),
                listed.limit_words().map(quiet),
                if plays_download { Some(quiet(tr!("Play takes your download."))) } else if listed.stays_with_last() { Some(staying(listed, &quiet)) } else { None },
            ]).align(H::Leading).fill_width(H::Leading),
            icon_button_on(tr!("Close"), Icon::Close, 22.0, Some(theme.surface), move || leaving.close()),
        ]).align(V::Top)
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.listed, &other.listed) }
}

fn staying(listed: &Rc<Listed>, quiet: &dyn Fn(String) -> El) -> El {
    let words = || quiet(tr!("Play stays with the source used before."));
    let button = || { let listed = listed.clone(); word_button(tr!("Always take the best"), 14.0, move || listed.takes_the_best()) };
    fits(Some(Axis::Across), els![hstack(10.0, els![words().fixed_size(), button().fixed_size()]), vstack(0.0, els![words(), button()]).align(H::Leading)])
}

struct Chips { listed: Rc<Listed> }

impl View for Chips {
    fn body(&self, _: &mut Cx) -> El {
        let (listed, now) = (&self.listed, self.listed.part.get());
        let new = listed.new_above().map(|words| { let listed = listed.clone(); chip(words, false, move || listed.sort_again()) });
        let parts = for_each(listed.parts(), |part| part.0.raw(), |(part, name, is_empty)| {
            let listed = listed.clone();
            chip(name, part == now, move || listed.choose_part(part)).disabled(is_empty).opacity(if is_empty { 0.45 } else { 1.0 })
        });
        let has_wishes = listed.shown.with(|shown| shown.all().len() > 2);
        let row = hstack(6.0, els![new, parts, has_wishes.then(|| wish_menu(listed.clone()))]);
        with_arrows(scroll(Axis::Across, row).margins(Insets::new(0.0, EDGE, 0.0, EDGE)).no_bar(), 32.0).fixed(false, true)
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.listed, &other.listed) }
}

/// The order, and what to leave out.
#[track_caller]
fn wish_menu(listed: Rc<Listed>) -> El {
    let shown = listed.clone();
    menu(move || wishes(&listed), move |cx, is_open| {
        let name = shown.wish.with(SourceWish::name);
        let words = name.clone().unwrap_or_else(|| tr!("Sort and filter"));
        PlainPress::PRESS.face(cx, ChipFace::new(words).on(name.is_some()).icon(Icon::Updown).el(), is_open).says(Says {
            label: Some(tr!("Sort and filter").into()), value: Some(name.unwrap_or_else(|| tr!("As usual")).into()), role: Some(Role::Button), is_whole: true, ..Says::default()
        })
    })
}

fn wishes(listed: &Rc<Listed>) -> Vec<MenuItem> {
    let (wish, shown) = (listed.wish.peek(), listed.shown.peek());
    let change = |change: fn(&mut SourceWish)| { let listed = listed.clone(); move || listed.wish.update(change) };
    let mut items = vec![MenuItem::header(tr!("Order"))];
    let orders = listed.clone();
    items.extend(choices(&shown.orders(), &wish.order, |order| order.name(), move |order| orders.wish.update(|wish| wish.order = order)));
    if shown.has_both_pictures() || wish.needs_hdr {
        items.push(MenuItem::Divider);
        items.push(MenuItem::new(tr!("Only HDR and Dolby Vision"), change(|wish| wish.needs_hdr = !wish.needs_hdr)).on(wish.needs_hdr));
    }
    let addons: Vec<Option<String>> = shown.addons().into_iter().map(|addon| Some(addon.to_owned())).collect();
    if !addons.is_empty() {
        let (all, listed) = ([vec![None], addons].concat(), listed.clone());
        items.extend([MenuItem::Divider, MenuItem::header(tr!("Add-on"))]);
        items.extend(choices(&all, &wish.addon, |addon| addon.clone().unwrap_or_else(|| tr!("Every add-on")), move |addon| listed.wish.update(|wish| wish.addon = addon.clone())));
    }
    items
}

struct List { listed: Rc<Listed>, leaving: Rc<Leaving>, sheet: SourceSheet }

impl View for List {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, listed) = (cx.theme(), &self.listed);
        let (choices, taken, is_empty) = (listed.rows(), listed.taken(), listed.shown.with(|shown| shown.all().is_empty()));
        let (has_shared, first) = (choices.iter().any(|one| one.facts.is_torrent), choices.first().map(|one| one.id().to_owned()));
        let before = if is_empty { Some(blanks()) } else if choices.is_empty() { Some(nothing_fits(listed, &theme)) } else { None };
        let rows = for_each(choices, |one| one.id().to_owned(), |choice| {
            let marks = listed.marks(&choice, taken.as_deref());
            Line { is_first: first.as_deref() == Some(choice.id()), row: SourceRow { did_not_open: listed.did_not_open(&choice), marks, is_wide: true, choice }, listed: listed.clone(), leaving: self.leaving.clone(), sheet: self.sheet.clone() }.el()
        });
        let remark = |words: String| text(words).lettering(14.0, Regular).fg(theme.muted).pad_top(14.0);
        let content = lazy_vstack(0.0, els![
            before, rows,
            has_shared.then(|| remark(Listed::torrent_words())),
            listed.hint(false).map(remark),
            silent(listed, &theme, !is_empty),
        ]).align(H::Leading).pad_x(EDGE).pad_bottom(34.0);
        // Another part of the list starts at its top, and so does another order.
        scroll(Axis::Down, content).no_bar().el().id((listed.part.get().raw(), listed.wish.with(|wish| wish.order), listed.top.get()))
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.listed, &other.listed) }
}

/// A source that plays, with the line above it.
struct Line { row: SourceRow, is_first: bool, listed: Rc<Listed>, leaving: Rc<Leaving>, sheet: SourceSheet }

impl View for Line {
    fn body(&self, _: &mut Cx) -> El {
        let (choice, about) = (self.row.choice.clone(), self.sheet.about.clone());
        let act = { let (leaving, about) = (self.leaving.clone(), about.clone()); Rc::new(move |act: Option<SheetAct>| do_it(act, &leaving, &about)) };
        let (listed, tapped, tap) = (self.listed.clone(), choice.clone(), act.clone());
        let is_on = Listed::is_on(&choice);
        let (shown, leaving, sheet) = (self.listed.clone(), self.leaving.clone(), self.sheet.clone());
        let button = self.row.clone().el().press_button(move || tap(listed.tap(&tapped))).disabled(!is_on);
        let button = if Listed::plays(&choice) { button.context_menu(move || lines(&shown, &leaving, &sheet, &choice, &act)) } else { button };
        button.overlay_at(Align::TOP, if self.is_first { empty() } else { rule() })
    }
    fn same(&self, other: &Self) -> bool { self.is_first == other.is_first && self.row == other.row && Rc::ptr_eq(&self.listed, &other.listed) }
}

fn do_it(act: Option<SheetAct>, leaving: &Leaving, about: &FilmAbout) {
    match act {
        Some(SheetAct::Open(page)) => open_url(&page),
        Some(SheetAct::Play { source, title, keeps }) => {
            let about = about.clone();
            leaving.leave(Rc::new(move || Stage::shared().play_choice(&source, &title, ChoiceWishes { about: about.clone(), is_picked: true, keeps }, Core::shared())))
        }
        None => {}
    }
}

/// The menu of a source. Its badges are there in words, for whoever can't rest the pointer on one.
fn lines(listed: &Rc<Listed>, leaving: &Rc<Leaving>, sheet: &SourceSheet, choice: &SourceChoice, act: &Rc<impl Fn(Option<SheetAct>) + 'static>) -> Vec<MenuItem> {
    let is_instead = Downloads::shared().find(&sheet.title.id, Some(sheet.video.as_ref().unwrap_or(&sheet.title.id))).is_some();
    let (mut items, mut had_words) = (vec![], false);
    for line in listed.menu(choice, is_instead) {
        let (listed, choice, act) = (listed.clone(), choice.clone(), act.clone());
        if had_words && !matches!(line, SheetLine::Words(_)) { items.push(MenuItem::Divider) }
        had_words = matches!(line, SheetLine::Words(_));
        match line {
            SheetLine::Words(words) => items.push(MenuItem::new(words, || {}).disabled(true)),
            SheetLine::Play(name) => items.push(MenuItem::new(name, move || act(listed.pick(&choice, None))).icon(icon(Icon::Film, 18.0))),
            SheetLine::PlayFrom(name, other) => items.push(MenuItem::new(name, move || act(listed.pick(&choice, Some(&other))))),
            SheetLine::File(name) => items.extend([MenuItem::Divider, MenuItem::header(tr!("File")), MenuItem::new(name, || {}).disabled(true), MenuItem::Divider]),
            SheetLine::Download(name) => if let Some(download) = sheet.download.clone() {
                let leaving = leaving.clone();
                items.push(MenuItem::new(name, move || { let (download, choice) = (download.clone(), choice.clone()); leaving.leave(Rc::new(move || download(choice.clone()))) }).icon(icon(Icon::Drop, 18.0)))
            },
        }
    }
    items
}

fn nothing_fits(listed: &Rc<Listed>, theme: &Theme) -> El {
    let (all, has_wish) = (listed.clone(), listed.wish.with(|wish| wish.name().is_some()));
    vstack(4.0, els![text(listed.nothing_fits()).lettering(15.0, Regular).fg(theme.muted), has_wish.then(|| word_button(tr!("Show all of them"), 15.0, move || all.show_all()))]).align(H::Leading).pad_y(20.0)
}

fn blanks() -> El {
    vstack(0.0, (0..4).map(|place| hstack(14.0, els![
        title_blank(Some(64.0), 28.0).width_at(82.0, H::Leading),
        vstack(9.0, els![title_blank(Some(150.0), 15.0), title_blank(Some(190.0), 13.0)]).align(H::Leading),
    ]).min_height(74.0).id(place)).collect()).align(H::Leading)
}

/// The add-ons that failed, and a way to ask them again.
fn silent(listed: &Rc<Listed>, theme: &Theme, has_some: bool) -> Option<El> {
    let (words, again) = (listed.silent(), listed.clone());
    if words.is_empty() { return None }
    Some(vstack(4.0, els![
        words.into_iter().enumerate().map(|(at, words)| text(words).lettering(14.0, Regular).fg(theme.muted).id(at)).collect::<Vec<_>>(),
        word_button(tr!("Ask again"), 15.0, move || again.ask_again()),
    ]).align(H::Leading).fill_width(H::Leading).pad_top(14.0).overlay_at(Align::TOP, if has_some { rule() } else { empty() }))
}

fn nothing(listed: &Rc<Listed>, leaving: &Rc<Leaving>, what: SheetNotice, open_addons: Option<Act>) -> El {
    let (listed, leaving) = (listed.clone(), leaving.clone());
    geometry(move |area, _| {
        let button = |is_first: bool, words: String, act: Act| ThemeButton::new(if is_first { ButtonLook::Main } else { ButtonLook::Quiet }).height(50.0).fills().button(move || act(), text(words));
        let again = what.asks_again.then(|| { let listed = listed.clone(); button(what.words.icon != "calendar", tr!("Try again"), Rc::new(move || listed.ask_again())) });
        let add = open_addons.clone().filter(|_| what.adds_addon).map(|open| { let leaving = leaving.clone(); button(!what.asks_again, listed.add_words(), Rc::new(move || leaving.leave(open.clone()))) });
        let notice = notice(icon_of(what.words.icon), what.words.title.as_str(), what.words.text.as_str(), els![again, add]);
        scroll(Axis::Down, notice.pad_x(EDGE).pad_bottom(60.0).flex(Flexible { max_w: Some(INF), min_h: Some(area.size.h), ..flexible() })).el()
    })
}
