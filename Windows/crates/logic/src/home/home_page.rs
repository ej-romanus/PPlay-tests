//! The first page: what the viewer was watching, and the rows of their add-ons.

use super::{EndlessRows, HomeKind, HomeOrder, HomePart, HomeShelf, HomeShown, MadeRow, Row, ShelfState, Viewer};
use crate::core::{AccountState, Core, Phase, Poster};
use crate::look::{Measures, MeasuresKind};
use pplay_base::tr;
use rustc_hash::FxHashMap;

/// A row of Home below "Continue watching".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot<'a> { Addon(&'a Row), Made(&'a MadeRow), Coming, Library }

impl<'a> Slot<'a> {
    pub fn id(&self) -> String {
        match self {
            Slot::Addon(row) => row.id.clone(),
            Slot::Made(row) => format!("made/{}", row.id),
            Slot::Coming => "coming".into(),
            Slot::Library => "library".into(),
        }
    }

    /// Those in the usual size. The Top 10 has another one, and wide cards show other pictures.
    /// - `ranked`: as `HomeShown::ranked` gives them.
    pub fn posters(&self, ranked: &[&str], to_watch: &'a [Poster]) -> &'a [Poster] {
        match self {
            Slot::Addon(row) => if ranked.contains(&row.id.as_str()) { &[] } else { &row.items },
            Slot::Made(row) => if row.is_wide { &[] } else { &row.items },
            Slot::Coming => &[],
            Slot::Library => to_watch,
        }
    }

    /// The add-ons' first two rows, what is coming, what waits in the library, and then one of each in turn.
    pub fn all(rows: &'a [Row], made: &'a [MadeRow], has_coming: bool, has_library: bool) -> Vec<Slot<'a>> {
        let mut slots: Vec<Slot> = rows.iter().take(2).map(Slot::Addon).collect();
        if has_coming { slots.push(Slot::Coming) }
        if has_library { slots.push(Slot::Library) }
        let mut made = made.iter().map(Slot::Made);
        for row in rows.iter().skip(2) {
            slots.extend(made.next());
            slots.push(Slot::Addon(row));
        }
        slots.extend(made);
        slots
    }

    /// In the order that `SeenRows` gave their ids.
    pub fn in_order(slots: &[Slot<'a>], ids: &[String]) -> Vec<Slot<'a>> {
        let mut known: FxHashMap<String, Slot> = FxHashMap::default();
        for slot in slots { known.entry(slot.id()).or_insert(*slot); }
        ids.iter().filter_map(|id| known.get(id).copied()).collect()
    }
}

pub struct HomePage;

impl HomePage {
    /// What is coming this week has a row. Films have no episodes.
    pub fn shows_coming(only: Option<HomeKind>, order: &HomeOrder) -> bool { only != Some(HomeKind::Films) && order.shows_coming }

    /// Home can fill itself, also where no add-on has rows for it.
    pub fn makes_rows(order: &HomeOrder, state: ShelfState) -> bool { order.shows_made && matches!(state, ShelfState::Showing | ShelfState::Empty) }

    /// Whom the rows are made for. A page that was open all night asks again on another day, so read today's date before this.
    pub fn viewer(core: &Core, shelf: &HomeShelf) -> Option<Viewer> {
        let makes_rows = shelf.order.with(|order| HomePage::makes_rows(order, shelf.state.get()));
        if makes_rows && core.phase.get() == Phase::Ready { Some(Viewer::of(core, &shelf.part(None).kept.get())) } else { None }
    }

    /// The viewer asked for something new.
    pub async fn refresh(only: Option<HomeKind>, core: &Core, shelf: &HomeShelf) {
        EndlessRows::of(only).try_again(&core.seen_titles());
        shelf.refresh_and_wait().await;
    }

    /// The account can still have what is missing, or have it already and not answer.
    pub fn needs_start(core: &Core, shelf: &HomeShelf) -> bool {
        !shelf.can_play.get() && shelf.state.get() != ShelfState::Loading && core.phase.get() == Phase::Ready
            && core.account.with(|account| !account.addons_failed && account.state != AccountState::SigningIn)
    }

    /// Something stands at the top: a title, or its place.
    pub fn has_top(part: &HomePart, state: ShelfState) -> bool {
        part.featured.with(Option::is_some) || state == ShelfState::Loading || part.rows.with(|rows| !rows.is_empty())
    }

    /// What the words over the picture take.
    pub fn needed(words: f64, measures: &Measures) -> f64 { words + if measures.has_top_bar() { 72.0 } else { 24.0 } }

    /// How high the picture can be with all of the card for the first day between it and the bottom of the window.
    /// - `start`: how high that card is. 0 as long as nobody knows.
    /// - `head`: and the page's name above the picture.
    pub fn start_room(start: f64, head: f64, measures: &Measures) -> f64 { if start > 0.0 { measures.home_room(start, head) } else { f64::INFINITY } }

    /// How high the picture is: higher than usual when large text needs it, and lower where the card for the first day has to be seen below it.
    /// - `start_room`: `None` without that card.
    pub fn hero(measures: &Measures, has_kept: bool, needed: f64, start_room: Option<f64>) -> f64 {
        let usual = measures.home_hero_above(has_kept);
        start_room.filter(|room| *room >= needed).map_or(usual, |room| usual.min(room)).max(needed)
    }

    /// Between the picture and what comes below it.
    pub fn below_hero(measures: &Measures) -> f64 { if measures.kind() == MeasuresKind::Phone { 22.0 } else { 26.0 } }

    pub fn library_name() -> String { tr!("Waiting in your library") }

    /// How many empty rows there are while Home loads for the first time, and if one of stills comes before them. Only an account can have
    /// something that was begun.
    pub fn blank(has_account: bool) -> (bool, usize) { (has_account, if has_account { 1 } else { 2 }) }

    /// The row that the way to "What shall I watch?" stands beside. `None` for the one of what was begun.
    pub fn leads_to_deck(has_kept: bool, rows: &[Row]) -> Option<&str> { if has_kept { None } else { rows.first().map(|row| row.id.as_str()) } }

    /// The ids of the rows that the Top 10 takes the place of, see `HomeShown::ranked`.
    pub fn ranked(rows: &[Row]) -> Vec<&str> { HomeShown::ranked(rows) }
}
