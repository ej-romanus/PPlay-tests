//! Finds public lists on MDBList, and those that the viewer's own add-ons have.

use super::{ListFit, ListWords, MdbFailure, MdbList, TitleList};
use crate::core::{BoardRow, LoadState, PosterShape, Url};
use crate::home::HomeWords;
use pplay_base::{blocking, exec};
use std::cmp::Reverse;

/// Finds public lists on MDBList by their names, with the viewer's own key.
pub struct ListFinder { pub base: MdbList }

impl Default for ListFinder { fn default() -> ListFinder { ListFinder { base: MdbList::shared().clone() } } }

impl ListFinder {
    pub const MOST: usize = 24;
    pub const MOST_POPULAR: usize = 12;

    /// The ones that fit best first. Two questions at most.
    pub async fn lists(&self, words: &str) -> Result<Vec<TitleList>, MdbFailure> {
        for question in ListWords::questions(words) {
            let answer = self.base.page("lists/search", &[("query", &question), ("limit", "50")]).await?.answer;
            let words = words.to_owned();
            let mut found = blocking(move || TitleList::sorted(TitleList::read(&answer).unwrap_or_default(), &words)).await;
            if !found.is_empty() {
                found.truncate(ListFinder::MOST);
                return Ok(found);
            }
        }
        Ok(Vec::new())
    }

    /// What most people like there, one that keeps itself up to date and one that somebody looks after in turn.
    /// - `most`: usually `MOST_POPULAR`.
    pub async fn popular(&self, most: usize) -> Vec<TitleList> {
        let mut both: Vec<_> = exec::all([self.some("lists/top", most), self.some("lists/curated", most)]).await.into_iter().map(Vec::into_iter).collect();
        let mixed = (0..most).flat_map(|_| both.iter_mut().filter_map(Iterator::next).collect::<Vec<_>>()).collect();
        let mut lists = TitleList::once(mixed);
        lists.truncate(most);
        lists
    }

    /// What MDBList says about one whose address was all there was.
    pub async fn about(&self, list: &TitleList) -> Result<Option<TitleList>, MdbFailure> { Ok(TitleList::read_one(&self.base.page(&list.path, &[]).await?.answer)) }

    async fn some(&self, path: &str, most: usize) -> Vec<TitleList> {
        let Ok(page) = self.base.page(path, &[("limit", &most.to_string()), ("append_to_response", "poster")]).await else { return Vec::new() };
        blocking(move || TitleList::read(&page.answer)).await.unwrap_or_default()
    }
}

/// A list that one of the viewer's own add-ons has. It opens in Discover.
#[derive(Clone, Debug, PartialEq)]
pub struct AddonList {
    /// Of its row, which is also the choice in Discover.
    pub id: String,
    pub name: String,
    pub addon: String,
    pub posters: Vec<Url>,
}

impl AddonList {
    pub const MOST: usize = 6;

    /// Those whose name has the words, alone or with the add-on's before it. Nobody is asked.
    pub fn fitting(words: &str, board: &[BoardRow]) -> Vec<AddonList> {
        let mut found: Vec<(ListFit, &BoardRow)> = board.iter().filter(|row| row.state != LoadState::Failed && row.state != LoadState::Empty).filter_map(|row| {
            let fit = ListWords::fit(&row.name, words).max(ListWords::fit(&format!("{} {}", row.addon, row.name), words));
            (fit > ListFit::None).then_some((fit, row))
        }).collect();
        found.sort_by_key(|(fit, _)| Reverse(*fit));
        found.into_iter().take(AddonList::MOST).map(|(_, row)| {
            // An add-on can have films and series under the same name.
            let is_shared = board.iter().any(|one| one.name == row.name && one.addon == row.addon && one.r#type != row.r#type);
            AddonList {
                id: row.id.clone(), name: HomeWords::row(&row.name, &row.r#type, is_shared), addon: row.addon.clone(),
                posters: row.items.iter().filter(|item| item.shape == PosterShape::Poster).filter_map(|item| item.poster.clone()).take(3).collect(),
            }
        }).collect()
    }
}
