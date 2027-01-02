//! Everything in a public list, in its own order or by what a site thinks of it.

use std::sync::Arc;

use crate::library::poster_grid;
use crate::prelude::*;
use crate::search::{chip_row, grid_says};
use crate::title::{HasTitleMenu, Synopsis};
use pplay_logic::library::PosterGrid;
use pplay_logic::lists::{ListPage as Listing, ListState, ListedTitle, MdbFailure};

/// Everything in a public list, in its own order or by what a site thinks of it.
pub struct ListPage { pub list: TitleList, pub is_on_screen: bool }

impl View for ListPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, look, measures, is_still, is_on_screen) = (Core::shared(), Look::shared(), cx.measures(), cx.reduces_motion(), self.is_on_screen);
        let page = cx.keep(|| Listing::new(self.list.clone()));
        // Of the first poster, for the top of the page.
        let found = cx.state(|| None::<Tone>);
        let first = page.first_poster();
        let tint = found.get().or_else(|| Pictures::shared().known_tint(first.as_ref()));
        let name = page.list.with(|list| list.name.clone());
        let (reads, wants) = (page.clone(), first.clone());
        NamedPage {
            go_back: Some(Rc::new(|| Places::shared().go_back())), limit: Some(measures.grid()), glows: true,
            ..NamedPage::new(name, els![ListHead { page: page.clone() }, ListChoices { page: page.clone() }, ListContent { page: page.clone() }])
        }.el().themed(tint)
            .on_change_initial((is_on_screen, tint), move |_, (is_on_screen, tint)| if *is_on_screen { look.tint.set(*tint) })
            .task_id(first, move || {
                let first = wants.clone();
                async move {
                    // Another order has another first poster, but the page keeps its colour.
                    let Some(first) = first.filter(|_| found.peek().is_none()) else { return };
                    let tint = Pictures::shared().tint(&first).await;
                    with_animation(Motion::page(is_still), || found.set(tint));
                }
            })
            .task_id((is_on_screen, core.is_offline.get(), page.wish(), page.tries.get()), move || { let page = reads.clone(); async move { page.read(is_on_screen).await } })
    }
}

/// Above the titles.
struct ListHead { page: Rc<Listing> }

impl View for ListHead {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, facts, about) = (cx.theme(), self.page.facts(), self.page.list.with(|list| list.about.clone()));
        vstack(8.0, els![
            (!facts.is_empty()).then(|| text(facts).lettering(15.0, SemiBold).fg(theme.muted)),
            about.map(|about| Synopsis { text: about.into(), size: 16.0, lines: 3, opens_aside: false }.el().max_width(720.0)),
        ]).align(H::Leading).in_margins().pad_top(-8.0)
    }
}

struct ListChoices { page: Rc<Listing> }

impl View for ListChoices {
    fn body(&self, _: &mut Cx) -> El {
        let (page, hides_seen, kinds) = (&self.page, self.page.hides_seen.state(), self.page.kinds());
        let (order, chosen) = (page.order.state(), page.chosen.state());
        chip_row(els![
            self.keep(),
            (kinds.len() > 1).then(|| list_menu(tr!("Kind"), kinds, |kind| Listing::kind_name(*kind), page.kind(), move |kind| chosen.set(Some(kind)))),
            list_menu(tr!("Order"), page.orders(), |order| order.label(), order.get(), move |new| order.set(new)),
            chip(tr!("Hide what I’ve seen"), hides_seen.get(), move || hides_seen.update(|hides| *hides = !*hides)),
        ])
    }
}

impl ListChoices {
    fn keep(&self) -> El {
        let page = self.page.clone();
        part(move |cx| {
            let (theme, is_kept, toggles) = (cx.theme(), page.is_kept(), page.clone());
            ChipFace::new(if is_kept { tr!("Kept"; "list") } else { tr!("Keep this list") }).icon(if is_kept { Icon::Check } else { Icon::Library }).tone(theme.ink).el()
                .press_button(move || toggles.toggle_kept())
                .says(Says { label: Some(tr!("Keep this list").into()), hint: Some(tr!("It then stands on the first page of Search").into()), is_selected: is_kept.then_some(true), ..Says::default() })
        })
    }
}

/// The titles.
struct ListContent { page: Rc<Listing> }

impl View for ListContent {
    fn body(&self, _: &mut Cx) -> El {
        let (page, reader) = (&self.page, &self.page.reader);
        match reader.state() {
            ListState::Loading => self.grid(None),
            ListState::Showing => {
                let lines = page.lines(|| Core::shared().seen_titles());
                if page.has_seen_all(&lines) {
                    let hides_seen = page.hides_seen.state();
                    return told(Icon::Check, tr!("You’ve seen all of them"), tr!("Nothing is left in this list that you haven’t watched."), els![main(tr!("Show everything"), move || hides_seen.set(false))])
                }
                let again = page.clone();
                let stuck = reader.is_stuck().then(|| ThemeButton::new(ButtonLook::Quiet).height(48.0).button(move || more(&again), text(tr!("Try again"))).fill_width(H::Center));
                vstack(20.0, els![self.grid(Some(lines)), stuck]).align(H::Leading)
            }
            ListState::Empty => told(Icon::Film, tr!("Nothing here"), tr!("This list has nothing that PPlay can open."), vec![]),
            ListState::Failed(why) => self.lack(why),
        }
    }
}

/// The next ones. It goes on when the page is hidden.
fn more(page: &Rc<Listing>) { let page = page.clone(); spawn(async move { page.reader.more().await }); }

impl ListContent {
    fn grid(&self, lines: Option<Vec<usize>>) -> El { ListGrid { page: self.page.clone(), lines }.el() }

    fn lack(&self, why: MdbFailure) -> El {
        let is_offline = Core::shared().is_offline.get();
        let (lack, tries) = (Listing::lack(why, is_offline), self.page.tries.state());
        let show = match why {
            MdbFailure::NoKey => Icon::List,
            MdbFailure::Refused => Icon::Info,
            MdbFailure::UsedUp => Icon::Clock,
            MdbFailure::Unreachable => if is_offline { Icon::Cloud } else { Icon::Refresh },
        };
        let button = match lack.to_key { Some(name) => main(name, || Places::shared().open(SettingsStep::Ratings)), None => main(tr!("Try again"), move || tries.update(|tries| *tries += 1)) };
        told(show, lack.title, lack.text, els![button])
    }
}

#[track_caller]
fn main(name: String, act: impl Fn() + 'static) -> El { ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(act, text(name)) }

#[track_caller]
fn told(show: Icon, title: String, words: String, buttons: Vec<El>) -> El { notice(show, title, words, buttons).pad_x(24.0).pad_top(40.0) }

/// One of a few, in a menu.
#[track_caller]
pub fn list_menu<T: Clone + PartialEq + 'static>(what: String, options: Vec<T>, name: impl Fn(&T) -> String + 'static, now: T, set: impl Fn(T) + 'static) -> El {
    let (what, chosen) = (Rc::<str>::from(what), Rc::<str>::from(name(&now)));
    let (set, name) = (Rc::new(set), Rc::new(name));
    menu(move || {
        let (set, now) = (set.clone(), now.clone());
        choices(&options, &now.clone(), |one| name(one), move |one| if one != now { set(one) })
    }, move |cx, is_open| {
        PlainPress::PRESS.face(cx, ChipFace::new(chosen.clone()).opens().el(), is_open)
            .says(Says { label: Some(what.clone()), value: Some(chosen.clone()), role: Some(Role::Menu), is_whole: true, ..Says::default() })
    })
}

struct ListGrid {
    page: Rc<Listing>,
    /// Where those stand that are shown. `None` while they are on their way.
    lines: Option<Vec<usize>>,
}

impl View for ListGrid {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, page) = (cx.theme(), &self.page);
        let (grid, has_notes) = (PosterGrid::of(&cx.measures(), &theme), page.has_notes());
        hands_over(self.lines.is_some(), || {
            let (lines, titles, has_more) = (self.lines.as_deref().unwrap_or_default(), page.reader.titles(), page.reader.has_more() && !page.reader.is_stuck());
            // The next ones are asked for two lines before the end.
            let mark = Listing::mark(lines.len(), grid.columns, has_more).map(|at| lines[at]);
            let cards = for_each(lines.iter().copied(), |at| titles[*at].id.clone(), |at| {
                let (note, number) = (page.order.get().note(&titles[at]), page.is_numbered().then_some(at + 1));
                ListedCard { page: page.clone(), spoken: page.spoken(at + 1, &titles[at]), titles: titles.clone(), at, size: grid.poster, has_notes, note, number, is_mark: mark == Some(at) }.el()
            });
            let asks = page.clone();
            let end = has_more.then(|| color(Color::CLEAR).height(1.0).on_appear(move || more(&asks)).accessibility_hidden(true).id(titles.len()));
            poster_grid(grid, theme.gap, els![cards, end])
        }, || poster_grid(grid, theme.gap, (0..grid.columns * 4).map(|place| {
            vstack(6.0, els![PosterView::new(None).size(grid.poster).el().breathes(place % grid.columns), has_notes.then(|| text(" ").lettering(14.0, SemiBold))]).align(H::Leading).id(place)
        }).collect())).in_margins().says(grid_says(self.lines.is_some()))
    }
}

/// A title with its place in the list, which it keeps when others are hidden. Only those that changed are built again when more of them come.
struct ListedCard {
    page: Rc<Listing>,
    titles: Arc<Vec<ListedTitle>>,
    at: usize,
    size: Size,
    has_notes: bool,
    note: Option<String>,
    number: Option<usize>,
    spoken: String,
    /// The next ones are asked for once this is seen.
    is_mark: bool,
}

impl View for ListedCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, poster) = (cx.theme(), self.size, self.titles[self.at].poster());
        let (title, page, is_mark) = (TitleRef::from(&poster), self.page.clone(), self.is_mark);
        let note = self.has_notes.then(|| hstack(7.0, els![
            self.number.map(|number| text(number.to_string()).fg(theme.text)),
            text(self.note.as_deref().unwrap_or(" ")).fg(theme.muted),
        ]).lettering(14.0, SemiBold).line_limit(1));
        let label = vstack(6.0, els![PosterView::new(Some(title.clone())).size(size), note]).align(H::Leading);
        let pictured = title.clone();
        title_card(title, move || TitlePicture::new(pictured.clone(), size).el(), label).preview(Some(poster.clone())).el()
            .says(Says { label: Some(self.spoken.as_str().into()), role: Some(Role::Button), is_whole: true, ..Says::default() }).title_menu(&poster)
            .on_appear(move || if is_mark { more(&page) })
    }
    fn same(&self, other: &Self) -> bool {
        (self.size, self.has_notes, self.number, self.is_mark) == (other.size, other.has_notes, other.number, other.is_mark) && self.note == other.note && self.spoken == other.spoken
            && self.titles[self.at].id == other.titles[other.at].id
    }
}
