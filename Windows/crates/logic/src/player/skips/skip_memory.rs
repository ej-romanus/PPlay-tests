//! Keeps what the lists of skip times answered on this device.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, SystemTime};

use pplay_base::places::{self, write_whole};
use pplay_base::{Date, blocking, shared};
use sha2::{Digest, Sha256};

use crate::core::Url;

/// Keeps what the lists of skip times answered on this device. An episode opened again knows its opening at once, and one that was
/// downloaded knows it without a connection too.
#[derive(Clone)]
pub struct SkipMemory(Arc<Inner>);

struct Inner { folder: PathBuf, limit: usize, now: Box<dyn Fn() -> Date + Send + Sync>, written: AtomicUsize }

shared!(SkipMemory);

/// What the viewers fill in changes for some days after an episode came out, and hardly after that.
const FRESH: f64 = 14.0 * 24.0 * 60.0 * 60.0;

impl SkipMemory {
    fn new() -> SkipMemory { SkipMemory::with(places::cache().join("Skips"), 3000, Date::now) }

    pub fn with(folder: PathBuf, limit: usize, now: impl Fn() -> Date + Send + Sync + 'static) -> SkipMemory {
        SkipMemory(Arc::new(Inner { folder, limit, now: Box::new(now), written: AtomicUsize::new(0) }))
    }

    /// What is on the device while it is fresh, or else what the list says now. If it says nothing, what it said before, also about
    /// another copy: whatever depends on this copy's length is looked at afresh each time.
    pub async fn ask(&self, address: Url, network: impl AsyncFnOnce(Url) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
        let start = start(&address);
        let file = self.0.folder.join(format!("{start}{}", short(address.as_str())));
        let (memory, place) = (self.0.clone(), file.clone());
        let known = blocking(move || {
            let asked = date(&place)?;
            if (memory.now)() - asked < FRESH { fs::read(&place).ok() } else { None }
        }).await;
        if known.is_some() { return known }
        let memory = self.0.clone();
        if let Some(answer) = network(address).await {
            return Some(blocking(move || { memory.keep(&answer, &file); answer }).await);
        }
        blocking(move || {
            if let Ok(answer) = fs::read(&file) { return Some(answer) }
            let of_others = memory.files().into_iter().filter(|(file, _)| file.file_name().is_some_and(|name| name.to_string_lossy().starts_with(&start)));
            fs::read(of_others.max_by(|one, other| (one.1 - other.1).total_cmp(&0.0))?.0).ok()
        }).await
    }
}

impl Inner {
    fn keep(&self, answer: &[u8], file: &Path) {
        if write_whole(file, answer).is_err() { return }
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs_f64((self.now)().since_1970().max(0.0));
        let _ = fs::File::options().write(true).open(file).and_then(|file| file.set_modified(now));
        // Looking through all of them for each one would be slower than the lists.
        if self.written.fetch_add(1, Relaxed) % 50 != 0 { return }
        let mut all = self.files();
        all.sort_by(|one, other| (one.1 - other.1).total_cmp(&0.0));
        for (old, _) in &all[..all.len().saturating_sub(self.limit)] { let _ = fs::remove_file(old); }
    }

    fn files(&self) -> Vec<(PathBuf, Date)> {
        let all = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        all.map(|entry| {
            let date = entry.metadata().and_then(|about| about.modified()).map_or(Date::DISTANT_PAST, Date::from);
            (entry.path(), date)
        }).collect()
    }
}

fn date(file: &Path) -> Option<Date> { fs::metadata(file).and_then(|about| about.modified()).ok().map(Date::from) }

/// Begins alike for every copy of an episode. The names don't say what the viewer watches.
fn start(address: &Url) -> String {
    let mut plain = address.clone();
    let rest: Vec<(String, String)> =
        address.query_pairs().filter(|(name, _)| !["duration_ms", "duration", "episodeLength"].contains(&name.as_ref()))
            .map(|(name, value)| (name.into(), value.into())).collect();
    plain.set_query(None);
    if !rest.is_empty() { plain.query_pairs_mut().extend_pairs(rest); }
    short(plain.as_str()) + "-"
}

fn short(text: &str) -> String { Sha256::digest(text.as_bytes()).iter().take(10).map(|byte| format!("{byte:02x}")).collect() }
