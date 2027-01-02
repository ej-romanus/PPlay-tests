//! What Discover says, worked out from what the core has.

use crate::core::{About, Choice, Discover, Filter, LoadState, Poster, Url};
use crate::home::HomeWords;
use pplay_base::words::capitalized;
use pplay_base::{InWords, tr, tr_known};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing { Loading, Showing, Empty, Failed }

impl Discover {
    pub fn standing(&self) -> Standing {
        if !self.items.is_empty() { return Standing::Showing }
        match self.state {
            LoadState::Waiting | LoadState::Loading => Standing::Loading,
            LoadState::Failed => Standing::Failed,
            LoadState::Ready | LoadState::Empty => Standing::Empty,
        }
    }

    /// The list that is open, such as "Popular films".
    pub fn name(&self) -> Option<String> {
        let catalogue = self.catalogues.iter().find(|catalogue| catalogue.selected)?;
        Some(HomeWords::row(&catalogue.name, self.types.iter().find(|r#type| r#type.selected).map_or("", |r#type| &r#type.name), false))
    }

    /// With the add-on's name where two have the same.
    pub fn name_of(&self, catalogue: &Choice) -> String {
        let name = if catalogue.name.is_empty() { tr!("All") } else { HomeWords::listed(&catalogue.name).unwrap_or_else(|| tr_known(&catalogue.name)) };
        let is_alone = self.catalogues.iter().filter(|one| one.name == catalogue.name).count() < 2;
        match &catalogue.addon { Some(addon) if !is_alone => format!("{name}, {addon}"), _ => name }
    }

    pub fn genres(&self) -> Vec<Choice> {
        let genres = self.filters.iter().find(|filter| is_genre(&filter.name));
        genres.map(|filter| filter.options.iter().filter(|option| !option.name.is_empty()).cloned().collect()).unwrap_or_default()
    }
}

fn is_genre(name: &str) -> bool { name.to_lowercase().starts_with("genre") }

impl Filter {
    /// "Any genre" for the option that stands for all.
    pub fn name_of(&self, option: Option<&Choice>) -> String {
        match option.filter(|option| !option.name.is_empty()) {
            Some(option) => tr_known(&option.name),
            None if is_genre(&self.name) => tr!("Any genre"),
            None => tr!("Any %@", tr_known(&capitalized(&self.name)).in_sentence()),
        }
    }
}

/// The picture behind a genre's name.
#[derive(Clone, Debug, PartialEq)]
pub struct GenrePicture { pub address: Url, pub is_wide: bool }

impl GenrePicture {
    /// Finds pictures for the genres that have none yet, out of titles that are known already. No picture is there twice, and none changes later.
    pub fn add<'a>(
        found: &mut FxHashMap<String, GenrePicture>, genres: impl IntoIterator<Item = &'a str>, about: &[About], posters: impl Iterator<Item = &'a Poster> + Clone,
    ) {
        let mut used: FxHashSet<Url> = found.values().map(|picture| picture.address.clone()).collect();
        for genre in genres {
            if found.contains_key(genre) { continue }
            let small = genre.to_lowercase();
            let fits = |genres: &[String]| genres.iter().any(|one| one.eq_ignore_ascii_case(genre) || one.to_lowercase() == small);
            let wide = about.iter().filter(|about| fits(&about.genres)).filter_map(|about| about.background.as_ref()).find(|address| !used.contains(address));
            let picture = wide.map(|address| GenrePicture { address: address.clone(), is_wide: true }).or_else(|| {
                let address = posters.clone().filter(|poster| fits(&poster.genres)).filter_map(|poster| poster.poster.as_ref()).find(|address| !used.contains(address))?;
                Some(GenrePicture { address: address.clone(), is_wide: false })
            });
            let Some(picture) = picture else { continue };
            used.insert(picture.address.clone());
            found.insert(genre.to_owned(), picture);
        }
    }
}
