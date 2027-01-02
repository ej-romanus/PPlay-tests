//! What every part of PPlay stands on.
//!
//! * [`signal`]: values that know who read them, like the properties of Swift's `@Observable` and `@State`.
//! * [`exec`]: work that runs on the window's thread between two pictures, like Swift's `Task { @MainActor in … }`.
//! * [`clock`]: the time as the app sees it. A test can turn it.
//! * [`settings`]: what the viewer has set, like `UserDefaults` and `@AppStorage`.
//! * [`words`]: sentences in the viewer's language. [`dates`]: dates, numbers and names as they are written there. [`order`]: how names are sorted.
//! * [`net`]: what `URLSession` is, with a cache on the disk.
//! * [`places`]: where things are kept, and what the app carries with it. [`seal`]: secrets. [`zip`]: archives.
//! * [`tidy`]: what was kept by another version, and what day it is.

pub mod clock;
pub mod dates;
pub mod exec;
pub mod net;
pub mod order;
pub mod places;
pub mod seal;
pub mod settings;
pub mod signal;
pub mod tidy;
pub mod words;
pub mod zip;

#[doc(hidden)]
pub use serde;

pub use dates::{Calendar, Date};
pub use exec::{Task, TaskSlot, blocking, channel, sleep, spawn, yield_now};
pub use settings::{Setting, Settings};
pub use signal::{Bind, Signal, State, untracked};
pub use words::{AppLanguage, InWords, tr_known};

/// A value there is one of in the whole app, made when it is first asked for. It lives as long as the app, so it can be handed around freely.
///
/// ```ignore
/// pub struct Look { pub tint: Signal<Option<Tone>> }
/// impl Look { fn new() -> Look { … } }
/// shared!(Look);            // Look::shared() -> &'static Look
/// ```
#[macro_export]
macro_rules! shared {
    ($name:ty) => {
        impl $name {
            pub fn shared() -> &'static $name {
                thread_local! { static SHARED: &'static $name = Box::leak(Box::new(<$name>::new())); }
                SHARED.with(|shared| *shared)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Mutex, MutexGuard};

    /// Folders of its own for one test at a time, for what there is only one of.
    pub struct OwnRoot { _turn: MutexGuard<'static, ()>, folder: PathBuf }

    pub fn own_root() -> OwnRoot {
        static TURN: Mutex<()> = Mutex::new(());
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let turn = TURN.lock().unwrap_or_else(|lost| lost.into_inner());
        let folder = std::env::temp_dir().join(format!("pplay-base-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        crate::places::use_root(&folder);
        crate::settings::Settings::use_folder(&folder.join("Kept"));
        OwnRoot { _turn: turn, folder }
    }

    impl Drop for OwnRoot {
        fn drop(&mut self) { crate::settings::Settings::flush(); let _ = std::fs::remove_dir_all(&self.folder); }
    }
}
