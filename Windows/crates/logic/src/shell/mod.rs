//! Which page is on screen, the ways to titles, and the film over the pages.

mod coming;
mod elsewhere;
mod film_ahead;
mod places;
mod showing;
mod stage;
mod title_ref;

pub use coming::{Coming, Found};
pub use elsewhere::{Elsewhere, ElsewhereTurn};
pub use film_ahead::{FilmAhead, OpenFilm, Ready};
pub use places::{DiscoverStart, Licence, PageMotion, PageOrigin, PageStep, Place, Places, PulledPage, SettingsStep, TopChoice};
pub use showing::{Change, Left, Play, Renewal, Showing, Step};
pub use stage::{ChoiceWishes, Manner, PlayWishes, Stage};
pub use title_ref::{FilmAbout, TitleRef};

#[cfg(test)]
mod tests;
