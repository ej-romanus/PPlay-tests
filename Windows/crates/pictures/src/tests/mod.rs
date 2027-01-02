//! The Swift app's tests of the same parts, and some for what Apple's system does there and this crate does here.

mod episode_stills;
mod forms;
mod icons;
mod pictures;
mod speed;
mod title_pictures;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// A folder that goes with the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        Folder(std::env::temp_dir().join(format!("pplay-pictures-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))))
    }
}

impl Drop for Folder { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

fn url(text: &str) -> pplay_base::net::Url { pplay_base::net::Url::parse(text).unwrap() }

#[track_caller]
fn wait(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..1000 { if done() { return } std::thread::sleep(Duration::from_millis(15)) }
    panic!("{what}");
}
