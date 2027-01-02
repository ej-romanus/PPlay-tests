//! Tests/TorrentTests.swift: what the engine is asked and what its answers mean, the engine itself, and what a player does with it. The tests of
//! links and of the links that were opened last are in `pplay-logic`.

mod copies;
mod engine;
mod seat;
mod words;

use crate::{SharedFile, TorrentStats};

const HASH: &str = "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c";

fn stats(names: &[&str]) -> TorrentStats { guessing(names, 0) }

fn guessing(names: &[&str], guess: i64) -> TorrentStats {
    TorrentStats {
        files: names.iter().map(|name| SharedFile { name: (*name).into(), path: format!("Folder/{name}"), length: 1000 }).collect(),
        guessed_file_idx: Some(guess),
        ..TorrentStats::default()
    }
}

/// A folder that goes with the test.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new() -> Folder {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("pplay-torrents-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Folder(folder)
    }
}

impl Drop for Folder { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
