//! Keeps the rows of Home where they were seen.

use super::HomeOrder;
use rustc_hash::FxHashSet;
use std::cell::RefCell;

/// Keeps the rows of Home where they were seen. Some come in late, such as those that Home makes by itself or what is coming this week, and
/// one that came in above what somebody looks at would move everything under their finger. So a late one goes below the lowest row that was in sight.
///
/// Nothing is drawn again when this changes.
#[derive(Default)]
pub struct SeenRows(RefCell<Inner>);

#[derive(Default)]
struct Inner {
    /// Every row down to the lowest that was in sight, in the order in which they stood.
    ids: Vec<String>,
    in_sight: FxHashSet<String>,
    /// The viewer's own order of the rows, which `ids` are from.
    arranged: HomeOrder,
}

impl SeenRows {
    /// Where the rows stand now.
    /// - `usual`: where they would stand if all of them had been there from the start.
    pub fn order(&self, usual: Vec<String>, arranged: &HomeOrder) -> Vec<String> {
        let inner = self.0.borrow();
        if *arranged == inner.arranged { SeenRows::order_of(usual, &inner.ids) } else { usual }
    }

    pub fn order_of(usual: Vec<String>, seen: &[String]) -> Vec<String> {
        if seen.is_empty() { return usual }
        let there: FxHashSet<&str> = usual.iter().map(String::as_str).collect();
        let mut kept: Vec<String> = seen.iter().filter(|id| there.contains(id.as_str())).cloned().collect();
        let above: FxHashSet<String> = kept.iter().cloned().collect();
        kept.extend(usual.into_iter().filter(|id| !above.contains(id)));
        kept
    }

    /// - `now`: the order in which they stand.
    pub fn came(&self, id: &str, now: &[String], arranged: &HomeOrder) {
        let mut inner = self.0.borrow_mut();
        if *arranged != inner.arranged { (inner.arranged, inner.ids) = (arranged.clone(), Vec::new()) }
        inner.in_sight.insert(id.to_owned());
        let Some(lowest) = now.iter().rposition(|id| inner.in_sight.contains(id)) else { return };
        if !inner.ids.contains(&now[lowest]) { inner.ids = now[..=lowest].to_vec() }
    }

    pub fn left(&self, id: &str) { self.0.borrow_mut().in_sight.remove(id); }

    /// The viewer asked for something new, and stands at the top.
    pub fn start_again(&self) { self.0.borrow_mut().ids.clear() }
}
