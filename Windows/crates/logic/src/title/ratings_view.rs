//! What the sites think on a title's page, and the page of Settings with the viewer's own key for MDBList.

use super::{KeyAnswer, Rating, RatingsKey, RatingsLibrary};
use crate::lists::MdbList;
use crate::shell::TitleRef;
use pplay_base::{Signal, blocking, spawn, tr};
use std::cell::Cell;
use std::rc::Rc;

/// What the sites think of one title, as its page waits for it.
#[derive(Default)]
pub struct PageRatings {
    /// All but IMDb's. Metacritic's stands beside that, after the year, and the others below.
    pub ratings: Signal<Vec<Rating>>,
    /// There is a key for them, and no answer yet.
    pub waits: Signal<bool>,
    has_rated: Cell<bool>,
}

impl PageRatings {
    /// Each time the page comes on screen.
    pub async fn ask(&self, library: &RatingsLibrary, title: &TitleRef) {
        // The keychain takes a moment.
        if !self.has_rated.get() && blocking(RatingsLibrary::has_key).await { self.waits.set(true) }
        let found = library.ratings(title).await;
        self.has_rated.set(true);
        self.ratings.set(found);
        self.waits.set(false);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyStep { #[default] Resting, Checking, Refused, Unreachable, NotSaved }

/// The page of Settings where the viewer's own key for MDBList goes.
pub struct RatingsPage {
    /// `None` until it was looked for.
    pub has_key: Signal<Option<bool>>,
    pub key: Signal<String>,
    pub step: Signal<KeyStep>,
}

impl RatingsPage {
    pub fn new() -> Rc<RatingsPage> {
        let page = Rc::new(RatingsPage { has_key: Signal::default(), key: Signal::default(), step: Signal::default() });
        let here = Rc::downgrade(&page);
        spawn(async move {
            let has_key = blocking(|| RatingsKey::saved().is_some()).await;
            if let Some(page) = here.upgrade() && page.has_key.peek().is_none() { page.has_key.set(Some(has_key)) }
        });
        page
    }

    pub fn about() -> String {
        tr!("IMDb’s and Metacritic’s scores stand beside a title’s year. Metacritic’s is there for most films and a few series. With a free key from MDBList it is there for more of them, and Rotten Tomatoes and Letterboxd come with it. Search then also answers questions such as “highest rated film on Letterboxd”, and finds the lists that people keep.")
    }

    pub fn who_hears_what() -> String {
        tr!("PPlay asks Wikidata, an open list, for Metacritic’s score, and MDBList only with your key. Both get the IMDb ids of the titles you open and of the one at the top of Home. MDBList also gets what you ask Search for when it is a question or a list. The key stays on this device.")
    }

    /// Where one gets a key.
    pub const SITE: &'static str = "https://mdblist.com/preferences/";

    pub fn problem(step: KeyStep) -> Option<String> {
        match step {
            KeyStep::Resting | KeyStep::Checking => None,
            KeyStep::Refused => Some(tr!("MDBList doesn’t accept this key. Copy it again from your page there.")),
            KeyStep::Unreachable => Some(tr!("MDBList didn’t answer. Check your connection, then try again.")),
            KeyStep::NotSaved => Some(tr!("The key works, but it couldn’t be kept on this device. Try again.")),
        }
    }

    /// The field has other words.
    pub fn typed(&self, key: String) {
        self.key.set(key);
        if self.step.peek() != KeyStep::Checking { self.step.set(KeyStep::Resting) }
    }

    pub fn can_check(&self) -> bool { self.step.get() != KeyStep::Checking && self.key.with(|key| !key.trim().is_empty()) }

    pub fn check(self: &Rc<Self>, library: RatingsLibrary) {
        let typed = self.key.peek().trim().to_owned();
        if typed.is_empty() || self.step.peek() == KeyStep::Checking { return }
        self.step.set(KeyStep::Checking);
        let page = self.clone();
        spawn(async move {
            page.step.set(match library.check(&typed).await {
                KeyAnswer::Works if !RatingsKey::save(&typed) => KeyStep::NotSaved,
                KeyAnswer::Works => {
                    page.key.set(String::new());
                    page.has_key.set(Some(true));
                    KeyStep::Resting
                }
                KeyAnswer::Refused => KeyStep::Refused,
                KeyAnswer::Unreachable => KeyStep::Unreachable,
            });
        });
    }

    pub fn remove(&self, library: &RatingsLibrary) {
        if !RatingsKey::remove() { return }
        self.has_key.set(Some(false));
        library.forget();
        spawn(async { MdbList::shared().forget().await });
    }
}
