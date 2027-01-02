//! The lists of popular films and series that the usual add-on keeps.

use super::{AlikeGenres, AlikeTitle};
use crate::anime::{Fetch, KeptAnswers, Now, PublicList};
use crate::core::Url;
use pplay_base::{Date, blocking, exec, places};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// One page of one of the lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PopularPage {
    pub r#type: &'static str,
    /// "" for all of them.
    pub genre: &'static str,
    /// From 0 on. Each has 50 titles.
    pub number: usize,
    /// "top" is what most people watch, "imdbRating" what is good.
    pub list: &'static str,
}

impl PopularPage {
    pub const fn new(r#type: &'static str, genre: &'static str, number: usize) -> PopularPage { PopularPage { r#type, genre, number, list: "top" } }

    fn address(&self) -> Option<Url> {
        let mut address = format!("https://v3-cinemeta.strem.io/catalog/{}/{}", self.r#type, self.list);
        if !self.genre.is_empty() { address = address + "/genre=" + self.genre }
        if self.number > 0 { address = address + if self.genre.is_empty() { "/" } else { "&" } + &format!("skip={}", self.number * TITLES_ON_A_PAGE) }
        Url::parse(&(address + ".json")).ok()
    }
}

/// The lists of popular films and series that the usual add-on keeps for each genre. Anyone may ask those, and they only ever get
/// a genre. They stay on this device for two days, each genre in a file of its own, so that one more page doesn't write all of
/// them again. Window's thread only. A copy is the same one.
#[derive(Clone)]
pub struct PopularLists {
    folder: PathBuf,
    fetch: Fetch,
    now: Now,
    lists: Rc<RefCell<FxHashMap<String, KeptAnswers<Vec<AlikeTitle>>>>>,
}

pplay_base::shared!(PopularLists);

const HOUR: f64 = 60.0 * 60.0;
const TITLES_ON_A_PAGE: usize = 50;

impl PopularLists {
    fn new() -> PopularLists { PopularLists::with(places::cache().join("Popular titles"), PublicList::live(), Rc::new(Date::now)) }

    pub fn with(folder: PathBuf, fetch: Fetch, now: Now) -> PopularLists { PopularLists { folder, fetch, now, lists: Rc::default() } }

    /// Each title once, in the pages' order, with the genres of all lists it is in. `None` when none of them answers.
    pub async fn titles(&self, pages: &[PopularPage]) -> Option<Vec<AlikeTitle>> {
        let asked = pages.iter().filter_map(|page| {
            let (list, number, address) = (self.list(page), page.number.to_string(), page.address()?);
            Some(async move { (page.genre, list.value(&number, address).await) })
        });
        let answers: Vec<_> = exec::all(asked).await.into_iter().filter_map(|(genre, titles)| Some((genre, titles?))).collect();
        if answers.is_empty() { return None }
        Some(blocking(move || AlikeTitle::once(answers.into_iter().flat_map(|(genre, titles)| {
            // Being in the list says it too, and one in five doesn't mention it.
            titles.into_iter().map(move |mut title| {
                if !genre.is_empty() { title.genres = AlikeGenres::joined(title.genres, &[genre.to_owned()]) }
                title
            })
        }).collect())).await)
    }

    /// What is on the device already, however old, each title with its place in its list. Nothing is asked for.
    pub async fn known(&self, pages: &[PopularPage]) -> Vec<(AlikeTitle, usize)> {
        let mut known = vec![];
        for page in pages {
            let titles = self.list(page).known(&page.number.to_string()).await.unwrap_or_default();
            known.extend(titles.into_iter().enumerate().map(|(place, title)| (title, page.number * TITLES_ON_A_PAGE + place)));
        }
        known
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) {
        let lists: Vec<_> = self.lists.borrow().values().cloned().collect();
        for list in lists { list.flush().await }
    }

    fn list(&self, page: &PopularPage) -> KeptAnswers<Vec<AlikeTitle>> {
        let mut name = format!("{}-{}", page.r#type, page.genre);
        if page.list != "top" { name = name + "-" + page.list }
        if let Some(list) = self.lists.borrow().get(&name) { return list.clone() }
        let lasts = |titles: &Vec<AlikeTitle>| if titles.is_empty() { HOUR } else { 48.0 * HOUR };
        let list = KeptAnswers::new(self.folder.join(format!("{name}.json")), 12, self.fetch.clone(), self.now.clone(), AlikeTitle::read, None, lasts);
        self.lists.borrow_mut().insert(name, list.clone());
        list
    }
}
