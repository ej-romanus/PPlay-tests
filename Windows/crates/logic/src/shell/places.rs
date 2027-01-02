//! Which page is on screen, and how each place was left.

use super::TitleRef;
use crate::core::Gift;
use crate::home::HomeKind;
use crate::lists::TitleList;
use crate::people::Person;
use pplay_base::{Signal, kept_enum, shared};
use rustc_hash::FxHashMap;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

kept_enum!(
    /// Where the bar at the top or at the bottom leads.
    pub enum Place {
        Home = "home",
        Search = "search",
        Discover = "discover",
        Library = "library",
        Calendar = "calendar",
        Addons = "addons",
        Settings = "settings",
    }
);

impl Place {
    /// There is less room at the bottom. The lists of Discover are reached from Search and Home, the settings from the viewer's
    /// picture on Home, and the add-ons are a page of Settings.
    pub const IN_BOTTOM_BAR: [Place; 4] = [Place::Home, Place::Search, Place::Calendar, Place::Library];

    fn has_titles(self) -> bool { !matches!(self, Place::Addons | Place::Settings) }
}

/// What the bar at the top offers: a place, or films or series alone on Home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TopChoice { Place(Place), Only(HomeKind) }

impl TopChoice {
    /// The add-ons and the settings are in the menu beside these.
    pub const ALL: [TopChoice; 7] = [
        TopChoice::Place(Place::Search),
        TopChoice::Place(Place::Home),
        TopChoice::Only(HomeKind::Series),
        TopChoice::Only(HomeKind::Films),
        TopChoice::Place(Place::Discover),
        TopChoice::Place(Place::Library),
        TopChoice::Place(Place::Calendar),
    ];
}

/// A page on top of a place's first one, wherever there are titles.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PageStep {
    Title(TitleRef),
    /// A list of an add-on, by the id of its row or of a choice. `None` for the first there is.
    Discover { choice: Option<String> },
    /// What the viewer has watched.
    Past,
    /// One year of that.
    Year(i64),
    /// "What shall I watch?", one title after the other.
    Deck,
    /// The films they have lined up.
    Queue,
    /// What someone played in and made.
    Person(Person),
    /// A public list of films and series.
    List(TitleList),
}

/// A page of Settings or of an add-on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SettingsStep {
    Account,
    Letterboxd,
    LetterboxdFilms,
    Addons,
    Shop,
    Appearance,
    Playback,
    Buttons,
    Languages,
    Picture,
    Shaders,
    HdrFrames,
    Sound,
    Subtitles,
    AnimeSubtitles,
    Letters,
    AnimeLetters,
    Downloads,
    HomeRows,
    Widgets,
    Notices,
    Share,
    Ratings,
    Link,
    Copy,
    Tips,
    Version,
    Acknowledgements,
    /// By its address.
    Addon(String),
    Licence(Licence),
}

/// The notice of one piece of open-source software.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Licence { pub id: i64, pub name: String, pub text: String }

/// The picture that a page grew out of, and the page as a finger let go of it. Only what draws knows what is in them.
pub type PageOrigin = Rc<dyn Any>;
pub type PulledPage = Rc<dyn Any>;

/// How pages come and go. What draws them sets it, and without one they are there or gone at once.
pub trait PageMotion {
    /// - `stays`: the page starts with the picture at its top.
    /// - `show`: puts the page there. It has to be called once, whatever happens.
    fn open(&self, origin: PageOrigin, stays: bool, show: Box<dyn FnOnce()>);
    /// - `leave`: takes the page away. It has to be called once.
    fn close(&self, origin: PageOrigin, pulled: Option<PulledPage>, leave: Box<dyn FnOnce()>);
    /// What opens beside a card that a pointer rests on goes.
    fn close_glance(&self);
}

/// The first page of Discover is made anew for each of these.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscoverStart { pub id: u64, pub choice: Option<String> }

/// Which page is on screen, and how each place was left. Window's thread only.
pub struct Places {
    current: Signal<Place>,
    /// Home shows films or series alone.
    only: Signal<Option<HomeKind>>,
    has_top_bar: Signal<bool>,

    /// What lies on the first page of the places with titles. Each place by itself, so that only its own pages are drawn again.
    pages: [Signal<Rc<Vec<PageStep>>>; 7],
    /// What the titles' pages grew out of, by how many pages lie below them.
    origins: RefCell<FxHashMap<(Place, usize), PageOrigin>>,
    motion: RefCell<Option<Rc<dyn PageMotion>>>,
    pub addons: Signal<Vec<SettingsStep>>,
    pub settings: Signal<Vec<SettingsStep>>,

    discover_start: Signal<DiscoverStart>,
    /// The list that was last chosen on a place's page of Discover.
    pub chosen: RefCell<FxHashMap<Place, PageStep>>,
    /// All the choices that led to the last one, by that one.
    pub trails: RefCell<FxHashMap<String, Vec<String>>>,
    /// The page that the core's one open list is for.
    pub discover_owner: Signal<Option<u64>>,

    /// Grows each time a place is tapped whose first page is there already. That then goes back to its top.
    top_calls: [Signal<i64>; 7],
    /// Grows each time the viewer asks for Search, which then brings up the keyboard.
    search_calls: Signal<i64>,
    /// The last of them came from someone who was there already, or who wants the field whatever stands in it.
    search_again: Signal<bool>,
    /// To search for at once. The page puts it into its field.
    pub search_text: Signal<Option<String>>,

    /// The sheet that adds an add-on.
    pub adds_addon: Signal<bool>,
    /// What it looks at right away. The sheet takes it.
    pub addon_link: Signal<Option<String>>,
    /// What the lists of add-ons are to show at first. Their page takes it.
    pub shop_gift: Signal<Option<Gift>>,
    /// The add-on whose settings were opened last, by its address. The link that comes back takes its place.
    pub setting_up: Signal<Option<String>>,
    /// A link from outside that can't be opened. Its page puts it into the field, where the note under it says why.
    pub bad_link: Signal<Option<String>>,
    /// Where the way to the account, to Letterboxd, to the ratings, to the add-ons, to the downloads or to one of the
    /// pages that Home's cards lead to began, to go back there from it.
    came_from: Signal<Option<Place>>,
    /// The place before Settings. The bar at the bottom doesn't have Settings, so its first page leads back there.
    before_settings: Cell<Place>,
}

shared!(Places);

impl Default for Places { fn default() -> Places { Places::new() } }

impl Places {
    pub fn new() -> Places {
        Places {
            current: Signal::new(Place::Home),
            only: Signal::default(),
            has_top_bar: Signal::default(),
            pages: Default::default(),
            origins: RefCell::default(),
            motion: RefCell::default(),
            addons: Signal::default(),
            settings: Signal::default(),
            discover_start: Signal::default(),
            chosen: RefCell::default(),
            trails: RefCell::default(),
            discover_owner: Signal::default(),
            top_calls: Default::default(),
            search_calls: Signal::default(),
            search_again: Signal::default(),
            search_text: Signal::default(),
            adds_addon: Signal::default(),
            addon_link: Signal::default(),
            shop_gift: Signal::default(),
            setting_up: Signal::default(),
            bad_link: Signal::default(),
            came_from: Signal::default(),
            before_settings: Cell::new(Place::Home),
        }
    }

    pub fn set_motion(&self, motion: Option<Rc<dyn PageMotion>>) { *self.motion.borrow_mut() = motion }
    fn motion(&self) -> Option<Rc<dyn PageMotion>> { self.motion.borrow().clone() }
    fn close_glance(&self) { if let Some(motion) = self.motion() { motion.close_glance() } }

    pub fn current(&self) -> Place { self.current.get() }
    pub fn only(&self) -> Option<HomeKind> { self.only.get() }
    pub fn has_top_bar(&self) -> bool { self.has_top_bar.get() }
    pub fn discover_start(&self) -> DiscoverStart { self.discover_start.get() }
    pub fn top_calls(&self, place: Place) -> i64 { self.top_calls[place as usize].get() }
    pub fn search_calls(&self) -> i64 { self.search_calls.get() }
    pub fn search_again(&self) -> bool { self.search_again.get() }
    pub fn came_from(&self) -> Option<Place> { self.came_from.get() }

    pub fn path(&self, place: Place) -> Rc<Vec<PageStep>> { self.pages[place as usize].get() }
    pub fn set_path(&self, place: Place, steps: Vec<PageStep>) {
        let count = steps.len();
        self.pages[place as usize].set(Rc::new(steps));
        // Those of pages that are gone.
        self.origins.borrow_mut().retain(|(of, depth), _| *of != place || *depth < count);
        self.close_glance();
    }
    fn change(&self, place: Place, change: impl FnOnce(&mut Vec<PageStep>)) {
        let mut steps = self.pages[place as usize].peek().to_vec();
        change(&mut steps);
        self.set_path(place, steps);
    }
    fn add(&self, step: PageStep, place: Place) { self.change(place, |steps| steps.push(step)) }
    /// Once, however often it is asked for.
    fn add_once(&self, step: PageStep, place: Place) { if self.top(place).as_ref() != Some(&step) { self.add(step, place) } }
    fn depth(&self, place: Place) -> usize { self.pages[place as usize].peek_with(|steps| steps.len()) }
    fn top(&self, place: Place) -> Option<PageStep> { self.pages[place as usize].with(|steps| steps.last().cloned()) }

    // Going somewhere

    fn call_to_top(&self, place: Place) { self.top_calls[place as usize].update(|calls| *calls += 1) }
    fn call_search(&self, again: bool) {
        self.search_calls.update(|calls| *calls += 1);
        self.search_again.set(again);
    }

    /// The place was tapped. A second tap goes back to its first page, and a third to that page's top.
    pub fn choose(&self, place: Place) {
        self.came_from.set(None);
        if place == Place::Search { self.call_search(self.is_at_start(Place::Search)) }
        if place != self.current.peek() { return self.show(place) }
        if self.is_at_start(place) { self.call_to_top(place) } else { self.go_to_start() }
    }

    /// The field of Search, ready for other words, from wherever the viewer is.
    pub fn find(&self) {
        self.came_from.set(None);
        self.set_path(Place::Search, Vec::new());
        self.call_search(true);
        self.call_to_top(Place::Search);
        self.show(Place::Search);
    }

    /// The results for this, and not what was left open in Search.
    pub fn search(&self, text: &str) {
        self.came_from.set(None);
        self.set_path(Place::Search, Vec::new());
        self.search_text.set(Some(text.to_owned()));
        self.show(Place::Search);
    }

    /// Home with films or series alone, or with everything. Whatever lay on it goes.
    pub fn choose_only(&self, kind: Option<HomeKind>) {
        self.came_from.set(None);
        self.set_path(Place::Home, Vec::new());
        self.only.set(kind);
        self.show(Place::Home);
    }

    /// At the top, Home stands beside films and series, so it always means everything. At another place it is still as it was left.
    pub fn choose_top(&self, choice: TopChoice) {
        let only = self.only.peek();
        match choice {
            TopChoice::Place(Place::Home) => if only.is_none() { self.choose(Place::Home) } else { self.choose_only(None) },
            TopChoice::Place(place) => self.choose(place),
            TopChoice::Only(kind) => if only == Some(kind) { self.choose(Place::Home) } else { self.choose_only(Some(kind)) },
        }
    }

    pub fn top_choice(&self) -> TopChoice {
        match (self.current.get(), self.only.get()) { (Place::Home, Some(kind)) => TopChoice::Only(kind), (place, _) => TopChoice::Place(place) }
    }

    pub fn show(&self, place: Place) {
        let current = self.current.peek();
        if place == Place::Settings && current != Place::Settings { self.before_settings.set(current) }
        self.current.set(place);
        self.close_glance();
    }

    pub fn open(&self, step: SettingsStep) {
        use SettingsStep::*;
        let current = self.current.peek();
        if step == Addons && current == Place::Addons { return self.go_to_start() }
        let leads_back = matches!(step, Account | Letterboxd | Ratings | Addons | Downloads | HdrFrames | Notices | Tips | Version);
        self.came_from.set(Some(current).filter(|current| leads_back && *current != Place::Settings));
        if step == Addons && self.has_top_bar.peek() {
            self.addons.set(Vec::new());
            self.show(Place::Addons);
        } else {
            self.settings.set(vec![step]);
            self.show(Place::Settings);
        }
    }

    /// To the lists of add-ons, for someone who has none that plays much. The viewer's own are on the way back.
    pub fn find_addons(&self) {
        self.shop_gift.set(Some(Gift::Sources));
        let current = self.current.peek();
        if current.has_titles() { self.came_from.set(Some(current)) }
        if self.has_top_bar.peek() {
            self.addons.set(vec![SettingsStep::Shop]);
            self.show(Place::Addons);
        } else {
            self.settings.set(vec![SettingsStep::Addons, SettingsStep::Shop]);
            self.show(Place::Settings);
        }
    }

    /// The title whose page the way to the add-ons began at, or that lies below the sheet.
    pub fn waiting_title(&self) -> Option<TitleRef> {
        let place = self.came_from.get().or_else(|| Some(self.current.get()).filter(|place| place.has_titles()))?;
        match self.top(place)? { PageStep::Title(title) if !title.name.is_empty() => Some(title), _ => None }
    }

    /// There is something to play now: back to the title that waited for it, or to Home.
    pub fn leave_addons(&self) {
        let place = self.waiting_title().map(|_| self.came_from.peek().unwrap_or(self.current.peek()));
        self.addons.set(Vec::new());
        self.settings.set(Vec::new());
        let Some(place) = place else { return self.choose_only(None) };
        self.came_from.set(None);
        self.show(place);
    }

    /// An add-on took the place of the same one with other settings, whose page may be open.
    pub fn addon_moved(&self, old: &str, new: &str) {
        for steps in [&self.addons, &self.settings] {
            let mut moved = steps.peek();
            for step in &mut moved { if matches!(step, SettingsStep::Addon(address) if address == old) { *step = SettingsStep::Addon(new.to_owned()) } }
            steps.set(moved);
        }
        self.setting_up.set(None);
    }

    /// Opens a title's page out of the picture that was tapped.
    pub fn open_title_in(&'static self, title: TitleRef, place: Place, origin: Option<PageOrigin>, stays: bool) {
        let (step, depth) = (PageStep::Title(title), self.depth(place));
        let Some(origin) = origin else { return self.add(step, place) };
        let from = origin.clone();
        let show = move || {
            // Something else came in between, such as a link from outside.
            if self.depth(place) != depth { return }
            self.add(step, place);
            self.origins.borrow_mut().insert((place, depth), origin);
        };
        match self.motion() { Some(motion) => motion.open(from, stays, Box::new(show)), None => show() }
    }

    /// The page on top goes back into this, if it is still where it was.
    pub fn origin(&self, place: Place) -> Option<PageOrigin> { self.origins.borrow().get(&(place, self.depth(place).checked_sub(1)?)).cloned() }

    pub fn forget_origins(&self) { self.origins.borrow_mut().clear() }

    /// Opens a title's page from outside the app.
    pub fn open_title(&self, title: TitleRef) {
        self.came_from.set(None);
        self.add_once(PageStep::Title(title), Place::Home);
        self.show(Place::Home);
    }

    /// Opens a list where Discover is in this window.
    pub fn open_discover(&self, choice: Option<String>) {
        if self.has_top_bar.peek() {
            self.start_discover(PageStep::Discover { choice }, Vec::new());
            self.show(Place::Discover);
        } else {
            self.set_path(Place::Search, vec![PageStep::Discover { choice }]);
            self.show(Place::Search);
        }
    }

    fn open_in_library(&self, step: PageStep) {
        self.add_once(step, Place::Library);
        self.show(Place::Library);
    }

    /// Opens what the viewer has watched, above their library.
    pub fn open_past(&self) { self.open_in_library(PageStep::Past) }
    /// Opens the year above what else the viewer has watched.
    pub fn open_year(&self, year: i64) { self.open_in_library(PageStep::Year(year)) }
    /// Opens the films that are lined up, above the library too.
    pub fn open_queue(&self) { self.open_in_library(PageStep::Queue) }

    /// Opens the stack of titles above what is there, or above Home from a place without titles.
    pub fn open_deck(&self) {
        let current = self.current.peek();
        let place = if current.has_titles() { current } else { Place::Home };
        self.add_once(PageStep::Deck, place);
        if place != current { self.show(place) }
    }

    /// From there to Home, wherever it was opened.
    pub fn leave_deck(&self) {
        let current = self.current.peek();
        if self.top(current) == Some(PageStep::Deck) { self.change(current, |steps| _ = steps.pop()) }
        self.set_path(Place::Home, Vec::new());
        self.show(Place::Home);
    }

    /// Opens someone's page above the title they are in.
    pub fn open_person(&self, person: Person) { self.push(PageStep::Person(person)) }

    /// Lays a page above what is there.
    pub fn push(&self, step: PageStep) { self.add(step, self.current.peek()) }

    pub fn go_back(&'static self) { self.go_back_from(None) }

    /// - `pulled`: where a finger let go of the page on top.
    pub fn go_back_from(&'static self, pulled: Option<PulledPage>) {
        match self.current.peek() {
            Place::Addons => _ = self.addons.update(|steps| steps.pop()),
            Place::Settings => {
                if self.settings.peek_with(Vec::is_empty) { return self.leave_settings() }
                self.settings.update(|steps| _ = steps.pop());
                if self.settings.peek_with(Vec::is_empty) && let Some(place) = self.came_from.peek() {
                    self.came_from.set(None);
                    self.show(place);
                }
            }
            place => {
                let depth = self.depth(place);
                if depth == 0 { return }
                let leave = move || if self.depth(place) == depth { self.change(place, |steps| _ = steps.pop()) };
                match self.origin(place).zip(self.motion()) { Some((origin, motion)) => motion.close(origin, pulled, Box::new(leave)), None => leave() }
            }
        }
    }

    fn leave_settings(&self) {
        self.came_from.set(None);
        // The bar may have moved in the meantime, and these two are only places beside the one at the top.
        let before = self.before_settings.get();
        self.show(if !self.has_top_bar.peek() && matches!(before, Place::Addons | Place::Discover) { Place::Home } else { before });
    }

    fn go_to_start(&self) {
        match self.current.peek() {
            Place::Addons => self.addons.set(Vec::new()),
            Place::Settings => self.settings.set(Vec::new()),
            place => self.set_path(place, Vec::new()),
        }
    }

    /// The bar went to the top or to the bottom. Whoever is at the add-ons or at Discover stays there.
    pub fn lay_out(&self, has_top_bar: bool) {
        if has_top_bar == self.has_top_bar.peek() { return }
        self.has_top_bar.set(has_top_bar);
        let current = self.current.peek();
        if has_top_bar {
            let mut settings = self.settings.peek();
            if settings.first() == Some(&SettingsStep::Addons) {
                settings.remove(0);
                self.addons.set(settings);
                self.settings.set(Vec::new());
                if current == Place::Settings { self.show(Place::Addons) }
            }
            let mut steps = self.pages[Place::Search as usize].peek().to_vec();
            if matches!(steps.first(), Some(PageStep::Discover { .. })) {
                let first = steps.remove(0);
                let chosen = self.chosen.borrow().get(&Place::Search).cloned();
                self.start_discover(chosen.unwrap_or(first), steps);
                self.set_path(Place::Search, Vec::new());
                if current == Place::Search { self.show(Place::Discover) }
            }
        } else if current == Place::Addons {
            self.settings.set(std::iter::once(SettingsStep::Addons).chain(self.addons.peek()).collect());
            self.addons.set(Vec::new());
            self.show(Place::Settings);
        } else if current == Place::Discover {
            let chosen = self.chosen.borrow().get(&Place::Discover).cloned();
            let first = chosen.clone().unwrap_or_else(|| PageStep::Discover { choice: self.discover_start.peek().choice });
            self.set_path(Place::Search, std::iter::once(first).chain(self.pages[Place::Discover as usize].peek().iter().cloned()).collect());
            match chosen { Some(chosen) => self.chosen.borrow_mut().insert(Place::Search, chosen), None => self.chosen.borrow_mut().remove(&Place::Search) };
            self.set_path(Place::Discover, Vec::new());
            self.show(Place::Search);
        }
    }

    fn start_discover(&self, step: PageStep, above: Vec<PageStep>) {
        let PageStep::Discover { choice } = &step else { return };
        self.discover_start.set(DiscoverStart { id: self.discover_start.peek().id + 1, choice: choice.clone() });
        self.chosen.borrow_mut().insert(Place::Discover, step);
        self.set_path(Place::Discover, above);
    }

    pub fn add_addon(&self, link: Option<String>) {
        self.addon_link.set(link);
        self.adds_addon.set(true);
    }

    // What is on screen

    pub fn is_at_start(&self, place: Place) -> bool {
        place == self.current.get() && match place {
            Place::Addons => self.addons.with(Vec::is_empty),
            Place::Settings => self.settings.with(Vec::is_empty),
            _ => self.pages[place as usize].with(|steps| steps.is_empty()),
        }
    }

    pub fn is_on_top(&self, step: &PageStep, place: Place) -> bool {
        place == self.current.get() && self.pages[place as usize].with(|steps| steps.last() == Some(step))
    }

    /// The core has one title open. A title's page needs it for its own.
    pub fn leaves_core(&self, title: &str) -> bool {
        self.pages[self.current.get() as usize].with(|steps| match steps.last() { Some(PageStep::Title(top)) => top.id == title, _ => true })
    }

    /// A page of Discover lies in this place, maybe under others.
    pub fn holds_discover(&self, place: Place) -> bool {
        self.pages[place as usize]
            .with(|steps| if place == Place::Discover { !steps.is_empty() } else { steps.iter().any(|step| matches!(step, PageStep::Discover { .. })) })
    }

    /// Home, a title, a year, the stack of titles, a person and a list have a colour of their own.
    pub fn has_tint(&self) -> bool {
        let current = self.current.get();
        self.pages[current as usize].with(|steps| match steps.last() {
            None => current == Place::Home,
            Some(top) => matches!(top, PageStep::Title(_) | PageStep::Person(_) | PageStep::Year(_) | PageStep::Deck | PageStep::List(_)),
        })
    }
}
