//! What the places are called, and their icons. From `App/Shell/Bar.swift`.

use crate::prelude::*;

pub trait PlaceWords { fn name(&self) -> String; fn icon(&self) -> Icon; }

impl PlaceWords for Place {
    fn name(&self) -> String {
        match self {
            Place::Home => tr!("Home"),
            Place::Search => tr!("Search"),
            Place::Discover => tr!("Discover"),
            Place::Library => tr!("Library"),
            Place::Calendar => tr!("Calendar"),
            Place::Addons => tr!("Add-ons"),
            Place::Settings => tr!("Settings"),
        }
    }

    fn icon(&self) -> Icon {
        match self {
            Place::Home => Icon::Home,
            Place::Search => Icon::Search,
            Place::Discover => Icon::Film,
            Place::Library => Icon::Library,
            Place::Calendar => Icon::Calendar,
            Place::Addons => Icon::Puzzle,
            Place::Settings => Icon::Gear,
        }
    }
}

impl PlaceWords for TopChoice {
    fn name(&self) -> String { match self { TopChoice::Place(place) => place.name(), TopChoice::Only(kind) => kind.name().into() } }
    fn icon(&self) -> Icon { match self { TopChoice::Place(place) => place.icon(), TopChoice::Only(HomeKind::Films) => Icon::Film, TopChoice::Only(_) => Icon::Tv } }
}
