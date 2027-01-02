//! What may play by itself where data is dear.

use super::{Making, Quality, SourceFacts};
use pplay_base::{Setting, Settings, Signal, kept_enum, tr};

kept_enum!(
    /// The most that Play takes by itself where data is dear. Any source can still be picked by hand.
    pub enum DataLimit { None = "none", P1080 = "p1080", P720 = "p720" }
);

impl DataLimit {
    pub const KEY: &'static str = "MobileDataLimit";
    pub const USUAL: DataLimit = DataLimit::P1080;
    pub const SETTING: Setting<DataLimit> = Setting::new(DataLimit::KEY, DataLimit::USUAL);
    pub fn saved() -> DataLimit { DataLimit::SETTING.get() }

    pub fn name(self) -> String {
        match self {
            DataLimit::None => tr!("No limit"),
            DataLimit::P1080 => tr!("1080p, up to 8 GB"),
            DataLimit::P720 => tr!("720p, up to 3 GB"),
        }
    }

    /// The picture, and how many gigabytes.
    fn most(self) -> Option<(Quality, i64)> {
        match self {
            DataLimit::None => None,
            DataLimit::P1080 => Some((Quality::P1080, 8)),
            DataLimit::P720 => Some((Quality::P720, 3)),
        }
    }

    /// The best there is under it, so that nobody has to wait for more.
    pub fn quality(self) -> Quality { self.most().map_or(Quality::P4K, |most| most.0) }

    /// 0 for a source that keeps to it, and otherwise more the more data it takes.
    pub fn excess(self, facts: &SourceFacts) -> i64 {
        let Some((quality, gigabytes)) = self.most() else { return 0 };
        let size = facts.size.unwrap_or(0);
        // What is untouched is never small, also when nobody says how large it is.
        if size == 0 && facts.making.is_some_and(Making::is_untouched) { return 1 + if facts.quality > Quality::P1080 { 60 } else { 30 } }
        if facts.quality <= quality && size <= gigabytes << 30 { return 0 }
        // Without a size, what is usual for that much picture.
        1 + facts.size.map_or(if facts.quality > Quality::P1080 { 20 } else { 8 }, |size| size >> 30)
    }
}

/// Whether what is played costs the viewer something: mobile data, a hotspot, or a connection that Windows was told is metered. Window's thread only.
pub struct DearData { is_on: Signal<bool>, is_pretended: bool }

pplay_base::shared!(DearData);

impl DearData {
    fn new() -> DearData {
        // To look at it where there is only Wi-Fi: -mobileData YES
        let is_pretended = Settings::bool("mobileData").unwrap_or(false);
        DearData { is_on: Signal::new(is_pretended), is_pretended }
    }

    pub fn is_on(&self) -> bool { self.is_on.get() }

    /// For who watches the connection: what Windows says it costs now.
    pub fn tell(&self, is_dear: bool) { if !self.is_pretended { self.is_on.set(is_dear) } }

    /// What holds now.
    pub fn limit(&self) -> DataLimit { if self.is_on() { DataLimit::saved() } else { DataLimit::None } }
}
