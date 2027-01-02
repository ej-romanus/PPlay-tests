//! Torrents that come in while nobody looks at PPlay.

use super::{Download, DownloadId, DownloadState, DownloadWords, Downloads};
use pplay_base::exec::seconds;
use pplay_base::{Signal, TaskSlot, dates, shared, tr};
use rustc_hash::FxHashSet;
use std::cell::RefCell;
use std::rc::Rc;

/// How far the torrents are that came in since the first of them began, for what the system shows about them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AwayProgress {
    pub title: String,
    pub detail: String,
    pub bytes: i64,
    /// `None` until every one of them has a known size.
    pub size: Option<i64>,
}

impl AwayProgress {
    /// - `batch`: those that were on their way at some time since the first one began.
    ///
    /// `None` when none of them is on its way any more.
    pub fn new(items: &[Download], batch: &FxHashSet<DownloadId>) -> Option<AwayProgress> {
        let all: Vec<&Download> = items.iter().filter(|one| batch.contains(&one.id)).collect();
        let moving: Vec<&Download> = all.iter().copied().filter(|one| one.is_moving()).collect();
        let first = moving.iter().find(|one| one.state == DownloadState::Running).or(moving.first())?;
        let title = if moving.len() == 1 { first.full_name() } else { tr!("%lld downloads", count = moving.len() as i64) };
        let done: i64 = all.iter().filter(|one| one.is_playable()).map(|one| one.bytes).sum();
        let bytes = done + moving.iter().map(|one| one.bytes).sum::<i64>();
        let size = moving.iter().map(|one| one.size).sum::<Option<i64>>().map(|size| (size + done).max(bytes));
        let speed: f64 = moving.iter().filter_map(|one| one.speed).sum();
        let of = size.map(|size| tr!("%@ of %@", DownloadWords::size(bytes), DownloadWords::size(size)));
        let speed = (speed > 0.0).then(|| format!("{}/s", dates::bytes_in_digits(speed as i64)));
        let mut detail = [of, speed].into_iter().flatten().collect::<Vec<_>>().join(", ");
        if detail.is_empty() { detail = tr!("Looking for people who share this") }
        Some(AwayProgress { title, detail, bytes, size })
    }
}

fn is_running_torrent(item: &Download) -> bool { item.state == DownloadState::Running && item.origin.magnet.is_some() }

/// A few seconds between two tries aren't the end.
const PATIENCE: usize = 15;

/// Has torrents go on while PPlay is out of sight.
///
/// Out of sight, a system can give a quiet app so little time that the people who have the film give up on it.
pub struct AwayWork {
    /// For the taskbar. `None` while no torrent comes in.
    pub progress: Signal<Option<AwayProgress>>,
    batch: RefCell<FxHashSet<DownloadId>>,
    following: TaskSlot,
    stays_awake: RefCell<Rc<dyn Fn(bool)>>,
}

shared!(AwayWork);

impl AwayWork {
    fn new() -> AwayWork {
        AwayWork { progress: Signal::new(None), batch: RefCell::default(), following: TaskSlot::new(), stays_awake: RefCell::new(Rc::new(|_| {})) }
    }

    /// Who asks the system to give PPlay its full time, or no longer.
    pub fn set_stays_awake(&self, stays: impl Fn(bool) + 'static) { *self.stays_awake.borrow_mut() = Rc::new(stays) }

    /// Call this when one may have begun.
    pub fn follow(&'static self, downloads: &'static Downloads) {
        if self.following.is_busy() || !downloads.any(is_running_torrent) { return }
        self.following.start(async move {
            let stays_awake = self.stays_awake.borrow().clone();
            stays_awake(true);
            let mut idle = 0;
            while idle < PATIENCE {
                self.batch.borrow_mut().extend(downloads.ids(is_running_torrent));
                let items = pplay_base::untracked(|| downloads.items());
                let Some(progress) = AwayProgress::new(&items, &self.batch.borrow()) else { break };
                drop(items);
                self.progress.set(Some(progress));
                seconds(1.0).await;
                idle = if downloads.any(is_running_torrent) { 0 } else { idle + 1 };
            }
            self.progress.set(None);
            self.batch.borrow_mut().clear();
            stays_awake(false);
        });
    }
}
