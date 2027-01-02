//! Rows of Home, and everything of the same kind on other pages.

use crate::home::{RankedPoster, WideCard, blank_strip};
use crate::prelude::*;
use crate::title::HasTitleMenu;
use pplay_logic::home::{Charts, HomeRow as RowWords, MadeRow, Row};

/// The name of a row and what is in it.
///
/// `home_section(tr!("Popular films"), strip(cards)).note(…).open(act)`
#[track_caller]
pub fn home_section(name: impl Into<Rc<str>>, content: impl Into<El>) -> HomeSection { HomeSection { head: row_head(name), content: content.into() } }

#[derive(Clone)]
pub struct HomeSection { head: RowHead, content: El }

impl HomeSection {
    /// A few quiet words beside the name.
    pub fn note(self, note: Option<Rc<str>>) -> HomeSection { HomeSection { head: self.head.note(note), ..self } }
    /// Leads to everything in it.
    pub fn open(self, act: impl Fn() + 'static) -> HomeSection { HomeSection { head: self.head.open(act), ..self } }
}

impl View for HomeSection {
    fn body(&self, _: &mut Cx) -> El { vstack(11.0, els![self.head.clone(), self.content.clone()]).align(H::Leading).fill_width(H::Leading) }
}

/// A row that Home made by itself.
pub struct MadeRowView {
    pub row: MadeRow,
    /// Leads to where all of them are.
    pub open: Option<Act>,
}

impl View for MadeRowView {
    fn body(&self, cx: &mut Cx) -> El {
        let (measures, items) = (cx.measures(), self.row.wanted(Core::shared()));
        if items.is_empty() { return empty() }
        let (size, is_wide) = (measures.poster(), self.row.is_wide);
        let cards = for_each(items.iter().cloned(), |poster| poster.id.clone(), move |poster| if is_wide { WideCard { poster }.el() } else { poster_card(&poster, size).title_menu(&poster) });
        let section = home_section(self.row.name.as_str(), strip(cards));
        match self.open.clone() { Some(open) => section.open(move || open()), None => section }.el()
    }
}

/// One row of an add-on. It is asked for once it is about to show, and so are the next ones, which then have their posters by the time one gets there.
pub struct HomeRow {
    pub row: Row,
    /// Where the core has the next ones that nobody has asked for, see `HomeShown::ahead`.
    pub ahead: Rc<[usize]>,
    /// The first with popular films or series. What is most popular in the viewer's country takes its place, with large numbers, and the add-on's own list
    /// is behind the row's name. Only that list is there when nobody knows a chart.
    pub is_ranked: bool,
}

impl View for HomeRow {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, charts, measures) = (Core::shared(), Charts::shared(), cx.measures());
        let words = RowWords::of(&self.row, self.is_ranked, charts);
        let (numbered, poster, ranked) = (words.clone(), measures.poster(), measures.ranked_poster());
        let (items, is_top) = (self.row.items.clone(), words.is_top);
        let content = hands_over(words.is_here(&self.row), || {
            if is_top {
                strip(for_each(numbered.numbered(core), |entry| entry.1.id.clone(), move |(number, poster)| RankedPoster { number, poster }.card()))
            } else {
                strip(for_each(items.iter().cloned(), |poster| poster.id.clone(), move |one| poster_card(&one, poster).title_menu(&one)))
            }
        }, || blank_strip(if is_top { ranked } else { poster }, false));
        let id = self.row.id.clone();
        let ask = { let (row, ahead) = (self.row.clone(), self.ahead.clone()); move || RowWords::ask(&row, &ahead, core) };
        let (first, is_ranked, is_seen) = (ask.clone(), self.is_ranked, MainWindow::shared().is_seen());
        home_section(words.name.as_str(), content).note(words.note.as_deref().map(Rc::from)).open(move || Places::shared().push(PageStep::Discover { choice: Some(id.clone()) }))
            .el().on_appear(first)
            .on_change((self.row.is_waiting, self.ahead.clone()), move |_, _| ask())
            .task_id((is_ranked, is_seen, core.is_offline.get()), move || async move { if is_ranked && is_seen { charts.look(false).await } })
    }
}
