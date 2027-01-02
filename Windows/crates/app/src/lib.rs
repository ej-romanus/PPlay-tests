//! PPlay for Windows: its window, its pages and the player's controls. The folders and files are those of `App/`, and `desktop` is `App/Mac`.
//! How views are written is in `docs/views.md`, and what they are put together from is in `crates/look`.

pub mod account;
pub mod addons;
pub mod calendar;
pub mod desktop;
pub mod downloads;
pub mod home;
pub mod letterboxd;
pub mod library;
pub mod lists;
pub mod past;
pub mod people;
pub mod player;
pub mod prelude;
pub mod queue;
pub mod search;
pub mod settings;
pub mod shell;
pub mod title;

pub use desktop::run;
