//! What the page with the downloads says and does, and the row on Home while there is no connection.

use super::{Download, DownloadGetter, DownloadGroup, DownloadList, DownloadSeen, DownloadState, DownloadWords, Downloads, Hold};
use crate::core::{Core, KeptTitle};
use crate::home::HomeKind;
use pplay_base::{InWords, tr, untracked};
use rustc_hash::FxHashSet;

/// The button at the end of one that is on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingEnd { Pause, Resume, Retry }

impl LoadingEnd {
    pub fn of(state: &DownloadState) -> LoadingEnd {
        match state {
            DownloadState::Waiting | DownloadState::Running | DownloadState::Done => LoadingEnd::Pause,
            DownloadState::Paused => LoadingEnd::Resume,
            DownloadState::Failed(_) => LoadingEnd::Retry,
        }
    }

    pub fn name(self) -> String { match self { LoadingEnd::Pause => tr!("Pause"), LoadingEnd::Resume => tr!("Resume"), LoadingEnd::Retry => tr!("Try again") } }
    pub fn icon(self) -> &'static str { match self { LoadingEnd::Pause => "hold", LoadingEnd::Resume => "drop", LoadingEnd::Retry => "refresh" } }

    pub fn press(self, item: &Download, downloads: &'static Downloads) { if self == LoadingEnd::Pause { downloads.pause(item.id) } else { downloads.resume(item.id) } }
}

/// What can be done with all that are on their way, below their list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WayButton { UseMobile, PauseAll, ResumeAll, RetryAll }

impl WayButton {
    pub fn all(items: &[&Download], hold: Option<Hold>) -> Vec<WayButton> {
        let (is_many, is_moving) = (items.len() > 1, items.iter().any(|one| one.is_moving()));
        let is_paused = !is_moving && items.iter().any(|one| one.state == DownloadState::Paused);
        let retries = items.iter().filter(|one| one.state.is_failed()).count() > 1;
        [(WayButton::UseMobile, hold == Some(Hold::Wifi) && is_moving), (WayButton::PauseAll, is_many && is_moving), (WayButton::ResumeAll, is_many && is_paused),
         (WayButton::RetryAll, retries)].into_iter().filter(|one| one.1).map(|one| one.0).collect()
    }

    pub fn name(self) -> String {
        match self {
            WayButton::UseMobile => tr!("Use mobile data this once"),
            WayButton::PauseAll => tr!("Pause all"),
            WayButton::ResumeAll => tr!("Resume all"),
            WayButton::RetryAll => tr!("Try all again"),
        }
    }

    pub fn press(self, downloads: &'static Downloads) {
        match self {
            WayButton::UseMobile => downloads.use_mobile_once(),
            WayButton::PauseAll => downloads.pause_all(),
            WayButton::ResumeAll => downloads.resume_all(),
            WayButton::RetryAll => downloads.retry_all(),
        }
    }
}

pub struct DownloadsPage;

impl DownloadsPage {
    /// What failed and isn't tried again by itself. It is on the page, so nothing outside has to point to it.
    pub fn failed(items: &[Download]) -> Vec<super::DownloadId> { items.iter().filter(|one| one.state.is_failed() && one.again.is_none()).map(|one| one.id).collect() }

    /// "42 GB used by PPlay, 120 GB free"
    pub fn room(used: i64, free: i64) -> String { tr!("%@ used by PPlay, %@ free", DownloadWords::size(used), DownloadWords::size(free)) }

    /// Below the name of one that is on its way. The last one has the number that rolls.
    pub fn notes(item: &Download) -> Vec<String> {
        [item.is_episode().then(|| item.title.name.clone()), item.origin.magnet.is_some().then(|| tr!("Shared by people")), Some(DownloadWords::now(item))]
            .into_iter().flatten().collect()
    }

    /// The one that rolls there.
    pub fn number(item: &Download, is_held: bool) -> Option<i64> { if item.state == DownloadState::Running && !is_held { DownloadWords::percent(item) } else { None } }
    /// The line on its picture.
    pub fn part(item: &Download) -> Option<f64> { if item.state.is_failed() { None } else { item.share() } }

    pub fn is_empty() -> bool { Downloads::shared().items().is_empty() && !DownloadGetter::shared().is_busy() }
}

/// Makes room in one go.
pub struct RemoveWatched { pub watched: Vec<Download> }

impl RemoveWatched {
    /// - `films`: what the account counts as watched.
    pub fn of(items: &[Download], films: &FxHashSet<String>) -> Option<RemoveWatched> {
        let watched: Vec<Download> = items.watched(films).into_iter().cloned().collect();
        (!watched.is_empty()).then_some(RemoveWatched { watched })
    }

    pub fn name(&self) -> String { tr!("Remove what you’ve watched, %@", DownloadWords::size(self.watched.iter().map(|one| one.bytes).sum())) }

    pub fn question(&self) -> String {
        if let [one] = self.watched.as_slice() { tr!("Remove %@?", one.full_name()) } else { tr!("Remove %lld downloads?", count = self.watched.len()) }
    }

    pub fn message(&self) -> String { [self.names(), Some(tr!("What you watched stays in your account."))].into_iter().flatten().collect::<Vec<_>>().join("\n\n") }

    /// Up to three of them by name. One is in the question already.
    fn names(&self) -> Option<String> {
        let count = self.watched.len();
        if count < 2 { return None }
        let mut names: Vec<String> = self.watched.iter().take(if count == 4 { 4 } else { 3 }).map(Download::full_name).collect();
        let more = count - names.len();
        if more > 0 { names.push(tr!("and %lld more", count = more)) }
        Some(names.join("\n"))
    }

    pub fn remove(&self, downloads: &'static Downloads) { for one in &self.watched { downloads.remove(one.id) } }
}

/// What stands at a film that is here, or at a series that opens to its episodes.
pub struct GroupWords<'a> {
    pub group: &'a DownloadGroup,
    /// What the account counts as watched.
    pub films: &'a FxHashSet<String>,
    /// What the viewer is in the middle of.
    pub going: &'a [KeptTitle],
}

impl GroupWords<'_> {
    /// The one that the arrow plays.
    pub fn next(&self) -> Option<&Download> {
        let title = &self.group.items.first()?.title.id;
        self.group.next(self.going.iter().find(|one| one.id == *title).and_then(|one| one.video.as_deref()))
    }

    pub fn seen(&self, item: &Download) -> DownloadSeen { item.seen(self.films, self.going) }

    /// Of a series where the viewer isn't at the first episode any more.
    fn next_note(&self) -> Option<String> {
        let next = self.next().filter(|_| self.group.items.len() > 1)?;
        let seen = self.seen(next);
        if Some(next.id) == self.group.items.first().map(|one| one.id) && seen.part().is_none() || seen == DownloadSeen::Watched { return None }
        Some([Some(tr!("Next: %@", next.line())), seen.left().map(|left| left.after_comma())].into_iter().flatten().collect::<Vec<_>>().join(", "))
    }

    /// Below the name.
    pub fn notes(&self) -> Vec<String> {
        let more = if self.group.items.len() > 1 { self.next_note() } else { self.group.items.first().and_then(|first| self.seen(first).left()) };
        [Some(self.group.note()), more].into_iter().flatten().collect()
    }

    /// Below an episode's name. The season is only said where there is more than one.
    pub fn episode_note(&self, item: &Download) -> String {
        let (episode, mut seasons) = (item.episode(), self.group.items.iter().map(|one| one.episode().map(|episode| episode.season)));
        let first = seasons.next();
        let season = episode.as_ref().filter(|_| seasons.any(|season| Some(season) != first)).map(|episode| tr!("Season %@", episode.season));
        let overall = episode.and_then(|episode| episode.overall).map(|number| tr!("%@ overall", number));
        [season, overall, Some(DownloadWords::size(item.bytes))].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    pub fn remove_name(&self) -> String { tr!("Remove these %lld episodes", count = self.group.items.len()) }

    /// The question, and what stands below it.
    pub fn remove_all(&self) -> (String, String) {
        let name = self.group.items.first().map_or("", |first| first.title.name.as_str());
        (tr!("Remove %lld episodes of %@?", count = self.group.items.len(), name),
         tr!("They take up %@. What you watched stays in your account.", DownloadWords::size(self.group.bytes())))
    }
}

pub struct HowWords;

impl HowWords {
    /// PPlay fetches everything itself on Windows, so nothing goes on without it.
    pub fn remark() -> String { tr!("Downloads come in while PPlay is open, and go on where they stopped when you open it again.") }

    /// What can always stay free. The one that is chosen is among them.
    pub fn spares(chosen: i64) -> Vec<i64> {
        let mut all = vec![5 << 30, 10 << 30, 20 << 30];
        if !all.contains(&chosen) { all.push(chosen); all.sort_unstable() }
        all
    }
}

/// What plays from the device, as a row of Home while there is no connection. A title's page can't load then, so all of a card plays.
pub struct ReadyRow;

impl ReadyRow {
    pub const MOST: usize = 20;

    /// - `only`: films or series alone.
    pub fn groups(items: &[Download], only: Option<HomeKind>) -> Vec<DownloadGroup> {
        DownloadGroup::all(items.iter().filter(|one| one.is_playable() && only.is_none_or(|only| one.title.r#type == only.raw())))
    }

    /// The one that a card plays.
    pub fn next<'a>(group: &'a DownloadGroup, core: &Core) -> Option<&'a Download> {
        let title = &group.items.first()?.title.id;
        untracked(|| core.continue_watching.with(|going| group.next(going.iter().find(|one| one.id == *title).and_then(|one| one.video.as_deref()))))
    }

    /// The second line of a card.
    pub fn line(group: &DownloadGroup, next: &Download) -> String { next.episode().map_or_else(|| group.note(), |episode| episode.line()) }
}
