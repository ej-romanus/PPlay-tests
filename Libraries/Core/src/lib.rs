//! Runs Stremio's open-source core for PPlay. `ffi.rs` is what Swift calls; see README.md.
//! The app for Windows is Rust too, and uses what this file exports as it is.

mod command;
mod core;
mod env;
mod exec;
#[cfg(unix)]
mod ffi;
mod luggage;
mod model;
mod net;
mod notice;
mod origin;
mod storage;
mod trakt;
mod view;

pub use crate::core::{Core, Listener};
pub use command::{Command, Listed};
pub use model::Described;
pub use net::{Answer, Request, Response};
pub use notice::{Notice, NoticeKind, Reason};
pub use view::View;

// The commands have these in them.
pub use stremio_core::models::library_with_filters::Sort;
pub use stremio_core::types::resource::PosterShape;
