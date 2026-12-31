//! Runs Stremio's open-source core for PPlay. `ffi.rs` is what Swift calls; see README.md.

mod command;
mod core;
mod env;
mod exec;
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
pub use command::Command;
pub use net::{Answer, Request, Response};
pub use notice::{Notice, NoticeKind, Reason};
pub use view::View;
