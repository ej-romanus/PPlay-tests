//! What tells of the downloads outside their page.

use super::{Download, Downloads};
use pplay_base::tr;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How fast a download comes in. Connections come in bursts, and a figure that follows each of them makes the time that is left jump.
#[derive(Default)]
pub struct DownloadPace {
    points: VecDeque<(i64, Instant)>,
    last_gain: Option<Instant>,
    mean: Option<f64>,
    weighs: f64,
    shown: Option<i64>,
}

impl DownloadPace {
    /// Bytes per second. `None` for the first seconds, and once nothing has come for a while.
    pub fn speed(&mut self, bytes: i64, now: Instant) -> Option<f64> {
        let last = self.points.back().map(|point| point.0);
        // It began again.
        if last.is_some_and(|last| bytes < last) { *self = DownloadPace::default() }
        if self.points.back().is_none_or(|point| bytes > point.0) { self.last_gain = Some(now) }
        self.points.push_back((bytes, now));
        if self.points.len() > 30 { self.points.pop_front(); }
        let (first, last_gain) = (*self.points.front()?, self.last_gain?);
        if now.saturating_duration_since(last_gain) >= Duration::from_secs(15) {
            (self.mean, self.weighs, self.shown) = (None, 0.0, None);
            return None;
        }
        let time = now.saturating_duration_since(first.1).as_secs_f64();
        if time < 8.0 { return None }
        // Of the last half minute at first, and then more and more of all of them.
        let speed = (bytes - first.0) as f64 / time;
        self.weighs += 1.0;
        let part = (1.0 / self.weighs).max(0.01);
        self.mean = Some(self.mean.unwrap_or(speed) * (1.0 - part) + speed * part);
        self.mean
    }

    /// In steps, and it only takes the next one when that is clear, or it would go up and down.
    pub fn minutes(&mut self, missing: i64) -> Option<i64> {
        let minutes = missing as f64 / self.mean.filter(|mean| *mean > 0.0)? / 60.0;
        if minutes >= 1e6 { return None }
        let step = |minutes: f64| if minutes <= 10.0 { 1.0 } else if minutes <= 60.0 { 5.0 } else { 10.0 };
        if let Some(shown) = self.shown.map(|shown| shown as f64) && minutes <= shown + 0.4 * step(shown) && minutes > shown - 1.2 * step(shown) { return self.shown }
        self.shown = Some((((minutes / step(minutes)).ceil() * step(minutes)) as i64).max(1));
        self.shown
    }
}

/// For the corner with the viewer's picture and for the button that leads to the downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadSign {
    None,
    /// - `tenths`: how much of all of them is here.
    Moving { count: usize, tenths: i64 },
    /// They need the viewer, who hasn't seen that yet.
    Failed(usize),
}

impl DownloadSign {
    pub fn new(items: &[Download], seen: &[String]) -> DownloadSign {
        let failed = items.iter().filter(|one| one.state.is_failed() && one.again.is_none() && !seen.contains(&one.id.to_string())).count();
        if failed > 0 { return DownloadSign::Failed(failed) }
        let moving = || items.iter().filter(|one| one.is_moving());
        let count = moving().count();
        if count == 0 { return DownloadSign::None }
        let size: i64 = moving().filter_map(|one| one.size).sum();
        let is_known = size > 0 && moving().all(|one| one.size.is_some());
        let here: i64 = moving().map(|one| one.bytes).sum();
        DownloadSign::Moving { count, tenths: if is_known { ((here as f64 / size as f64 * 10.0) as i64).min(10) } else { 0 } }
    }

    /// "2 on their way"
    pub fn words(self) -> Option<String> {
        match self {
            DownloadSign::None => None,
            DownloadSign::Moving { count, .. } => Some(tr!("%lld on their way", count = count as i64)),
            DownloadSign::Failed(count) => Some(tr!("%lld failed", count = count as i64)),
        }
    }
}

/// Downloads in a menu, with how they stand: "Downloads, 2 on their way".
pub fn downloads_item() -> String {
    let name = tr!("Downloads");
    match Downloads::shared().sign.get().words() { Some(words) => format!("{name}, {words}"), None => name }
}
