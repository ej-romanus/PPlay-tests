//! Everything in one list of an add-on, with the choices that lead to the others.

use super::Standing;
use crate::core::{Choice, Core, Discover, TypeName};
use crate::home::HomeWords;
use crate::shell::{PageStep, Place, Places};
use pplay_base::words::capitalized;
use pplay_base::{Signal, tr, tr_known};
use std::cell::RefCell;
use std::sync::Arc;

pub struct DiscoverPage {
    /// A list of its own to begin with. `None` for the first there is.
    start: Option<String>,
    place: Place,
    owner: u64,
    /// The choices that were made, in their order. `None` until the first time it is asked for.
    trail: RefCell<Option<Vec<String>>>,
    /// What was here before another page needed the core's one list.
    kept: Signal<Option<Arc<Discover>>>,
}

/// The kind, the list or what narrows it down, with a menu.
#[derive(Clone, Debug, PartialEq)]
pub struct DiscoverMenu {
    pub what: String,
    /// What is chosen.
    pub name: String,
    pub selected: Option<String>,
    /// Their ids and names.
    pub options: Vec<(String, String)>,
}

/// Why there are no titles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoverLack {
    /// The core opens nothing when there is no list at all. An add-on helps.
    NoList,
    NothingHere,
    Offline,
    Failed,
}

impl DiscoverLack {
    pub fn title(self) -> String {
        match self {
            DiscoverLack::NoList => tr!("Nothing to discover yet"),
            DiscoverLack::NothingHere => tr!("Nothing here"),
            DiscoverLack::Offline => tr!("You’re offline"),
            DiscoverLack::Failed => tr!("This list didn’t load"),
        }
    }

    pub fn text(self) -> String {
        match self {
            DiscoverLack::NoList => tr!("None of your add-ons has lists of films or series."),
            DiscoverLack::NothingHere => tr!("This list has nothing that fits. Try another genre or another list."),
            DiscoverLack::Offline => tr!("It comes in as soon as you’re online again."),
            DiscoverLack::Failed => tr!("The add-on may be busy, or your connection may be weak."),
        }
    }
}

impl DiscoverPage {
    pub fn new(start: Option<String>, place: Place) -> DiscoverPage {
        DiscoverPage { start, place, owner: Places::new_discover_owner(), trail: RefCell::default(), kept: Signal::default() }
    }

    /// Only one list is open in the core. The page that is on screen asks for its own again when it isn't.
    pub fn is_mine(&self, places: &Places) -> bool { places.has_discover(self.owner) }

    /// What the core has for it. `take` gets it whenever it changes.
    pub fn now(&self, places: &Places, core: &Core) -> Option<Arc<Discover>> { if self.is_mine(places) { core.discover.get() } else { None } }
    pub fn take(&self, now: Option<&Arc<Discover>>) { if let Some(now) = now.filter(|now| now.standing() != Standing::Loading) { self.kept.set(Some(now.clone())) } }

    pub fn shown(&self, places: &Places, core: &Core) -> Option<Arc<Discover>> {
        let kept = self.kept.get();
        self.now(places, core).filter(|now| now.standing() != Standing::Loading || kept.is_none()).or(kept)
    }

    /// - `has_back`: it isn't the first page.
    pub fn name(&self, has_back: bool, shown: Option<&Discover>, core: &Core) -> String {
        let Some(start) = self.start.as_ref().filter(|_| has_back) else { return tr!("Discover") };
        shown.and_then(Discover::name)
            .or_else(|| core.board.with(|rows| rows.iter().find(|row| row.id == *start).map(|row| HomeWords::row(&row.name, &row.r#type, false))))
            .unwrap_or_else(|| tr!("Discover"))
    }

    /// `None` while there are titles or while they are on their way.
    pub fn lack(shown: Option<&Discover>, is_mine: bool, is_offline: bool) -> Option<DiscoverLack> {
        match shown.map(Discover::standing) {
            None => is_mine.then_some(DiscoverLack::NoList),
            Some(Standing::Empty) => Some(DiscoverLack::NothingHere),
            Some(Standing::Failed) => Some(if is_offline { DiscoverLack::Offline } else { DiscoverLack::Failed }),
            Some(Standing::Loading | Standing::Showing) => None,
        }
    }

    pub fn menus(discover: &Discover) -> Vec<DiscoverMenu> {
        let menu = |what: String, choices: &[Choice], name: &dyn Fn(Option<&Choice>) -> String| {
            let selected = choices.iter().find(|choice| choice.selected);
            let options = choices.iter().map(|choice| (choice.id.clone(), name(Some(choice)))).collect();
            DiscoverMenu { what, name: name(selected), selected: selected.map(|choice| choice.id.clone()), options }
        };
        let mut menus = Vec::with_capacity(2 + discover.filters.len());
        if discover.types.len() > 1 { menus.push(menu(tr!("Kind"), &discover.types, &|choice| TypeName::of(choice.map_or("", |choice| &choice.name)))) }
        menus.push(menu(tr!("List"), &discover.catalogues, &|choice| choice.map_or_else(|| tr!("List"), |choice| discover.name_of(choice))));
        menus.extend(discover.filters.iter().map(|filter| menu(tr_known(&capitalized(&filter.name)), &filter.options, &|choice| filter.name_of(choice))));
        menus
    }

    /// `ask` comes right after it.
    pub fn choose(&self, next: &str, shown: &Discover, places: &Places) {
        let trail = shown.trail(next, self.trail.borrow().as_deref().unwrap_or_default());
        // Another page of it goes on from the same choice when the window changes.
        places.trails.borrow_mut().insert(next.to_owned(), trail.clone());
        places.chosen.borrow_mut().insert(self.place, PageStep::Discover { choice: Some(next.to_owned()) });
        *self.trail.borrow_mut() = Some(trail);
        // Those posters don’t belong to the new choice.
        self.kept.set(None);
    }

    /// While it is on screen and its list isn't open, and to try again.
    pub async fn ask(&self, places: &Places, core: &Core) {
        let trail = self.trail.borrow().clone().unwrap_or_else(|| match &self.start {
            Some(start) => places.trails.borrow().get(start).cloned().unwrap_or_else(|| vec![start.clone()]),
            None => Vec::new(),
        });
        *self.trail.borrow_mut() = Some(trail.clone());
        places.chosen.borrow_mut().insert(self.place, PageStep::Discover { choice: trail.last().cloned() });
        places.open_discover_for(self.owner, &trail, core).await;
    }

    /// It went away. A title that lies over this page also hides it.
    pub fn leave(&self, places: &Places, core: &Core) {
        if places.discover_owner.peek() == Some(self.owner) && !pplay_base::untracked(|| places.holds_discover(self.place)) { places.close_discover(core) }
    }
}
