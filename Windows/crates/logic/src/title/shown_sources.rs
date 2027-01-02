//! The order in which the list of sources shows them.

use super::{Picture, Quality, SourceChoice};
use crate::core::SourceKind;
use pplay_base::{kept_enum, tr};
use rustc_hash::{FxHashMap, FxHashSet};

kept_enum!(
    pub enum SourcePart { All = "All", P8K = "8K", P4K = "4K", P1440 = "1440p", P1080 = "1080p", Smaller = "Smaller" }
);

impl SourcePart {
    pub fn has(self, quality: Quality) -> bool {
        match self {
            SourcePart::All => true,
            SourcePart::P8K => quality == Quality::P8K,
            SourcePart::P4K => quality == Quality::P4K,
            SourcePart::P1440 => quality == Quality::P1440,
            SourcePart::P1080 => quality == Quality::P1080,
            // Who doesn't say how large it is has hardly ever something to boast of.
            SourcePart::Smaller => quality < Quality::P1080,
        }
    }
}

/// What stands first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SourceOrder { #[default] Best, Smallest, Largest, Shared }

impl SourceOrder {
    pub const ALL: [SourceOrder; 4] = [SourceOrder::Best, SourceOrder::Smallest, SourceOrder::Largest, SourceOrder::Shared];

    pub fn name(self) -> String {
        match self {
            SourceOrder::Best => tr!("Best first"),
            SourceOrder::Smallest => tr!("Smallest first"),
            SourceOrder::Largest => tr!("Largest first"),
            SourceOrder::Shared => tr!("Most shared first"),
        }
    }
}

/// How the viewer wants to see them. Nothing of it is kept for another title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceWish {
    pub order: SourceOrder,
    /// Only from this add-on.
    pub addon: Option<String>,
    /// Only with HDR or Dolby Vision.
    pub needs_hdr: bool,
}

impl SourceWish {
    /// "Smallest first, HDR, Home Cloud". `None` when it is as usual.
    pub fn name(&self) -> Option<String> {
        let order = (self.order != SourceOrder::Best).then(|| self.order.name());
        let parts: Vec<String> = [order, self.needs_hdr.then(|| "HDR".to_owned()), self.addon.clone()].into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

/// The order in which the list of sources shows them. What comes in while someone reads goes to the end, so that nothing
/// moves under a finger.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShownSources {
    all: Vec<SourceChoice>,
    /// Came in since the best were put first.
    late: FxHashSet<String>,
}

impl ShownSources {
    pub fn all(&self) -> &[SourceChoice] { &self.all }

    /// - `listed`: every source there is now, the best first.
    /// - `is_done`: no add-on is still being asked, so what is missing is gone.
    pub fn take(&mut self, listed: &[SourceChoice], is_done: bool) {
        let now = by_id(listed);
        let mut shown = FxHashSet::default();
        // The same file can lead its row from another add-on than before.
        let kept: Vec<&SourceChoice> = self.all.iter()
            .filter_map(|old| now.get(old.id()).map(|at| &listed[*at]).or((!is_done).then_some(old))).filter(|one| shown.insert(one.id())).collect();
        let new: Vec<&SourceChoice> = listed.iter().filter(|one| shown.insert(one.id())).collect();
        if !kept.is_empty() { self.late.extend(new.iter().map(|one| one.id().to_owned())) }
        let all = kept.into_iter().chain(new).cloned().collect();
        self.all = all;
    }

    /// How many came in late and belong before one that was there already.
    /// - `leading`: the ids of those that stand at the top anyway.
    pub fn new_above(&self, listed: &[SourceChoice], leading: &[&str]) -> usize {
        if self.late.is_empty() { return 0 }
        let Some(last) = listed.iter().rposition(|one| !self.late.contains(one.id())) else { return 0 };
        listed[..last].iter().filter(|one| self.late.contains(one.id()) && !leading.contains(&one.id())).count()
    }

    /// Puts the best first again. For when the viewer asked for another part of the list.
    pub fn sort(&mut self, listed: &[SourceChoice]) {
        let places = by_id(listed);
        self.late.clear();
        self.all.sort_by_cached_key(|one| places.get(one.id()).copied().unwrap_or(usize::MAX));
    }

    /// 8K and 1440p are rare, so they are only offered when there is some.
    pub fn parts(&self) -> Vec<SourcePart> {
        SourcePart::ALL.iter().copied().filter(|part| !matches!(part, SourcePart::P8K | SourcePart::P1440) || self.has(*part)).collect()
    }

    pub fn has(&self, part: SourcePart) -> bool { self.all.iter().any(|one| part.has(one.facts.quality)) }

    /// Those that fit the wish, in its order. What nobody knows of a source counts as least, and what is even stays in place.
    pub fn part(&self, part: SourcePart, wish: &SourceWish) -> Vec<&SourceChoice> {
        let mut fitting: Vec<&SourceChoice> = self.all.iter().filter(|one| {
            part.has(one.facts.quality) && wish.addon.as_deref().is_none_or(|addon| one.copies().any(|copy| &*copy.addon == addon))
                && (!wish.needs_hdr || one.facts.picture != Picture::Plain)
        }).collect();
        let value = |one: &SourceChoice| match wish.order {
            SourceOrder::Best => 0,
            SourceOrder::Smallest => one.facts.size.map_or(i64::MIN, |size| -size),
            SourceOrder::Largest => one.facts.size.unwrap_or(-1),
            SourceOrder::Shared => one.facts.seeders.unwrap_or(-1),
        };
        if wish.order == SourceOrder::Best { return fitting }
        // What is from another series, or can't be played here, stays last however small it is.
        let is_last = |one: &SourceChoice| one.is_stray || matches!(one.source.kind, SourceKind::Page | SourceKind::Unsupported);
        fitting.sort_by_key(|one| (is_last(one), std::cmp::Reverse(value(one))));
        fitting
    }

    /// The orders that make a difference.
    pub fn orders(&self) -> Vec<SourceOrder> {
        SourceOrder::ALL.into_iter().filter(|order| match order {
            SourceOrder::Best => true,
            SourceOrder::Smallest | SourceOrder::Largest => self.all.iter().filter(|one| one.facts.size.is_some()).nth(1).is_some(),
            SourceOrder::Shared => self.all.iter().any(|one| one.facts.seeders.is_some()),
        }).collect()
    }

    /// Whom they come from, when there is more than one.
    pub fn addons(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.all.iter().flat_map(SourceChoice::copies).map(|one| &*one.addon).filter(|name| !name.is_empty()).collect();
        names.sort_unstable();
        names.dedup();
        if names.len() > 1 { names } else { vec![] }
    }

    /// Some have HDR and others don't.
    pub fn has_both_pictures(&self) -> bool {
        self.all.iter().any(|one| one.facts.picture == Picture::Plain) && self.all.iter().any(|one| one.facts.picture != Picture::Plain)
    }
}

/// Where each stands, also by the ids of the same files from other add-ons.
fn by_id(listed: &[SourceChoice]) -> FxHashMap<&str, usize> {
    let mut places = FxHashMap::default();
    for (at, row) in listed.iter().enumerate() { for copy in row.copies() { places.entry(copy.id()).or_insert(at); } }
    places
}
