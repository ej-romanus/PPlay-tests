//! What the pages of the settings know.

pub mod invitation;
mod licences;
mod settings_file;
mod settings_finder;

pub use invitation::{AddonLinks, Invitation};
pub use licences::read_licences;
pub use settings_file::{SettingsFile, Unreadable};
pub use settings_finder::{SettingsEntry, SettingsFinder, SettingsIndex};
