//! Looks for subtitles on the internet while a film plays.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use pplay_base::{Signal, TaskSlot, blocking, sleep};

use super::{OnlineSubtitle, ReleaseName, Spoken, SubtitleMatch};
use crate::anime::{Fetch, PublicList, Site};
use crate::core::Url;
use crate::player::PlayerSubtitle;
use crate::player::skips::{AnimeNumbers, VideoNumber};
use crate::shell::TitleRef;

/// Looks for subtitles on the internet while a film plays: for that film as soon as someone opens the list, or for another title that they
/// name, when what plays is a file or a link that nobody knows. Only a title's number is sent, never the file's name.
pub struct SubtitleSearch {
    /// The title that the viewer picked instead of what plays.
    pub other: Signal<Option<SearchSubject>>,
    /// The best for this copy first, and otherwise as the site has them.
    pub found: Signal<Vec<FoundSubtitle>>,
    pub state: Signal<SearchState>,
    /// What plays. `None` when only its file is known.
    film: Option<VideoNumber>,
    fetch: Fetch,
    work: TaskSlot,
    /// What the list is of now, or will be.
    asked: RefCell<Option<VideoNumber>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchSubject { pub name: String, pub number: VideoNumber }

#[derive(Clone, Debug, PartialEq)]
pub struct FoundSubtitle { pub subtitle: OnlineSubtitle, pub fits: SubtitleMatch }

impl FoundSubtitle { pub fn id(&self) -> &Url { &self.subtitle.url } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchState { #[default] Waiting, Seeking, Done, Failed }

impl SubtitleSearch {
    pub fn new(film: Option<VideoNumber>) -> Rc<SubtitleSearch> { SubtitleSearch::with(film, PublicList::live()) }

    pub fn with(film: Option<VideoNumber>, fetch: Fetch) -> Rc<SubtitleSearch> {
        Rc::new(SubtitleSearch {
            other: Signal::default(), found: Signal::default(), state: Signal::default(), film, fetch, work: TaskSlot::new(), asked: RefCell::new(None),
        })
    }

    /// The few that are the most likely to be right in that language, the best first. The others are left for the list.
    /// - `variant`: as in `Spoken`.
    /// - `address`: of the one that was picked for this film before.
    pub fn best(found: &[FoundSubtitle], language: &str, variant: Option<&str>, for_deaf: bool, address: Option<&str>) -> Vec<PlayerSubtitle> {
        let mut there: Vec<_> = found.iter().filter(|one| Spoken::code(&one.subtitle.language) == language).map(|one| {
            let kind = Spoken::variant(language, &one.subtitle.language);
            let of_kind = if kind == variant { 2 } else if kind.is_none() || variant.is_none() { 1 } else { 0 };
            ((address == Some(one.id().as_str()), of_kind, one.subtitle.is_for_deaf() == for_deaf, one.fits), one)
        }).collect();
        // Those that are alike stay as they were.
        there.sort_by(|one, other| other.0.cmp(&one.0));
        there.into_iter().take(3).map(|(_, one)| one.subtitle.for_player()).collect()
    }

    /// There is something to look for without asking the viewer.
    pub fn knows_film(&self) -> bool { self.film.is_some() }

    /// - `file`: what the film's file is called, to put those first that were made for it.
    pub fn look(self: &Rc<Self>, file: &str) {
        let Some(number) = self.other.peek_with(|other| other.as_ref().map(|other| other.number.clone())).or_else(|| self.film.clone()) else { return };
        if self.asked.borrow().as_ref() == Some(&number) && self.state.peek() != SearchState::Failed { return }
        *self.asked.borrow_mut() = Some(number.clone());
        self.found.set(Vec::new());
        self.state.set(SearchState::Seeking);
        let (this, fetch, file) = (Rc::downgrade(self), self.fetch.clone(), file.to_owned());
        self.work.start(async move {
            let list = ask(number, &fetch).await;
            let has_answer = list.is_some();
            let sorted = match list { Some(list) if !list.is_empty() => blocking(move || sort(list, &file)).await, _ => Vec::new() };
            let Some(this) = this.upgrade() else { return };
            this.found.set(sorted);
            this.state.set(if has_answer { SearchState::Done } else { SearchState::Failed });
        });
    }

    /// Another film or series. A series starts at the episode that plays, or at its first.
    pub fn pick(self: &Rc<Self>, title: &TitleRef, season: Option<i64>, episode: Option<i64>, file: &str) {
        let Some(mut number) = VideoNumber::of(title, if title.is_series() { None } else { Some(&title.id) }) else { return };
        if number.is_series {
            let film = self.film.as_ref();
            number.season = Some(season.or_else(|| film?.season).unwrap_or(1));
            number.episode = Some(episode.or_else(|| film?.episode).unwrap_or(1));
        }
        self.other.set(Some(SearchSubject { name: title.name.clone(), number }));
        self.look(file);
    }

    pub fn step(self: &Rc<Self>, season: i64, episode: i64, file: &str) { self.step_after(season, episode, file, Duration::from_millis(500)) }

    /// Each step waits a moment, because someone who wants episode 12 taps many times.
    pub fn step_after(self: &Rc<Self>, season: i64, episode: i64, file: &str, pause: Duration) {
        let Some(mut subject) = self.other.peek().filter(|subject| subject.number.is_series) else { return };
        let number = &mut subject.number;
        // Season 0 has the specials.
        number.season = Some((number.season.unwrap_or(1) + season).clamp(0, 99));
        number.episode = Some(if season == 0 { (number.episode.unwrap_or(1) + episode).clamp(1, 9999) } else { 1 });
        if self.other.peek_with(|other| other.as_ref() == Some(&subject)) { return }
        self.other.set(Some(subject));
        *self.asked.borrow_mut() = None;
        self.found.set(Vec::new());
        self.state.set(SearchState::Seeking);
        let (this, file) = (Rc::downgrade(self), file.to_owned());
        self.work.start(async move {
            sleep(pause).await;
            if let Some(this) = this.upgrade() { this.look(&file) }
        });
    }

    /// Back to what plays.
    pub fn forget_other(self: &Rc<Self>, file: &str) {
        if self.other.peek_with(Option::is_none) { return }
        self.work.cancel();
        self.other.set(None);
        *self.asked.borrow_mut() = None;
        self.found.set(Vec::new());
        self.state.set(SearchState::Waiting);
        self.look(file);
    }

    pub fn close(&self) { self.work.cancel() }
}

/// `None` when nobody answered.
async fn ask(video: VideoNumber, fetch: &Fetch) -> Option<Vec<OnlineSubtitle>> {
    let Some(address) = on_imdb(video, fetch).await.and_then(|known| OnlineSubtitle::address(&known)) else { return Some(Vec::new()) };
    let (status, answer) = fetch(address).await?;
    match status {
        // Nothing for this title, says the site.
        404 => Some(Vec::new()),
        // A few hundred files are half a megabyte.
        200 => blocking(move || OnlineSubtitle::read(&answer)).await,
        _ => None,
    }
}

/// Sites for anime have numbers of their own, and OpenSubtitles only knows IMDb's.
async fn on_imdb(video: VideoNumber, fetch: &Fetch) -> Option<VideoNumber> {
    if video.site == Site::Imdb { return Some(video) }
    let fetch = fetch.clone();
    let numbers = AnimeNumbers {
        json: Rc::new(move |address| {
            let asked = fetch(address);
            Box::pin(async move { asked.await.filter(|(status, _)| *status == 200).and_then(|(_, answer)| serde_json::from_slice(&answer).ok()) })
        }),
    };
    if video.is_series { return numbers.find(&video).await?.imdb }
    Some(VideoNumber { number: numbers.film(&video).await?, site: Site::Imdb, ..video })
}

fn sort(all: Vec<OnlineSubtitle>, file: &str) -> Vec<FoundSubtitle> {
    let film = ReleaseName::new(file);
    let mut found: Vec<FoundSubtitle> = all.into_iter().map(|subtitle| FoundSubtitle { fits: film.fits(&subtitle), subtitle }).collect();
    found.sort_by(|one, other| other.fits.cmp(&one.fits));
    found
}
