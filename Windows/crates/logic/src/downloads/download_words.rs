//! What the downloads say, and how they stand together.

use super::{Download, DownloadState, Downloads, Hold};
use crate::core::{KeptTitle, Words};
use crate::home::HomeWords;
use crate::shell::TitleRef;
use pplay_base::words::InWords;
use pplay_base::{dates, tr};
use rustc_hash::FxHashSet;

/// The episode that a download's detail tells about, such as "S1 E4, Line of Sight" or "S2 E1 (25), Reply".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpisodeName {
    pub season: i64,
    pub episode: i64,
    /// From the first episode of the series on, for anime.
    pub overall: Option<i64>,
    pub name: Option<String>,
}

/// Up to six digits at its beginning, and what comes after them.
fn number(text: &str) -> Option<(i64, &str)> {
    let end = text.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=6).contains(&end) { return None }
    Some((text[..end].parse().ok()?, &text[end..]))
}

impl EpisodeName {
    pub fn of(detail: Option<&str>) -> Option<EpisodeName> {
        let (season, rest) = number(detail?.strip_prefix('S')?)?;
        let (episode, mut rest) = number(rest.strip_prefix(" E")?)?;
        let mut overall = None;
        if let Some(inside) = rest.strip_prefix(" (") {
            let (number, after) = number(inside)?;
            (overall, rest) = (Some(number), after.strip_prefix(')')?);
        }
        let name = if rest.is_empty() { None } else { Some(rest.strip_prefix(", ").filter(|name| !name.is_empty() && !name.contains('\n'))?.to_owned()) };
        Some(EpisodeName { season, episode, overall, name })
    }

    /// "4. Line of Sight"
    pub fn line(&self) -> String {
        match &self.name { Some(name) => format!("{}. {name}", self.episode), None => tr!("Episode %@", self.episode) }
    }

    /// "S1 E4"
    pub fn short(&self) -> String { format!("S{} E{}", self.season, self.episode) }
}

impl Download {
    pub fn episode(&self) -> Option<EpisodeName> { EpisodeName::of(self.about.detail.as_deref()) }
    pub fn is_episode(&self) -> bool { self.title.is_series() || self.episode().is_some() }

    /// A series, or "Kestrel Station, S1 E4" for one of its episodes.
    pub fn full_name(&self) -> String {
        match self.episode() { Some(episode) => format!("{}, {}", self.title.name, episode.short()), None => self.title.name.clone() }
    }

    /// The same in whole words, for the screen reader.
    pub fn spoken_name(&self) -> String {
        match self.episode() {
            Some(episode) => format!("{}, {}", self.title.name, tr!("Season %@, episode %@", episode.season, episode.episode)),
            None => self.title.name.clone(),
        }
    }

    /// On its line in a list: "4. Line of Sight", or the name of a film.
    pub fn line(&self) -> String { self.episode().map_or_else(|| self.title.name.clone(), |episode| episode.line()) }

    /// The title with the picture that was up when it was downloaded, which can be of its episode.
    pub fn pictured(&self) -> TitleRef {
        let mut title = self.title.clone();
        title.poster = title.poster.or_else(|| self.about.poster.clone());
        title.background = self.about.art.clone().or(title.background);
        title
    }

    /// It was played from here to the end, or is a film that the account counts as watched.
    pub fn is_watched(&self, films: &FxHashSet<String>) -> bool {
        self.is_playable() && (self.is_seen == Some(true) || films.contains(&self.title.id) && !self.is_episode())
    }

    /// - `films`: what the account counts as watched.
    /// - `going`: what the viewer is in the middle of.
    pub fn seen(&self, films: &FxHashSet<String>, going: &[KeptTitle]) -> DownloadSeen {
        if self.is_watched(films) { return DownloadSeen::Watched }
        let one = going.iter().find(|one| one.id == self.title.id && (!self.is_episode() || one.video == self.title.video));
        one.filter(|one| (0.01..=0.9).contains(&one.progress)).map_or(DownloadSeen::Fresh, |one| DownloadSeen::Part { part: one.progress, left: one.left })
    }
}

/// What can be asked of a list of downloads.
pub trait DownloadList {
    /// Those that could go: played from here to the end, or films that the account counts as watched.
    fn watched(&self, films: &FxHashSet<String>) -> Vec<&Download>;
    /// The film or episode, if all of it is here.
    fn finished(&self, title: &TitleRef) -> Option<&Download>;
    /// Those on their way: what runs, then what needs the viewer, then those that wait in the order in which they start.
    fn on_their_way(&self) -> Vec<&Download>;
    /// The ids of those of which all is here.
    fn finished_among(&self, titles: &[TitleRef]) -> FxHashSet<String>;
}

impl DownloadList for [Download] {
    fn watched(&self, films: &FxHashSet<String>) -> Vec<&Download> { self.iter().filter(|one| one.is_watched(films)).collect() }

    fn finished(&self, title: &TitleRef) -> Option<&Download> {
        // Which episode comes next isn't known without a video, but there is only one film.
        if title.video.is_none() && title.is_series() { return None }
        self.iter().find(|one| {
            one.is_playable() && one.title.id == title.id && one.title.r#type == title.r#type
                && if title.video.is_none() { !one.is_episode() } else { one.title.video == title.video }
        })
    }

    fn on_their_way(&self) -> Vec<&Download> {
        let mut all: Vec<&Download> = self.iter().rev().filter(|one| !one.is_playable()).collect();
        all.sort_by_key(|one| match one.state { DownloadState::Running => 0, DownloadState::Failed(_) => 1, DownloadState::Waiting => 2, _ => 3 });
        all
    }

    fn finished_among(&self, titles: &[TitleRef]) -> FxHashSet<String> {
        titles.iter().filter(|title| self.finished(title).is_some()).map(|title| title.id.clone()).collect()
    }
}

/// A film, or the episodes of one series.
#[derive(Clone, Debug, PartialEq)]
pub struct DownloadGroup { pub id: String, pub items: Vec<Download> }

impl DownloadGroup {
    pub fn bytes(&self) -> i64 { self.items.iter().map(|one| one.bytes).sum() }

    /// In the order of the downloads. Episodes are in their own order.
    pub fn all<'a>(items: impl IntoIterator<Item = &'a Download>) -> Vec<DownloadGroup> {
        let mut groups: Vec<DownloadGroup> = vec![];
        for item in items {
            let is_episode = item.is_episode();
            let id = if is_episode { format!("{}/{}", item.title.r#type, item.title.id) } else { item.id.to_string() };
            match groups.iter_mut().find(|group| is_episode && group.id == id) {
                Some(group) => group.items.push(item.clone()),
                None => groups.push(DownloadGroup { id, items: vec![item.clone()] }),
            }
        }
        for group in &mut groups { group.items.sort_by_cached_key(|one| one.episode().map_or(i64::MAX, |episode| episode.season * 1_000_000 + episode.episode)) }
        groups
    }

    /// The one the viewer was last at, or else the first.
    pub fn next(&self, last: Option<&str>) -> Option<&Download> {
        self.items.iter().find(|one| last.is_some() && one.title.video.as_deref() == last).or(self.items.first())
    }

    /// "Episodes 2 and 3, 4.6 GB", or "2026, 3.1 GB" for a film.
    pub fn note(&self) -> String {
        let (first, size) = (self.items.first(), DownloadWords::size(self.bytes()));
        if first.is_some_and(Download::is_episode) {
            let names: Vec<_> = self.items.iter().map(Download::episode).collect();
            return tr!("%@, %@", DownloadWords::episodes(&names), size);
        }
        match first.and_then(|one| one.about.detail.as_deref()).filter(|detail| !detail.is_empty()) { Some(detail) => format!("{detail}, {size}"), None => size }
    }
}

/// How much of a download the viewer has seen, here or anywhere else.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DownloadSeen {
    #[default]
    Fresh,
    Watched,
    /// - `left`: in seconds.
    Part { part: f64, left: Option<f64> },
}

impl DownloadSeen {
    /// For the line on its picture.
    pub fn part(self) -> Option<f64> { if let DownloadSeen::Part { part, .. } = self { Some(part) } else { None } }

    /// "42% watched"
    pub fn words(self) -> Option<String> {
        match self {
            DownloadSeen::Fresh => None,
            DownloadSeen::Watched => Some(tr!("Watched"; "single")),
            DownloadSeen::Part { part, .. } => Some(tr!("%@ watched", dates::percent(part))),
        }
    }

    /// "21 min left"
    pub fn left(self) -> Option<String> {
        let DownloadSeen::Part { left: Some(left), .. } = self else { return None };
        if !(left > 0.0 && left < 360_000.0) { return None }
        Some(tr!("%@ left", HomeWords::length(((left / 60.0).round() as i64).max(1))))
    }
}

/// The room on the device, in parts of all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DownloadRoom { pub others: f64, pub own: f64 }

impl DownloadRoom {
    pub fn new(used: i64, free: i64, total: Option<i64>) -> DownloadRoom {
        let all = total.unwrap_or(0).max(used.saturating_add(free)) as f64;
        if all <= 0.0 { return DownloadRoom { others: 0.0, own: 0.0 } }
        let own = used as f64 / all;
        DownloadRoom { others: (1.0 - own - free as f64 / all).max(0.0), own }
    }
}

pub struct DownloadWords;

impl DownloadWords {
    /// "11.5 GB" or "640 MB", counted as add-ons count the size of a source.
    pub fn size(bytes: i64) -> String {
        let megabytes = bytes.max(0) as f64 / f64::from(1 << 20);
        if megabytes < 1000.0 { return tr!("%@ MB", if bytes > 0 { (megabytes.round() as i64).max(1) } else { 0 }) }
        let tenths = (megabytes / 1024.0 * 10.0).round() as i64;
        if tenths % 10 == 0 || tenths >= 1000 { tr!("%@ GB", (tenths as f64 / 10.0).round() as i64) } else { tr!("%@.%@ GB", tenths / 10, tenths % 10) }
    }

    /// Never 100 before all of it is there.
    pub fn percent(download: &Download) -> Option<i64> { download.share().map(|share| ((share * 100.0) as i64).min(99)) }

    fn reason(hold: Hold) -> String { match hold { Hold::Wifi => tr!("Waiting for Wi-Fi"), Hold::Connection => tr!("Waiting for a connection") } }

    /// As it stands now, with what holds all of them up.
    pub fn now(download: &Download) -> String {
        let downloads = Downloads::shared();
        DownloadWords::state(download, downloads.hold.get(), downloads.is_full())
    }

    /// "62% of 2.3 GB, 4 min left"
    /// - `is_full`: others run, so one that waits does so for its turn.
    pub fn state(download: &Download, hold: Option<Hold>, is_full: bool) -> String {
        let size = |bytes| DownloadWords::size(bytes);
        let part = || download.size.and_then(|all| DownloadWords::percent(download).map(|percent| tr!("%@ of %@", format!("{percent}%"), size(all))));
        let here = || part().unwrap_or_else(|| size(download.bytes));
        let begun = |words: String| if download.bytes > 0 { format!("{words}, {}", here()) } else { words };
        match &download.state {
            DownloadState::Waiting if download.is_renewing == Some(true) => tr!("Getting a new link"),
            DownloadState::Waiting | DownloadState::Running if hold.is_some() => begun(hold.map(DownloadWords::reason).unwrap_or_default()),
            DownloadState::Waiting if is_full => begun(tr!("Next in line")),
            DownloadState::Waiting => if download.bytes > 0 { tr!("Waiting at %@", here()) } else { tr!("Waiting") },
            DownloadState::Running => {
                let so_far = part().unwrap_or_else(|| tr!("%@ so far", size(download.bytes)));
                match DownloadWords::left(download) { Some(left) => format!("{so_far}, {}", left.after_comma()), None => so_far }
            }
            DownloadState::Paused => tr!("Paused at %@", here()),
            DownloadState::Failed(_) if download.lacks_room == Some(true) => tr!("There isn’t enough room. Make some, and it goes on by itself."),
            DownloadState::Failed(why) => {
                let why = if why.is_empty() { tr!("It didn’t come through.") } else { why.clone() };
                if download.again.is_none() { why } else { format!("{why} {}", tr!("PPlay tries again by itself.")) }
            }
            DownloadState::Done => size(download.bytes),
        }
    }

    /// Nothing when it would take days, because then nobody can tell.
    fn left(download: &Download) -> Option<String> {
        let (size, speed) = (download.size?, download.speed.filter(|speed| *speed > 0.0)?);
        if size <= download.bytes { return None }
        let exact = (size - download.bytes) as f64 / speed / 60.0;
        if exact >= 48.0 * 60.0 { return None }
        Some(tr!("%@ left", HomeWords::length(download.minutes_left.unwrap_or_else(|| (exact.ceil() as i64).max(1)))))
    }

    /// On the button and in the menu of a film or episode.
    pub fn action(download: Option<&Download>, is_asking: bool, hold: Option<Hold>) -> String {
        let Some(download) = download else { return if is_asking { tr!("Finding a source") } else { tr!("Download") } };
        if let Some(hold) = hold.filter(|_| download.is_moving()) { return DownloadWords::reason(hold) }
        match download.state {
            DownloadState::Waiting => tr!("Waiting to download"),
            DownloadState::Running => match DownloadWords::percent(download) {
                Some(percent) => format!("{} {percent}%", tr!("Downloading")),
                None => tr!("Downloading"),
            },
            DownloadState::Paused => tr!("Download paused"),
            DownloadState::Failed(_) => tr!("Download failed"),
            DownloadState::Done => tr!("Downloaded"),
        }
    }

    /// How many episodes still need a source.
    pub fn finding(count: usize, is_offline: bool) -> String {
        let count = count as i64;
        if is_offline { tr!("%lld episodes are waiting for a connection", count = count) } else { tr!("Finding sources for %lld episodes", count = count) }
    }

    /// "Episodes 2 and 3", "Season 2, episodes 1 to 4" or "7 episodes".
    pub fn episodes(names: &[Option<EpisodeName>]) -> String {
        let count = || tr!("%lld episodes", count = names.len() as i64);
        let known: Vec<&EpisodeName> = names.iter().flatten().collect();
        let mut numbers: Vec<i64> = known.iter().map(|name| name.episode).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let (Some(season), Some(first), Some(last)) = (known.first().map(|name| name.season), numbers.first(), numbers.last()) else { return count() };
        if known.len() != names.len() || known.iter().any(|name| name.season != season) { return count() }
        if numbers.len() == 1 {
            return match season {
                1 => tr!("Episode %@", first),
                0 => tr!("Specials, episode %@", first),
                _ => tr!("Season %@, episode %@", season, first),
            };
        }
        let list = if numbers.len() > 2 && last - first == numbers.len() as i64 - 1 { tr!("%@ to %@", first, last) }
            else if numbers.len() > 4 { return count() }
            else { Words::list(&numbers.iter().map(i64::to_string).collect::<Vec<_>>()) };
        match season { 1 => tr!("Episodes %@", list), 0 => tr!("Specials, episodes %@", list), _ => tr!("Season %@, episodes %@", season, list) }
    }
}
