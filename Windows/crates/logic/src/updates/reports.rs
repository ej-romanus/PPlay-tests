//! What PPlay notes when it crashes or stands still. It all stays on this device until the viewer shares it.

use pplay_base::tidy::Saved;
use pplay_base::{Date, Signal, places, shared};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ReportKind { Crash, Freeze }

/// One time that the app crashed or stood still.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Report {
    pub id: String,
    pub kind: ReportKind,
    pub date: Date,
    pub version: String,
    pub reason: String,
    pub whole: String,
}

impl Report {
    pub fn example() -> Report {
        Report { id: "0".into(), kind: ReportKind::Crash, date: Date::from_1970(0.0), version: "1".into(), reason: "Fault".into(), whole: "{}".into() }
    }
}

/// Keeps what happened when PPlay crashed or froze. It all stays on this device until the viewer saves or shares it.
pub struct Reports {
    all: Signal<Arc<Vec<Report>>>,
    file: PathBuf,
}

shared!(Reports);

impl Reports {
    pub const MOST: usize = 20;

    fn new() -> Reports { Reports::with(places::kept().join("Reports.json")) }

    pub fn with(file: PathBuf) -> Reports {
        let data = std::fs::read(&file).ok();
        let all = Saved::list(data.as_deref(), &Report::example(), &["kind"]).0;
        Reports { all: Signal::new(Arc::new(all)), file }
    }

    pub fn all(&self) -> Arc<Vec<Report>> { self.all.get() }

    pub fn add(&self, mut found: Vec<Report>) {
        if found.is_empty() { return }
        let mut all = self.all.peek().to_vec();
        found.append(&mut all);
        found.sort_by(|one, other| other.date.partial_cmp(&one.date).unwrap_or(std::cmp::Ordering::Equal));
        found.truncate(Reports::MOST);
        self.all.set(Arc::new(found));
        self.save();
    }

    pub fn clear(&self) {
        self.all.set(Arc::default());
        self.save();
    }

    /// One file with everything, to send to whoever can do something about it.
    pub fn export(&self, folder: &Path) -> Option<PathBuf> {
        let file = folder.join("Crash reports.json");
        let data = serde_json::to_vec_pretty(&*self.all.peek()).ok()?;
        places::write_whole(&file, &data).ok()?;
        Some(file)
    }

    fn save(&self) {
        let all = self.all.peek();
        if all.is_empty() { let _ = std::fs::remove_file(&self.file); return }
        if let Ok(data) = serde_json::to_vec(&*all) { let _ = places::write_whole(&self.file, &data); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_newest_and_exports() {
        let folder = std::env::temp_dir().join(format!("pplay-reports-{}", std::process::id()));
        let file = folder.join("Reports.json");
        let reports = Reports::with(file.clone());
        assert!(reports.all().is_empty());
        reports.add(vec![
            Report { id: "1".into(), kind: ReportKind::Crash, date: Date::from_1970(10.0), version: "1".into(), reason: "a".into(), whole: "{}".into() },
            Report { id: "2".into(), kind: ReportKind::Freeze, date: Date::from_1970(20.0), version: "2".into(), reason: "b".into(), whole: "{}".into() },
        ]);
        assert_eq!(reports.all().iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["2", "1"]);
        let out = reports.export(&folder).expect("exported");
        assert!(out.exists());
        assert_eq!(Reports::with(file).all().len(), 2);
        reports.clear();
        assert!(reports.all().is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }
}
