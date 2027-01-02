//! What all pages are put together from: the theme's letters, buttons, cards, icons and pictures, the frames of pages, and how all of it moves.
//!
//! The folders and names are those of `App/Look`, `App/Motion` and `App/Pictures`. What needs the account or the player is in `crates/app`.
//!
//! `use pplay_look::*;` brings everything that a page needs, `pplay_ui` included.

mod env;
pub mod look;
pub mod motion;
pub mod pictures;
pub mod pointer;

pub use env::*;
pub use look::*;
pub use motion::*;
pub use pictures::*;
pub use pointer::*;

// What a page writes with.
pub use pplay_base::exec::{millis, seconds};
pub use pplay_base::net::Url;
pub use pplay_base::{Bind, InWords, Setting as KeptSetting, Settings, Signal, State, TaskSlot, blocking, spawn, tr, tr_known, tr_str};
pub use pplay_draw::text::Setting as TextSetting;
pub use pplay_logic::look::{BadgeShape, Border, Fade, FormatBadge, Look, Measures, MeasuresKind, PosterSize, Theme, ThemeName, TitleFit, Tone};
pub use pplay_logic::shell::TitleRef;
pub use pplay_pictures::{ArtShape, Cut, Drawing, EpisodeStills, Haste, Icon, Pictures, TitlePictures};
pub use pplay_ui::*;
/// What `.visual_effect` answers. `Look` is the theme that the viewer chose.
pub use pplay_ui::Look as Effect;
/// Where a text that has no room is cut off. `Cut` is how a picture is to be shown.
pub use pplay_ui::Cut as TextCut;
pub use pplay_window::{Cursor, Key, Mods};
pub use std::rc::Rc;
