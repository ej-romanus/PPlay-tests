//! The account, its add-ons, library and titles. [`Core`] is what the screens use.

mod address;
mod core_command;
mod core_key;
mod core_library;
mod core_network;
mod core_views;
mod core_words;
#[cfg(debug_assertions)]
mod demo_network;
#[allow(clippy::module_inception)]
mod core;
mod watch_log;
mod watching;

pub use self::core::{Core, Phase, Refused};
pub use address::{Url, address, encoding_only_invalid};
pub(crate) use address::lenient;
pub use core_command::{CoreCommand, Described, Listed, described, listed};
pub use core_key::CoreKey;
pub use core_library::place_of_error;
pub use core_network::{CoreAnswer, CoreNetwork, CoreRequest, has_key};
pub use core_views::*;
pub use core_words::{TypeName, Words};
#[cfg(debug_assertions)]
pub use demo_network::Demo;
pub use watch_log::WatchLog;
pub use watching::{DownloadEar, FoundSubtitles, Watching};

#[cfg(test)]
pub(crate) mod tests;
