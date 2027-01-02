//! The viewer's profile on Letterboxd.

use super::{LetterboxdDiary, LetterboxdExport, LetterboxdFeed, LetterboxdFilm, LetterboxdFilms, LetterboxdFinder};
use crate::anime::{Fetch, PublicList};
use crate::core::Url;
use crate::platform::{Lane, Later};
use crate::title::AlikeTitle;
use pplay_base::{Date, Signal, blocking, places};
use pplay_draw::Picture;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// Whose profile on Letterboxd is the viewer's.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LetterboxdProfile {
    pub username: String,
    /// The one that is shown, which can have spaces and more.
    pub name: String,
}

impl LetterboxdProfile {
    pub fn new(username: &str, name: &str) -> LetterboxdProfile { LetterboxdProfile { username: username.to_owned(), name: name.to_owned() } }

    /// Its page there.
    pub fn page(&self) -> Option<Url> { LetterboxdProfile::page_of(&self.username) }

    /// The feed of its diary, which Letterboxd offers to everyone.
    pub fn diary(&self) -> Option<Url> { self.page()?.join("rss/").ok() }

    pub fn page_of(username: &str) -> Option<Url> {
        if !LetterboxdProfile::is_username(username) { return None }
        Url::parse(&format!("https://letterboxd.com/{}/", username.to_lowercase())).ok()
    }

    pub fn is_username(text: &str) -> bool { (2..=30).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') }

    fn is_of(&self, username: &str) -> bool { self.username.eq_ignore_ascii_case(username) }
}

/// Makes a picture out of what Letterboxd sent, no larger than it is ever shown, which is 288 pixels. `None` for what isn't one. `pplay_pictures` can.
pub type ReadsPicture = fn(&[u8]) -> Option<Picture>;
static READS: OnceLock<ReadsPicture> = OnceLock::new();

/// The viewer's profile on Letterboxd: the name, the picture that stands in the corner that leads to Settings, and the films they
/// have watched and rated.
///
/// The viewer signs in on Letterboxd's own page (`LetterboxdVisit`), and rates and reviews there too. The only thing that PPlay
/// asks for by itself is the public feed of their diary, now and then. Window's thread only.
#[derive(Clone)]
pub struct Letterboxd(Rc<Inner>);

struct Inner {
    profile: Signal<Option<LetterboxdProfile>>,
    portrait: Signal<Option<Picture>>,
    films: Signal<Arc<LetterboxdFilms>>,
    loved: Signal<Arc<Vec<AlikeTitle>>>,
    folder: PathBuf,
    fetch: Fetch,
    reads: ReadsPicture,
    finder: RefCell<LetterboxdFinder>,
    /// Every change to the films and to the files waits for the one before it, and the first reads what is on the device.
    changing: Lane,
    asked: Cell<Option<Date>>,
    is_pretending: Cell<bool>,
    forgets_pages: RefCell<Option<ForgetsPages>>,
}

/// Takes away what Letterboxd's pages left on this device.
type ForgetsPages = Rc<dyn Fn() -> Later<()>>;

pplay_base::shared!(Letterboxd);

impl Letterboxd {
    fn new() -> Letterboxd {
        let reads = READS.get().copied().unwrap_or(|_| None);
        #[cfg(debug_assertions)]
        if crate::core::Demo::is_on() { return Letterboxd::with(crate::core::Demo::folder().join("Letterboxd"), PublicList::live(), reads) }
        Letterboxd::with(places::kept().join("Letterboxd"), PublicList::live(), reads)
    }

    /// Said once, before anyone asks for `shared`.
    pub fn reads_pictures_with(reads: ReadsPicture) { let _ = READS.set(reads); }

    pub fn with(folder: PathBuf, fetch: Fetch, reads: ReadsPicture) -> Letterboxd {
        let finder = LetterboxdFinder::new(&folder, fetch.clone());
        let profile = std::fs::read(folder.join("Profile.json")).ok().and_then(|data| serde_json::from_slice::<LetterboxdProfile>(&data).ok())
            .filter(|saved| LetterboxdProfile::is_username(&saved.username));
        let letterboxd = Letterboxd(Rc::new(Inner {
            profile: Signal::new(profile.clone()), portrait: Signal::default(), films: Signal::default(), loved: Signal::default(), folder, fetch, reads,
            finder: RefCell::new(finder), changing: Lane::default(), asked: Cell::new(None), is_pretending: Cell::new(false), forgets_pages: RefCell::default(),
        }));
        if let Some(saved) = profile {
            let inner = letterboxd.0.clone();
            drop(letterboxd.0.changing.add(async move {
                // Thousands of films take a moment, and so does a picture.
                let (picture, diary) = (inner.folder.join("Portrait"), inner.folder.join("Diary.json"));
                let portrait = blocking(move || reads(&std::fs::read(picture).ok()?)).await;
                if !inner.is_still(&saved.username) { return }
                if portrait.is_some() && inner.portrait.peek().is_none() { inner.portrait.put(portrait) }
                let films = blocking(move || LetterboxdFilms::read(&diary)).await;
                if let Some(films) = films && inner.is_still(&saved.username) { inner.films.put(Arc::new(films)) }
            }));
        }
        letterboxd
    }

    /// Letterboxd's pages keep what they need in a place of their own, so that the viewer stays signed in there. Whoever shows them takes that away.
    pub fn forgets_pages_with(&self, forget: impl Fn() -> Later<()> + 'static) { *self.0.forgets_pages.borrow_mut() = Some(Rc::new(forget)) }

    pub fn profile(&self) -> Option<LetterboxdProfile> { self.0.profile.get() }
    pub fn has_profile(&self) -> bool { self.0.profile.with(Option::is_some) }
    /// `None` also for a profile whose picture wasn't found.
    pub fn portrait(&self) -> Option<Picture> { self.0.portrait.get() }
    pub fn films(&self) -> Arc<LetterboxdFilms> { self.0.films.get() }
    /// The films they rated 4 stars or more, or liked, the newest first, with their ids at IMDb. Empty when nobody is signed in.
    pub fn loved(&self) -> Arc<Vec<AlikeTitle>> { self.0.loved.get() }
    /// The same, without noting who reads it.
    pub(super) fn known_profile(&self) -> Option<LetterboxdProfile> { self.0.profile.peek() }

    /// - `picture`: as it came from Letterboxd. Without one, the last picture stays if the profile is the same.
    pub fn keep(&self, new: LetterboxdProfile, picture: Option<Vec<u8>>) -> impl Future<Output = ()> + use<> {
        let inner = self.0.clone();
        let is_known = LetterboxdProfile::is_username(&new.username);
        let is_same = is_known && inner.is_still(&new.username);
        if is_known {
            inner.profile.set(Some(new.clone()));
            if !is_same {
                inner.portrait.set(None);
                inner.forget_films();
            }
        }
        let lane = inner.changing.clone();
        lane.add(async move {
            if !is_known { return }
            let (folder, reads, username) = (inner.folder.clone(), inner.reads, new.username.clone());
            let made = blocking(move || {
                if let Ok(json) = serde_json::to_vec(&new) { let _ = places::write_whole(&folder.join("Profile.json"), &json); }
                let (place, made) = (folder.join("Portrait"), picture.as_deref().and_then(reads));
                if let Some(picture) = picture.filter(|_| made.is_some()) { let _ = places::write_whole(&place, &picture); }
                    else if !is_same { let _ = std::fs::remove_file(place); }
                made
            }).await;
            if made.is_some() && inner.is_still(&username) { inner.portrait.put(made) }
        })
    }

    /// Takes away the profile, and what Letterboxd's pages left on this device.
    pub async fn sign_out(&self) {
        let inner = &self.0;
        inner.profile.set(None);
        inner.portrait.set(None);
        inner.forget_films();
        let folder = inner.folder.clone();
        inner.changing.add(async move { blocking(move || { let _ = std::fs::remove_dir_all(folder); }).await }).await;
        let forget = inner.forgets_pages.borrow().clone();
        if let Some(forget) = forget { forget().await }
    }

    // The films

    /// Reads the newest lines of the diary, unless that was a short while ago. Whatever goes wrong only means that nothing is new.
    pub async fn refresh(&self, at_once: bool) {
        let inner = &self.0;
        let Some(profile) = inner.profile.peek().filter(|_| !inner.is_pretending.get()) else { return };
        let Some(address) = profile.diary() else { return };
        if !at_once && inner.asked.get().is_some_and(|asked| asked.age() < 30.0 * 60.0) { return }
        inner.asked.set(Some(Date::now()));
        if let Some((200, answer)) = (inner.fetch)(address).await && inner.is_still(&profile.username)
            && let Some(entries) = blocking(move || LetterboxdFeed::read(&answer)).await {
            self.change(move |diary| diary.take(&entries)).await;
        }
        self.find_loved().await;
    }

    /// Takes over the file that Letterboxd makes of everything the viewer has there. False when it isn't such a file.
    pub async fn bring_in(&self, file: Vec<u8>) -> bool {
        let now = Date::now();
        if self.0.profile.peek().is_none() { return false }
        let Some(diary) = blocking(move || LetterboxdExport::read(&file, now)).await else { return false };
        self.change(move |films| *films = diary).await;
        // The feed knows who wrote what in the last minutes, and the ids of the loved ones are still to be found.
        self.refresh(true).await;
        true
    }

    pub async fn rate(&self, name: &str, year: Option<i64>, rating: f64) {
        let (name, day) = (name.to_owned(), LetterboxdFeed::day(Date::now()));
        self.change(move |diary| diary.rate(&name, year, rating, &day)).await;
    }

    fn change<Change: FnOnce(&mut LetterboxdDiary) + Send + 'static>(&self, change: Change) -> impl Future<Output = ()> + use<Change> {
        let inner = self.0.clone();
        let owner = inner.profile.peek().map(|profile| profile.username);
        let lane = inner.changing.clone();
        lane.add(async move {
            let Some(owner) = owner else { return };
            let old = inner.films.peek();
            let made = blocking(move || {
                let mut new = old.diary.clone();
                change(&mut new);
                if new == old.diary { return None }
                let data = serde_json::to_vec(&new).ok();
                Some((LetterboxdFilms::new(new), data))
            }).await;
            let Some((new, data)) = made.filter(|_| inner.is_still(&owner)) else { return };
            inner.films.put(Arc::new(new));
            let file = inner.folder.join("Diary.json");
            if let Some(data) = data { blocking(move || { let _ = places::write_whole(&file, &data); }).await }
        })
    }

    async fn find_loved(&self) {
        let inner = &self.0;
        let Some(owner) = inner.profile.peek().map(|profile| profile.username) else { return };
        inner.changing.flush().await;
        let (films, finder) = (inner.films.peek(), inner.finder.borrow().clone());
        let loved: Vec<LetterboxdFilm> = blocking(move || films.diary.loved().into_iter().take(LetterboxdFinder::MOST).cloned().collect()).await;
        let found = Arc::new(finder.titles(&loved).await);
        if inner.is_still(&owner) { inner.loved.set(found) }
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) {
        let finder = self.0.finder.borrow().clone();
        finder.flush().await;
        self.0.changing.flush().await;
    }

    /// A made-up profile for looking at pages, kept nowhere.
    #[cfg(debug_assertions)]
    pub fn pretend(&self, profile: LetterboxdProfile, portrait: Option<Picture>, films: Vec<LetterboxdFilm>) {
        self.0.is_pretending.set(true);
        self.0.profile.set(Some(profile));
        self.0.portrait.put(portrait);
        self.0.films.put(Arc::new(LetterboxdFilms::new(LetterboxdDiary::new(films, Some(Date::now())))));
    }
}

impl Inner {
    /// Another one can sign in while something is on its way.
    fn is_still(&self, username: &str) -> bool { self.profile.peek_with(|profile| profile.as_ref().is_some_and(|profile| profile.is_of(username))) }

    fn forget_films(&self) {
        self.films.set(Arc::default());
        self.loved.set(Arc::default());
        self.asked.set(None);
        let old = self.finder.replace(LetterboxdFinder::new(&self.folder, self.fetch.clone()));
        let folder = self.folder.clone();
        drop(self.changing.add(async move {
            old.flush().await;
            blocking(move || for file in ["Diary.json", "Found.json"] { let _ = std::fs::remove_file(folder.join(file)); }).await
        }));
    }
}
