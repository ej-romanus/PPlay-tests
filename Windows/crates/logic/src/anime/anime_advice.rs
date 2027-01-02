//! Which copies of an anime are recommended.

use super::{AnimeEntry, AnimeIndex, AnimeNumber, AnimeRelease, Fetch, KeptAnswers, Now, PublicList, ReleaseAdvice, Site};
use crate::core::Url;
use pplay_base::{Date, Signal, places};
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::PathBuf;
use std::rc::Rc;

/// Looks up which copies of an anime SeaDex recommends. SeaDex is a public list; it hears the numbers of the seasons on
/// AniList, and nothing else.
#[derive(Clone)]
pub struct ReleaseLibrary {
    index: AnimeIndex,
    answers: KeptAnswers<Vec<AnimeRelease>>,
}

pplay_base::shared!(ReleaseLibrary);

const DAY: f64 = 24.0 * 60.0 * 60.0;

impl ReleaseLibrary {
    fn new() -> ReleaseLibrary { ReleaseLibrary::with(AnimeIndex::shared().clone(), places::cache().join("Releases.json"), PublicList::live(),
        Rc::new(Date::now)) }

    pub fn with(index: AnimeIndex, file: PathBuf, fetch: Fetch, now: Now) -> ReleaseLibrary {
        // What is listed changes now and then, and what isn't can be soon.
        let lasts = |releases: &Vec<AnimeRelease>| if releases.is_empty() { DAY } else { 3.0 * DAY };
        ReleaseLibrary { index, answers: KeptAnswers::new(file, 80, fetch, now, AnimeRelease::read, None, lasts) }
    }

    /// `None` for what isn't anime, isn't on SeaDex, or isn't known.
    pub async fn advice(&self, video: &str, genres: &[String]) -> Option<ReleaseAdvice> {
        let number = AnimeNumber::of(video)?;
        let mut entries = if number.site == Site::Anilist { vec![AnimeEntry { anilist: number.number.parse().ok(), ..AnimeEntry::default() }] }
            else { self.index.entries(video, genres).await.unwrap_or_default() };
        let near = ReleaseLibrary::near(&entries, &number);
        // The one that is wanted comes first, should there be more than fit in an address.
        entries.sort_by_key(|entry| !near.contains(&entry.anilist.unwrap_or(0)));
        let address = ReleaseLibrary::address(entries.iter().filter_map(|entry| entry.anilist))?;
        ReleaseAdvice::new(&self.answers.value(&number.key(), address).await?, &near)
    }

    /// Which of the entries the video can be from. A season is often split in two, so it can be more than one.
    pub fn near(entries: &[AnimeEntry], number: &AnimeNumber) -> FxHashSet<i64> {
        let is_one_of_many = !number.site.is_for_anime() && entries.len() > 1;
        entries.iter().filter(|entry| match number.season {
            _ if !is_one_of_many => true,
            Some(season) => entry.season == Some(season),
            None => entry.media.as_deref() == Some("MOVIE"),
        }).filter_map(|entry| entry.anilist).collect()
    }

    fn address(numbers: impl Iterator<Item = i64>) -> Option<Url> {
        let filter = numbers.take(40).map(|number| format!("alID={number}")).collect::<Vec<_>>().join("||");
        if filter.is_empty() { return None }
        let mut address = Url::parse("https://seadex.moe/api/collections/entries/records").ok()?;
        address.query_pairs_mut().append_pair("filter", &filter).append_pair("expand", "trs")
            .append_pair("fields", "alID,expand.trs.infoHash,expand.trs.releaseGroup,expand.trs.isBest,expand.trs.tags,expand.trs.files")
            .append_pair("perPage", "40").append_pair("skipTotal", "true");
        Some(address)
    }
}

/// What is known by now, for the screens. Nothing waits for it: until it is there, sources stand in their usual order.
pub struct AnimeAdvice {
    /// By the id of a film or episode.
    found: Signal<FxHashMap<String, ReleaseAdvice>>,
    library: ReleaseLibrary,
}

pplay_base::shared!(AnimeAdvice);

impl AnimeAdvice {
    fn new() -> AnimeAdvice { AnimeAdvice::with(ReleaseLibrary::shared().clone()) }

    pub fn with(library: ReleaseLibrary) -> AnimeAdvice { AnimeAdvice { found: Signal::new(FxHashMap::default()), library } }

    pub fn known(&self, video: Option<&str>) -> Option<ReleaseAdvice> { video.and_then(|video| self.found.with(|found| found.get(video).cloned())) }

    fn knows(&self, video: &str) -> bool { self.found.peek_with(|found| found.contains_key(video)) }

    /// True if there is something new to know.
    pub async fn ask(&self, video: &str, genres: &[String]) -> bool {
        if self.knows(video) { return false }
        let Some(advice) = self.library.advice(video, genres).await.filter(|_| !self.knows(video)) else { return false };
        self.found.update(|found| { found.insert(video.to_owned(), advice); });
        true
    }
}
