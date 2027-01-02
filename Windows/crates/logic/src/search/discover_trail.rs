//! The way back to a list.

use crate::core::Discover;

/// The way back to a list. The core only knows the choices that belong to the list it has open, so after another page used it, the choices before the
/// last one have to be made again.
pub struct DiscoverTrail;

impl DiscoverTrail {
    /// - `open`: opens a choice, or the first list for `None`. False if the core doesn't know it.
    pub async fn follow(trail: &[String], mut open: impl AsyncFnMut(Option<&str>) -> bool) {
        let mut last = DiscoverTrail::enter(trail, &mut open).await;
        if last.is_none() {
            if !open(None).await { return }
            last = DiscoverTrail::enter(trail, &mut open).await;
        }
        let Some(last) = last else { return };
        for choice in &trail[last + 1..] {
            if !open(Some(choice)).await { return }
        }
    }

    /// As far along as the core can start.
    async fn enter(trail: &[String], open: &mut impl AsyncFnMut(Option<&str>) -> bool) -> Option<usize> {
        for (place, choice) in trail.iter().enumerate().rev() {
            if open(Some(choice)).await { return Some(place) }
        }
        None
    }
}

impl Discover {
    /// - `before`: the trail to what is open now.
    pub fn trail(&self, choice: &str, before: &[String]) -> Vec<String> {
        let has = |choices: &[crate::core::Choice]| choices.iter().any(|one| one.id == choice);
        let selected = |choices: &[crate::core::Choice]| choices.iter().find(|one| one.selected).map(|one| one.id.clone());
        if has(&self.types) { return vec![choice.to_owned()] }
        let mut trail: Vec<String> = selected(&self.types).into_iter().collect();
        if !has(&self.catalogues) {
            trail.extend(selected(&self.catalogues));
            // One option takes the place of another. With more filters, an option is only known beside those of the others.
            if self.filters.len() > 1 && before.starts_with(&trail) { trail.extend_from_slice(&before[trail.len()..]) }
        }
        trail.push(choice.to_owned());
        trail
    }
}
