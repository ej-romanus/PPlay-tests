//! One row of an add-on, or one that Home made by itself.

use super::{ChartEntry, Charts, HomeKind, MadeRow, Row, Unwanted};
use crate::core::{Core, CoreCommand, Poster};
use pplay_base::tr;
use std::sync::Arc;

/// What nothing should suggest. What was kept in the library after all isn't in it.
fn is_unwanted(id: &str, core: &Core) -> bool { Unwanted::shared().has(id) && !core.saved.with(|saved| saved.contains(id)) }

impl MadeRow {
    /// It may have been made before the viewer said what they aren't interested in.
    pub fn wanted(&self, core: &Core) -> Arc<Vec<Poster>> {
        if !self.items.iter().any(|item| is_unwanted(&item.id, core)) { return self.items.clone() }
        Arc::new(self.items.iter().filter(|item| !is_unwanted(&item.id, core)).cloned().collect())
    }
}

/// How a row of an add-on is shown. The first with popular films or series is ranked: what is most popular in the viewer's country takes its
/// place, with large numbers, and the add-on's own list is behind the row's name. Only that list is there when nobody knows a chart.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeRow {
    pub name: String,
    /// A few quiet words beside the name.
    pub note: Option<String>,
    /// With large numbers, or with room for them while the chart is on its way.
    pub is_top: bool,
    /// Nothing for a row with the add-on's own list.
    pub top: Option<(HomeKind, Arc<Vec<ChartEntry>>)>,
}

impl HomeRow {
    pub fn of(row: &Row, is_ranked: bool, charts: &Charts) -> HomeRow {
        let usual = || HomeRow { name: row.name.clone(), note: None, is_top: false, top: None };
        let Some(kind) = is_ranked.then(|| HomeKind::from_raw(&row.r#type)).flatten() else { return usual() };
        let top = charts.top(kind);
        if top.is_none() && !charts.is_waiting() { return usual() }
        HomeRow {
            name: if kind == HomeKind::Series { tr!("Top 10 series") } else { tr!("Top 10 films") },
            note: top.as_ref().map(|_| charts.place().into_iter().chain(["JustWatch"]).collect::<Vec<_>>().join(" · ")), is_top: true,
            top: top.map(|top| (kind, top)),
        }
    }

    /// There is something in it.
    pub fn is_here(&self, row: &Row) -> bool { if self.is_top { self.top.is_some() } else { !row.items.is_empty() } }

    /// Whoever isn't interested in one of them sees a gap in the numbers, as the others keep theirs.
    pub fn numbered(&self, core: &Core) -> Vec<(i64, Poster)> {
        let Some((kind, top)) = &self.top else { return Vec::new() };
        top.iter().filter(|entry| !is_unwanted(&entry.id, core)).map(|entry| (entry.rank, Poster::of_chart(entry, *kind))).collect()
    }

    /// A row is asked for once it is about to show, and so are the next ones, which then have their posters by the time one gets there.
    /// - `ahead`: where the core has the next ones that nobody has asked for, see `HomeShown::ahead`.
    pub fn ask(row: &Row, ahead: &[usize], core: &Core) {
        // One by one, as the viewer's order can be another one than the core's.
        for place in row.place.filter(|_| row.is_waiting).into_iter().chain(ahead.iter().copied()) {
            core.send(CoreCommand::ShowRows { from: place, to: place })
        }
    }
}
