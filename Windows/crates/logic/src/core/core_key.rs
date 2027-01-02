//! The key that seals what the core keeps: the account's login, the add-ons with the viewer's keys in their links, the library and
//! what was watched. Windows keeps it for this person alone, so a copy of the files says nothing.
//!
//! A Mac has none, because its Keychain would ask for the password after each update. Windows doesn't, so here it is as on an iPhone.

pub use pplay_base::seal::CoreKey;
