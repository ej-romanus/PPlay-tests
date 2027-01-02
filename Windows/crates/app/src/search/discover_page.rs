//! Everything in one list of an add-on, with the choices that lead to the others.

use std::sync::Arc;

use crate::library::poster_grid;
use crate::lists::list_menu;
use crate::prelude::*;
use crate::search::chip_row;
use crate::title::HasTitleMenu;
use pplay_logic::library::PosterGrid;
use pplay_logic::lists::ListPage;
use pplay_logic::search::{DiscoverLack, DiscoverPage as Discovering, Standing};

/// Everything in one list of an add-on, with the choices that lead to the others.
pub struct DiscoverPage {
    /// A list of its own to begin with. `None` for the first there is.
    pub start: Option<String>,
    pub place: Place,
    pub is_on_screen: bool,
    /// `None` where it is the first page.
    pub go_back: Option<Act>,
    pub open_addons: Act,
}

impl View for DiscoverPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, places, measures, is_on_screen) = (Core::shared(), Places::shared(), cx.measures(), self.is_on_screen);
        let (page, slot) = (cx.keep(|| Discovering::new(self.start.clone(), self.place)), cx.task_slot());
        let (is_mine, now, shown) = (page.is_mine(places), page.now(places, core), page.shown(places, core));
        let ask: Act = { let page = page.clone(); Rc::new(move || { let page = page.clone(); slot.start(async move { page.ask(places, core).await }) }) };
        let choices = shown.clone().map(|shown| {
            let (page, ask) = (page.clone(), ask.clone());
            DiscoverChoices { discover: shown.clone(), choose: Rc::new(move |next| { page.choose(next, &shown, places); ask() }) }
        });
        let content = match Discovering::lack(shown.as_deref(), is_mine, core.is_offline.get()) {
            Some(lack) => self.lack(lack, &ask),
            None => {
                let items = shown.as_ref().filter(|shown| shown.standing() == Standing::Showing);
                DiscoverGrid { items: items.map(|shown| shown.items.clone()), more: is_mine && items.is_some_and(|shown| shown.has_more) }.el()
            }
        };
        let (asks, takes, leaves) = (page.clone(), page.clone(), page.clone());
        NamedPage { go_back: self.go_back.clone(), limit: Some(measures.grid()), ..NamedPage::new(page.name(self.go_back.is_some(), shown.as_deref(), core), els![choices, content]) }.el()
            // Only one list is open in the core. The page that is on screen asks for its own again.
            .task_id((is_on_screen, is_mine), move || { let page = asks.clone(); async move { if is_on_screen && !is_mine { page.ask(places, core).await } } })
            .on_change(now, move |_, now| takes.take(now.as_ref()))
            .on_disappear(move || leaves.leave(places, core))
    }
}

impl DiscoverPage {
    fn lack(&self, lack: DiscoverLack, ask: &Act) -> El {
        let (show, button) = match lack {
            DiscoverLack::NoList => (Icon::Puzzle, Some((tr!("Add an add-on"), self.open_addons.clone()))),
            DiscoverLack::NothingHere => (Icon::Film, None),
            DiscoverLack::Offline => (Icon::Cloud, Some((tr!("Try again"), ask.clone()))),
            DiscoverLack::Failed => (Icon::Refresh, Some((tr!("Try again"), ask.clone()))),
        };
        let buttons = els![button.map(|(name, act)| ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || act(), text(name)))];
        notice(show, lack.title(), lack.text(), buttons).pad_x(24.0).pad_top(60.0)
    }
}

/// The kind, the list and what narrows it down, each with a menu.
struct DiscoverChoices { discover: Arc<Discover>, choose: Rc<dyn Fn(&str)> }

impl View for DiscoverChoices {
    fn body(&self, _: &mut Cx) -> El {
        let menus = for_each(Discovering::menus(&self.discover), |menu| menu.what.clone(), |menu| {
            let (choose, names, name) = (self.choose.clone(), menu.options.clone(), menu.name);
            let options = menu.options.into_iter().map(|option| Some(option.0)).collect();
            let named = move |id: &Option<String>| id.as_ref().and_then(|id| names.iter().find(|option| option.0 == *id)).map_or_else(|| name.clone(), |option| option.1.clone());
            list_menu(menu.what, options, named, menu.selected, move |id| if let Some(id) = id { choose(&id) })
        });
        // The room for a finger above and below them is not seen.
        chip_row(menus).pad_y(-3.0)
    }
}

struct DiscoverGrid {
    /// `None` while they are on their way.
    items: Option<Arc<Vec<Poster>>>,
    more: bool,
}

impl View for DiscoverGrid {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let (grid, items) = (PosterGrid::of(&cx.measures(), &theme), self.items.clone().unwrap_or_default());
        // The next ones are asked for two lines before the end.
        let mark = ListPage::mark(items.len(), grid.columns, self.more);
        let more = || Core::shared().send(CoreCommand::MoreOfDiscover {});
        hands_over(self.items.is_some(), || {
            let cards = for_each(0..items.len(), |at| items[*at].id.clone(), |at| PosterCell { items: items.clone(), at, size: grid.poster, is_mark: mark == Some(at) }.el());
            let end = self.more.then(|| color(Color::CLEAR).height(1.0).on_appear(more).accessibility_hidden(true).id(items.len()));
            poster_grid(grid, theme.gap, els![cards, end])
        }, || blank_grid(grid, theme.gap)).in_margins().says(grid_says(self.items.is_some()))
    }
}

/// One of many. Only those that changed are built again when more of them come.
struct PosterCell { items: Arc<Vec<Poster>>, at: usize, size: Size, /** The next ones are asked for once this is seen. */ is_mark: bool }

impl View for PosterCell {
    fn body(&self, _: &mut Cx) -> El {
        let (poster, is_mark) = (&self.items[self.at], self.is_mark);
        poster_card(poster, self.size).title_menu(poster).on_appear(move || if is_mark { Core::shared().send(CoreCommand::MoreOfDiscover {}) })
    }
    fn same(&self, other: &Self) -> bool { self.size == other.size && self.is_mark == other.is_mark && self.items[self.at] == other.items[other.at] }
}

/// Four lines of posters that are on their way.
#[track_caller]
fn blank_grid(grid: PosterGrid, between: f64) -> El {
    poster_grid(grid, between, (0..grid.columns * 4).map(|place| PosterView::new(None).size(grid.poster).el().breathes(place % grid.columns).id(place)).collect())
}

pub(crate) fn grid_says(is_here: bool) -> Says { Says { label: (!is_here).then(|| tr!("Loading").into()), is_whole: !is_here, ..Says::default() } }
