//! What every page of the app is written with: `use crate::prelude::*;`

pub use pplay_look::*;

pub use pplay_base::dates::Date;
pub use pplay_logic::core::*;
pub use pplay_logic::home::HomeKind;
pub use pplay_logic::lists::TitleList;
pub use pplay_logic::people::Person;
pub use pplay_logic::shell::{ChoiceWishes, FilmAbout, Licence, PageStep, Place, Places, PlayWishes, SettingsStep, Stage, TopChoice};

// Both have these, and a page means the sentences, and whether the core is ready.
pub use pplay_logic::core::{Phase, Words};
/// Where a drag is.
pub use pplay_ui::Phase as DragPhase;

pub use crate::desktop::MainWindow;
pub use pplay_logic::title::SourceChoice;
pub use std::time::Duration;

/// Opens a page in the browser.
pub fn open_url(page: &Url) { pplay_window::open_link(page.as_str()) }
pub fn open_link(page: &str) { pplay_window::open_link(page) }

/// Gives a page to another app, in the window that Windows has for that.
pub fn share(page: &Url, name: &str) { if let Some(window) = MainWindow::shared().window() { window.share(page.as_str(), name) } }

/// The picture of something that the logic names.
pub fn icon_of(name: &str) -> Icon { Icon::from_raw(name).unwrap_or_else(|| panic!("there is no icon {name}")) }

/// Says it to someone who can't see the window.
pub fn announce(words: &str) { crate::desktop::announce(words) }

/// A theme's fade over the whole of its room.
#[track_caller]
pub fn faded(fade: &Fade) -> El { Shape::RECT.fill(fade.fill()) }
