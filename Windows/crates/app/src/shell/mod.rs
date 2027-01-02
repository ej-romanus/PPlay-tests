//! The places and what lies over them. Ported from `App/Shell`.

mod ahead;
mod elsewhere_card;
mod links;
mod place_names;
mod places_top_bar;
mod places_view;
mod short_card;
#[cfg(debug_assertions)]
mod showcase;
mod film_cover;
mod start_view;
mod step_pages;
mod top_form;

pub use ahead::*;
pub use elsewhere_card::*;
pub use links::*;
pub use place_names::*;
pub use places_top_bar::*;
pub use places_view::*;
pub use short_card::*;
#[cfg(debug_assertions)]
pub use showcase::*;
pub use film_cover::*;
pub use start_view::*;
pub use step_pages::*;
pub use top_form::*;

use crate::prelude::*;

/// Another page of the settings or the add-ons on top of this one, Swift's `NavigationLink(value: SettingsStep.…)`.
pub fn follow(step: SettingsStep) {
    let places = Places::shared();
    let steps = if places.current() == Place::Addons { &places.addons } else { &places.settings };
    steps.update(|steps| steps.push(step));
}
