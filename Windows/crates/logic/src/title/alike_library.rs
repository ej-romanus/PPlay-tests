//! Finds films and series like another.

use super::{AlikeGenres, AlikeOrder, AlikeTitle, PopularLists, PopularPage};
use crate::anime::{Fetch, KeptAnswers, Now, PublicList};
use crate::core::{Poster, Url};
use crate::people::Wikidata;
use crate::taste::TasteTable;
use pplay_base::{Date, blocking, places};
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;

impl AlikeTitle {
    /// As `AlikeTitle::once` for lists that stay where they are. Only a title whose genres grow is copied.
    pub fn once_of<'a>(titles: impl IntoIterator<Item = &'a AlikeTitle>) -> Vec<Cow<'a, AlikeTitle>> {
        let (mut places, mut once) = (FxHashMap::<&str, usize>::default(), Vec::<Cow<AlikeTitle>>::new());
        for title in titles {
            let Some(&place) = places.get(title.id.as_str()) else {
                places.insert(&title.id, once.len());
                once.push(Cow::Borrowed(title));
                continue;
            };
            let known = &mut once[place];
            if title.genres.iter().all(|genre| known.genres.contains(genre)) { continue }
            let known = known.to_mut();
            known.genres = AlikeGenres::joined(std::mem::take(&mut known.genres), &title.genres);
        }
        once
    }
}

/// Finds films and series like another in the lists of popular ones, and among those of `TasteTable`. Window's thread only; what takes time
/// happens elsewhere.
#[derive(Clone)]
pub struct AlikeLibrary {
    lists: PopularLists,
    titles: KeptAnswers<Vec<AlikeTitle>>,
    now: Now,
    /// `None` for tests that only want what the lists have.
    table: Option<fn() -> &'static TasteTable>,
}

const HOUR: f64 = 60.0 * 60.0;
const PAGES: usize = 3;
/// More genres than any title has. Each is a list to ask for.
const MOST_GENRES: usize = 5;
/// The viewer may have seen many of them.
const MOST: usize = 200;

impl AlikeLibrary {
    pub fn shared() -> AlikeLibrary {
        thread_local! {
            static SHARED: AlikeLibrary = 
                AlikeLibrary::new(places::cache().join("Popular titles"), PopularLists::shared().clone(), Some(TasteTable::shared), PublicList::live(), Rc::new(Date::now));
        }
        SHARED.with(AlikeLibrary::clone)
    }

    pub fn new(folder: PathBuf, lists: PopularLists, table: Option<fn() -> &'static TasteTable>, fetch: Fetch, now: Now) -> AlikeLibrary {
        let titles = KeptAnswers::new(folder.join("Titles.json"), 200, fetch, now.clone(), AlikeTitle::read, None, |found| if found.is_empty() { HOUR } else {
            7.0 * 24.0 * HOUR
        });
        AlikeLibrary { lists, titles, now, table }
    }

    /// The most alike come first.
    /// - `known`: what to choose from when the lists don't answer.
    pub async fn titles(&self, like: &AlikeTitle, known: &[Poster]) -> Vec<Poster> {
        if like.r#type != "movie" && like.r#type != "series" { return Vec::new() }
        let mut own = self.filled_in(like).await;
        let found = self.popular(&own.genres, &own.r#type).await;
        let known: Vec<AlikeTitle> = if found.is_empty() { known.iter().map(AlikeTitle::of_poster).collect() } else { Vec::new() };
        let (today, table) = ((self.now)().iso_day(), self.table);
        blocking(move || {
            // The lists sometimes know a genre that the title itself doesn't mention.
            if let Some(listed) = found.iter().find(|title| title.id == own.id) {
                own.genres = AlikeGenres::joined(std::mem::take(&mut own.genres), &listed.genres)
            }
            // The lists know more about a title, so theirs comes first.
            let more = table.map_or(&[][..], |table| &table().titles);
            let all = AlikeTitle::once_of(found.iter().chain(&known).chain(more));
            AlikeOrder::sorted(all.iter().map(|title| &**title), &own, &today, TasteTable::shared()).into_iter().take(MOST).map(AlikeTitle::as_poster).collect()
        }).await
    }

    /// The same title with what the lists know of it, such as its prizes. As it was when they don't answer.
    pub async fn about(&self, title: &AlikeTitle) -> AlikeTitle { self.filled_in(title).await }

    /// Other add-ons write genres and names in another language or leave them out, so the lists' own answer is asked for too.
    async fn filled_in(&self, title: &AlikeTitle) -> AlikeTitle {
        if !Wikidata::is_title(&title.id) { return title.clone() }
        let Ok(address) = Url::parse(&format!("https://v3-cinemeta.strem.io/meta/{}/{}.json", title.r#type, title.id)) else { return title.clone() };
        let found = self.titles.value(&title.id, address).await.and_then(|found| found.into_iter().next()).filter(|found| found.id == title.id);
        let Some(mut usual) = found else { return title.clone() };
        usual.genres = if usual.genres.is_empty() { title.genres.clone() } else {
            let more: Vec<String> = title.genres.iter().filter(|genre| AlikeGenres::LISTED.contains(&genre.as_str())).cloned().collect();
            AlikeGenres::joined(usual.genres, &more)
        };
        if usual.makers.is_empty() { usual.makers = title.makers.clone() }
        if usual.cast.is_empty() { usual.cast = title.cast.clone() }
        usual
    }

    async fn popular(&self, genres: &[String], r#type: &str) -> Vec<AlikeTitle> {
        let (r#type, more): (_, &[&'static str]) = if r#type == "series" { ("series", &AlikeGenres::LISTED_FOR_SERIES) } else { ("movie", &[]) };
        let listed = |genre: &String| AlikeGenres::LISTED.iter().chain(more).find(|one| *one == genre).copied();
        let pages: Vec<_> = genres.iter().filter_map(listed).take(MOST_GENRES).flat_map(|genre| (0..PAGES).map(move |number| PopularPage::new(r#type, genre, number)))
            .collect();
        self.lists.titles(&pages).await.unwrap_or_default()
    }
}
