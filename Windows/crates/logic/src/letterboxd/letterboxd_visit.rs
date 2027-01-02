//! One visit to Letterboxd's own pages.

use super::{Letterboxd, LetterboxdProfile};
use crate::core::Url;
use crate::lists::ListWords;
use crate::platform::Later;
use pplay_base::net::{self, Ask, Cache};
use pplay_base::{Signal, blocking, exec, spawn};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The view that shows a page of the web. It tells the visit what happens in it: `began`, `finished`, `stopped` and so on.
///
/// Its pages keep what they need in a place of their own, so that the viewer stays signed in there. `Letterboxd::forgets_pages_with` takes that away.
pub trait LetterboxdWeb {
    fn url(&self) -> Option<Url>;
    fn load(&self, page: Url);
    fn reload(&self);
    /// What the lines return, run as the body of a function of their own, apart from the page's own scripts. `None` if they fail.
    fn run(&self, lines: &str) -> Later<Option<Value>>;
    /// Everything that Letterboxd's pages have noted.
    fn cookies(&self) -> Later<Vec<Cookie>>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cookie { pub name: String, pub value: String, pub domain: String }

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    SignIn,
    Look,
    BringIn,
    Film(VisitFilm),
    /// To look for lists with these words. Nothing is read there.
    Lists(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VisitFilm {
    /// IMDb's.
    pub id: String,
    pub name: String,
    pub year: Option<i64>,
}

impl VisitFilm {
    /// Letterboxd finds its own page for it.
    pub fn page(&self) -> Option<Url> { if VisitFilm::is_known(&self.id) { Url::parse(&format!("https://letterboxd.com/imdb/{}/", self.id)).ok() } else { None } }

    pub fn is_known(id: &str) -> bool {
        id.strip_prefix("tt").is_some_and(|number| (5..=12).contains(&number.len()) && number.bytes().all(|byte| byte.is_ascii_digit()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum VisitStep {
    /// The page is the viewer's to use.
    Page,
    /// The viewer is signed in, and the profile is being opened. Or the file with all films is on its way.
    Reading,
    Done,
    Failed(String),
    /// The file with all films didn't come, or it was something else.
    NoFile,
}

/// What a page says about the profile it shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VisitFound { pub name: Option<String>, pub picture: Option<Url> }

/// What becomes of a page or a file that is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPolicy { Allow, Cancel, Download }

type FetchPicture = Rc<dyn Fn(Url) -> Later<Option<Vec<u8>>>>;

/// One visit to Letterboxd's own pages: to sign in, to look at the profile, to rate and review a film, to look for lists, or to get the file with
/// all films.
///
/// The viewer does everything there. When their own profile is on the page, PPlay takes the name and the picture from it, and from
/// a film's page their rating. What is typed into the page is never read. If Letterboxd asks whether a person is there, the viewer answers that too.
pub struct LetterboxdVisit {
    pub purpose: Purpose,
    step: Signal<VisitStep>,
    is_loading: Signal<bool>,
    web: Rc<dyn LetterboxdWeb>,
    keeper: Letterboxd,
    fetch: FetchPicture,
    went_to_profile: Cell<bool>,
    /// The page of the film that the visit is for.
    film_page: RefCell<Option<String>>,
    has_left: Cell<bool>,
    file: RefCell<Option<PathBuf>>,
    open_link: RefCell<Option<Rc<dyn Fn(Url)>>>,
}

/// The profile's own picture first, then the small one of whoever is signed in. Pictures of others on the page are left alone.
const READER: &str = r#"
const places = ['.profile-avatar img', '.profile-summary .avatar img', '.profile-header .avatar img', '#avatar-zoom img'];
const small = ['.nav-account img', '.main-nav .avatar img', 'header .avatar img'];
const isAvatar = address => /\/avatar/.test(address || '');
const find = list => {
    for (const place of list) {
        const image = document.querySelector(place);
        const address = image && [image.currentSrc, image.src].find(isAvatar);
        if (address) return { picture: address, name: image.alt || '' };
    }
    return null;
};
const card = document.querySelector('meta[property="og:image"]')?.content;
const shown = document.querySelector('.profile-name .displayname, .person-display-name .displayname, .profile-summary .displayname');
const found = find(places) || (isAvatar(card) ? { picture: card, name: '' } : null) || find(small) || { picture: null, name: '' };
return { picture: found.picture, name: (shown?.textContent || '').trim() || found.name };
"#;

/// Only the stars among the film's own buttons: those in a review that is still being written can change.
const RATING_READER: &str = r#"
const stars = document.querySelector('#userpanel .rateit-range[aria-valuenow], .actions-panel .rateit-range[aria-valuenow]');
if (!stars) return null;
const now = Number(stars.getAttribute('aria-valuenow')), most = Number(stars.getAttribute('aria-valuemax'));
return most === 5 || most === 10 ? now / most : null;
"#;

/// No one's file is nearly as large.
const LARGEST_FILE: u64 = 64 << 20;

impl LetterboxdVisit {
    pub fn new(purpose: Purpose, web: Rc<dyn LetterboxdWeb>) -> Rc<LetterboxdVisit> {
        LetterboxdVisit::with(purpose, web, Letterboxd::shared().clone(), Rc::new(|address| Box::pin(live(address))))
    }

    pub fn with(purpose: Purpose, web: Rc<dyn LetterboxdWeb>, keeper: Letterboxd, fetch: FetchPicture) -> Rc<LetterboxdVisit> {
        Rc::new(LetterboxdVisit {
            purpose, step: Signal::new(VisitStep::Page), is_loading: Signal::new(true), web, keeper, fetch, went_to_profile: Cell::new(false), film_page: RefCell::default(),
            has_left: Cell::new(false), file: RefCell::default(), open_link: RefCell::default(),
        })
    }

    pub fn step(&self) -> VisitStep { self.step.get() }
    pub fn is_loading(&self) -> bool { self.is_loading.get() }

    /// - `open_link`: for links that lead away from Letterboxd.
    pub fn start(&self, open_link: impl Fn(Url) + 'static) {
        *self.open_link.borrow_mut() = Some(Rc::new(open_link));
        if self.web.url().is_none() { self.load(self.first_page()) }
    }

    pub fn try_again(&self) {
        self.step.set(VisitStep::Page);
        if self.web.url().is_some() { return self.web.reload() }
        self.load(if self.went_to_profile.get() { self.keeper.known_profile().and_then(|profile| profile.page()) } else { self.first_page() })
    }

    /// The viewer closed the page. What they did there comes back with it.
    pub fn leave(self: &Rc<Self>) {
        let Purpose::Film(film) = &self.purpose else { return };
        if self.has_left.replace(true) { return }
        // The page has to stay there until it was read.
        let (visit, film, page) = (self.clone(), film.clone(), self.film_page.borrow().clone());
        spawn(async move {
            if page.is_some() && visit.web.url().map(|address| address.path().to_owned()) == page && let Some(rating) = LetterboxdVisit::rating(&*visit.web).await {
                visit.keeper.rate(&film.name, film.year, rating).await;
            }
            visit.keeper.refresh(true).await;
        });
        let keeper = self.keeper.clone();
        spawn(async move {
            // The feed can be a little behind.
            exec::seconds(60.0).await;
            keeper.refresh(true).await;
        });
    }

    fn first_page(&self) -> Option<Url> {
        match &self.purpose {
            Purpose::SignIn => None,
            Purpose::Look => self.keeper.known_profile().and_then(|profile| profile.page()),
            Purpose::BringIn => Url::parse("https://letterboxd.com/settings/data/").ok(),
            Purpose::Film(film) => film.page(),
            Purpose::Lists(words) => ListWords::letterboxd_search(words),
        }
    }

    fn load(&self, page: Option<Url>) {
        let Some(page) = page.or_else(|| Url::parse("https://letterboxd.com/sign-in/").ok()) else { return };
        self.is_loading.set(true);
        self.web.load(page);
    }

    // Whose page it is

    /// Letterboxd itself notes who is signed in, for its own pages.
    async fn signed_in_as(&self) -> Option<String> { LetterboxdVisit::username(&self.web.cookies().await) }

    pub fn username(cookies: &[Cookie]) -> Option<String> {
        let cookie = cookies.iter().find(|cookie| cookie.name == "letterboxd.signed.in.as" && belongs(&cookie.domain, "letterboxd.com"))?;
        LetterboxdProfile::is_username(&cookie.value).then(|| cookie.value.clone())
    }

    fn is_known(&self, username: &str) -> bool { self.keeper.known_profile().is_some_and(|profile| profile.username.to_lowercase() == username.to_lowercase()) }

    async fn arrived(&self) {
        if matches!(self.purpose, Purpose::Lists(_)) { return }
        let Some(address) = self.web.url().filter(LetterboxdVisit::is_letterboxd) else { return };
        if matches!(self.purpose, Purpose::Film(_)) && self.film_page.borrow().is_none() && address.path().starts_with("/film/") {
            *self.film_page.borrow_mut() = Some(address.path().to_owned());
        }
        let signed_in = self.signed_in_as().await;
        let own = || if self.purpose == Purpose::Look { self.keeper.known_profile().map(|profile| profile.username) } else { None };
        let Some(username) = signed_in.or_else(own) else { return };
        if LetterboxdVisit::is_profile(&address, &username) {
            self.take_profile(&username, address).await;
        } else if self.purpose == Purpose::SignIn && !self.went_to_profile.get() {
            // Kept at once, so that a picture that can't be read costs nothing but the picture.
            if !self.is_known(&username) { drop(self.keeper.keep(LetterboxdProfile::new(&username, &username), None)) }
            self.went_to_profile.set(true);
            self.step.set(VisitStep::Reading);
            self.load(LetterboxdProfile::page_of(&username));
        }
    }

    async fn take_profile(&self, username: &str, address: Url) {
        let found = LetterboxdVisit::read(&*self.web).await;
        // The viewer may have gone on in the meantime.
        if self.web.url() != Some(address) { return }
        let picture = match found.picture.filter(LetterboxdVisit::is_picture) { Some(place) => (self.fetch)(place).await, None => None };
        let known = self.keeper.known_profile().filter(|_| self.is_known(username)).map(|profile| profile.name);
        let has_picture = picture.is_some();
        self.keeper.keep(LetterboxdProfile { username: username.to_owned(), name: found.name.or(known).unwrap_or_else(|| username.to_owned()) }, picture).await;
        if self.purpose != Purpose::SignIn { return }
        // Without a picture the page is shown: it may be asking the viewer something first.
        self.step.set(if has_picture { VisitStep::Done } else { VisitStep::Page });
    }

    /// Reads what the page shows. It runs apart from the page's own scripts.
    pub async fn read(web: &dyn LetterboxdWeb) -> VisitFound {
        let Some(answer) = web.run(READER).await else { return VisitFound::default() };
        let text = |key: &str| answer.get(key).and_then(Value::as_str);
        VisitFound {
            name: text("name").map(str::trim).filter(|name| !name.is_empty()).map(|name| name.chars().take(80).collect()),
            picture: text("picture").and_then(|picture| Url::parse(picture).ok()),
        }
    }

    /// The viewer's own rating on a film's page, up to 5. `None` without one, and for a page that is made in another way.
    pub async fn rating(web: &dyn LetterboxdWeb) -> Option<f64> {
        let halves = web.run(RATING_READER).await?.as_f64()? * 10.0;
        ((1.0..=10.0).contains(&halves) && (halves - halves.round()).abs() < 0.01).then(|| halves.round() / 2.0)
    }

    // The file with all films

    async fn take_file(&self, file: PathBuf) {
        let data = blocking(move || {
            let data = std::fs::metadata(&file).ok().filter(|facts| facts.len() <= LARGEST_FILE).and_then(|_| std::fs::read(&file).ok());
            let _ = std::fs::remove_file(&file);
            data
        }).await;
        let Some(data) = data else { return self.step.set(VisitStep::NoFile) };
        // The viewer may have signed in as someone else on the way.
        if let Some(username) = self.signed_in_as().await.filter(|username| !self.is_known(username)) {
            self.keeper.keep(LetterboxdProfile::new(&username, &username), None).await;
        }
        let has_come = self.keeper.bring_in(data).await;
        self.step.set(if has_come { VisitStep::Done } else { VisitStep::NoFile });
    }

    // Addresses

    pub fn is_letterboxd(address: &Url) -> bool { address.scheme() == "https" && belongs(address.host_str().unwrap_or_default(), "letterboxd.com") }

    pub fn is_profile(address: &Url, username: &str) -> bool {
        LetterboxdVisit::is_letterboxd(address) && address.path().to_lowercase().split('/').filter(|part| !part.is_empty()).eq([username.to_lowercase().as_str()])
    }

    /// Only from where Letterboxd keeps its pictures.
    pub fn is_picture(address: &Url) -> bool {
        address.scheme() == "https" && ["ltrbxd.com", "letterboxd.com"].iter().any(|site| belongs(address.host_str().unwrap_or_default(), site))
    }

    // What the page does

    pub fn began(&self) { self.is_loading.set(true) }

    pub fn finished(self: &Rc<Self>) {
        self.is_loading.set(false);
        let visit = self.clone();
        spawn(async move { visit.arrived().await });
    }

    /// The page didn't come. Not for when another one was asked for before this one was there, or a link went to the browser.
    pub fn stopped(&self, reason: String) {
        self.is_loading.set(false);
        self.step.set(VisitStep::Failed(reason));
    }

    /// The same where it stopped for a good reason.
    pub fn turned_away(&self) { self.is_loading.set(false) }

    /// What shows the page broke down.
    pub fn broke(&self) { self.web.reload() }

    /// Links that lead away open in the browser. Where signing in leads by itself is left alone.
    /// - `is_clicked`: it is a link that the viewer clicked.
    /// - `is_file`: the page asks for it to be saved.
    pub fn goes_to(&self, address: &Url, is_clicked: bool, is_file: bool) -> WebPolicy {
        if is_file { return self.file_policy() }
        if !is_clicked || LetterboxdVisit::is_letterboxd(address) { return WebPolicy::Allow }
        let open = self.open_link.borrow().clone();
        if let Some(open) = open.filter(|_| ["http", "https"].contains(&address.scheme())) { open(address.clone()) }
        WebPolicy::Cancel
    }

    /// The only file that is wanted is the one with all films.
    /// - `way`: what the answer says as `Content-Disposition`.
    pub fn answers(&self, can_be_shown: bool, way: Option<&str>) -> WebPolicy {
        let is_file = !can_be_shown || way.is_some_and(|way| way.to_lowercase().starts_with("attachment"));
        if is_file { self.file_policy() } else { WebPolicy::Allow }
    }

    fn file_policy(&self) -> WebPolicy { if self.purpose == Purpose::BringIn { WebPolicy::Download } else { WebPolicy::Cancel } }

    /// A file begins to come. Gives the place to put it.
    pub fn file_begins(&self, folder: &Path) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.is_loading.set(false);
        self.step.set(VisitStep::Reading);
        let place = folder.join(format!("letterboxd-{}-{}.zip", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        *self.file.borrow_mut() = Some(place.clone());
        place
    }

    pub fn file_is_here(self: &Rc<Self>) {
        let Some(file) = self.file.take() else { return self.step.set(VisitStep::NoFile) };
        let visit = self.clone();
        spawn(async move { visit.take_file(file).await });
    }

    pub fn file_failed(&self) {
        if let Some(file) = self.file.take() { spawn(async move { blocking(move || { let _ = std::fs::remove_file(file); }).await }); }
        self.step.set(VisitStep::NoFile);
    }

    /// What wants a window of its own gets this one.
    pub fn wants_window(&self, page: Url) { self.web.load(page) }
}

fn belongs(host: &str, site: &str) -> bool { let host = host.to_lowercase(); host == site || host.strip_suffix(site).is_some_and(|rest| rest.ends_with('.')) }

/// Without cookies, and at most as large as a picture is.
async fn live(address: Url) -> Option<Vec<u8>> {
    let answer = net::fetch(Ask::get(address).timeout(Duration::from_secs(15)).cache(Cache::Ignore).most((8 << 20) - 1)).await.ok()?;
    (answer.status == 200).then(|| answer.body.into())
}
