//! The episodes of one season on a title's page, and what the list remembers of the viewer.

use super::{EpisodePart, MenuAct, MenuLine, Season, TitleMenu, TitleWords};
use crate::core::{CoreCommand, Details, Episode};
use crate::downloads::DownloadStep;
use crate::look::{Measures, MeasuresKind};
use crate::player::PlaybackSettings;
use pplay_base::{Date, Setting, Signal, TaskSlot, exec, tr};
use pplay_draw::{Size, size};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::rc::Rc;

/// The episodes of one season, and a menu with the others. A series can have a thousand, so only what is in view is made.
pub struct EpisodeList {
    /// `None` until the viewer picks a season.
    picked: Signal<Option<Option<i64>>>,
    /// The part of a long season that they picked, by its season.
    picked_part: Signal<FxHashMap<Option<i64>, usize>>,
    /// The seasons whose earlier episodes they asked for.
    opened: Signal<FxHashSet<Option<i64>>>,
    /// The last one picked comes after the one before it, and not before it.
    pub goes_on: Signal<bool>,
    /// What was next when a film came up over the page.
    before: RefCell<Option<String>>,
    /// Where the row goes once that film is gone.
    pub goal: Signal<Option<String>>,
    /// What the viewer looks for. `None` without the field.
    pub wanted: Signal<Option<String>>,
    /// Asked once, so that the line doesn't vanish under the finger that just used the menu.
    pub explains_menu: bool,
    follows: TaskSlot,
}

impl Default for EpisodeList {
    fn default() -> EpisodeList {
        EpisodeList { picked: Signal::default(), picked_part: Signal::default(), opened: Signal::default(), goes_on: Signal::new(true),
            before: RefCell::default(),
                      goal: Signal::default(), wanted: Signal::default(), explains_menu: !EpisodeList::KNOWS_MENU.peek(), follows: TaskSlot::new() }
    }
}

impl EpisodeList {
    const KNOWS_MENU: Setting<bool> = Setting::new("KnowsEpisodeMenu", false);
    /// With more than so many, one who knows the number doesn't want to look through them.
    pub const MANY: usize = 60;

    pub fn hint() -> String { tr!("Right-click an episode to choose its source, download it or mark it.") }

    /// - `next`: the list opens at this one: what Play starts, or what the viewer waits for.
    pub fn shown<'a>(&self, seasons: &'a [Season], next: Option<&str>) -> Option<&'a Season> {
        if let Some(picked) = self.picked.get() && let Some(season) = seasons.iter().find(|season| season.number == picked) { return Some(season) }
        seasons.iter().find(|season| season.episodes.iter().any(|episode| Some(episode.id.as_str()) == next)).or_else(|| seasons.first())
    }

    pub fn pick(&self, number: Option<i64>, from: &Season, seasons: &[Season]) {
        self.goes_on.set(SeasonChange::goes_on(from.number, number, seasons));
        self.picked.set(Some(number));
    }

    /// Which part of a long season is shown.
    pub fn part<'a>(&self, season: &Season, parts: &'a [EpisodePart], next: Option<&str>) -> Option<&'a EpisodePart> {
        let picked = self.picked_part.with(|picked| picked.get(&season.number).copied());
        if let Some(part) = picked.and_then(|picked| parts.iter().find(|part| part.id() == picked)) { return Some(part) }
        let place = season.episodes.iter().position(|episode| Some(episode.id.as_str()) == next).unwrap_or(0);
        parts.iter().find(|part| part.places.contains(&place)).or_else(|| parts.first())
    }

    pub fn pick_part(&self, season: &Season, part: &EpisodePart) { self.picked_part.update(|picked| { picked.insert(season.number, part.id()); }) }

    /// How many of those that are shown are left out at first. Only where they stand below each other.
    pub fn hidden(&self, season: &Season, shown: &[Episode], next: Option<&str>) -> usize {
        if self.opened.with(|opened| opened.contains(&season.number)) { return 0 }
        EpisodePart::hidden(shown.iter().position(|episode| Some(episode.id.as_str()) == next))
    }

    pub fn show_earlier(&self, season: &Season) { self.opened.update(|opened| { opened.insert(season.number); }) }

    /// Whoever comes back from a film finds the list where they are now. What is marked by hand on an open page moves nothing.
    /// For each change of these two.
    pub fn follow(self: &Rc<Self>, next: Option<&str>, is_under_film: bool, videos: &[Episode]) {
        self.follows.cancel();
        if is_under_film {
            let mut before = self.before.borrow_mut();
            if before.is_none() { *before = next.map(str::to_owned) }
            return;
        }
        let Some(before) = self.before.borrow().clone() else { return };
        if let Some(next) = next && next != before {
            let season = videos.iter().find(|episode| episode.id == next).and_then(|episode| episode.season);
            if self.picked.peek() != Some(season) { self.picked.set(None) }
            self.picked_part.update(|picked| { picked.remove(&season); });
            self.goal.set(Some(next.to_owned()));
        }
        // The last word about the film can come when it is already gone.
        let list = Rc::downgrade(self);
        self.follows.start(async move {
            exec::millis(1500).await;
            let Some(list) = list.upgrade() else { return };
            *list.before.borrow_mut() = None;
            list.goal.set(None);
        });
    }

    /// Return in the field. True when it is to be left open, with what was found.
    pub fn entered(&self) -> bool {
        if self.wanted.peek().unwrap_or_default().chars().all(char::is_whitespace) { self.wanted.set(None); false } else { true }
    }

    /// What the field says while it goes away doesn't bring it back.
    pub fn typed(&self, text: String) { if self.wanted.peek_with(Option::is_some) { self.wanted.set(Some(text)) } }

    /// Then every card keeps the room, or the page would move each time one that has a story comes into view.
    pub fn tells(episodes: &[Episode]) -> bool {
        let hides = PlaybackSettings::hides_spoilers();
        episodes.iter().any(|episode| episode.overview.is_some() && episode.covered_if(hides).story().is_some())
    }

    /// Nothing comes before it.
    pub fn begins(episode: &Episode, season: &Season) -> bool { season.episodes.first().is_some_and(|first| first.id == episode.id)
        && season.number.unwrap_or(0) <= 1 }

    /// The menu of an episode, as far as it isn't about its download, which comes last.
    /// - `is_first`: nothing comes before it.
    pub fn menu(episode: &Episode, is_first: bool) -> Vec<EpisodeLine> {
        let choose = EpisodeLine { name: tr!("Choose a source"), icon: "list", act: EpisodeAct::Choose };
        if episode.upcoming { return vec![choose] }
        let (name, icon) = TitleMenu::mark(episode.watched);
        let mut lines = vec![EpisodeLine { name: tr!("Play"), icon: "film", act: EpisodeAct::Play }, choose, EpisodeLine { name, icon, act: EpisodeAct::Mark }];
        if !is_first { lines.push(EpisodeLine { name: tr!("Mark as watched up to here"), icon: "check", act: EpisodeAct::MarkUpTo }) }
        lines
    }

    /// Whoever used the menu once doesn't need to be told of it the next time.
    pub fn learned() { EpisodeList::KNOWS_MENU.set(true) }

    /// What a tap does, for the screen reader. Now and then there is a copy before the day. The list of sources says calmly when there is none.
    pub fn spoken_hint(episode: &Episode) -> String { if episode.upcoming { tr!("Not out yet. Shows its sources") } else { tr!("Plays it") } }

    pub fn mark(episode: &Episode) -> CoreCommand { CoreCommand::SetWatched { watched: !episode.watched, video: Some(episode.id.clone()), season: None } }
    pub fn mark_up_to(episode: &Episode) -> CoreCommand { CoreCommand::WatchedUpTo { video: episode.id.clone() } }

    /// `None` where there is no season to mark.
    pub fn mark_season(season: &Season) -> Option<CoreCommand> {
        Some(CoreCommand::SetWatched { watched: !season.is_watched(), video: None, season: Some(u32::try_from(season.number?).ok()?) })
    }

    /// The line that marks a season, in the menu with its name. `None` where nothing of it is out.
    pub fn season_line(season: &Season) -> Option<MenuLine> {
        if season.number.is_none() || season.episodes.iter().all(|episode| episode.upcoming) { return None }
        let is_watched = season.is_watched();
        let (name, icon) = if is_watched { (tr!("Mark season as not watched"), "eyeoff") } else { (tr!("Mark season as watched"), "eye") };
        Some(MenuLine { name, icon, act: MenuAct::Mark(!is_watched), is_on: false })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EpisodeAct { Play, Choose, Mark, MarkUpTo }

/// A line in the menu of an episode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpisodeLine { pub name: String, pub icon: &'static str, pub act: EpisodeAct }

/// A season makes way for another: a later one comes in from the right, and an earlier one from the left.
pub struct SeasonChange;

impl SeasonChange {
    /// By their places, because the specials stand last.
    pub fn goes_on(old: Option<i64>, new: Option<i64>, seasons: &[Season]) -> bool {
        let place = |number: Option<i64>| seasons.iter().position(|season| season.number == number).unwrap_or(0);
        place(new) >= place(old)
    }
}

/// An episode below the others.
pub struct EpisodeRow;

impl EpisodeRow {
    pub const SMALL: Size = size(132.0, 75.0);

    /// Larger where a window is wide enough and yet has its episodes below each other, as on a screen held upright.
    pub fn still(measures: &Measures) -> Size { if measures.kind() == MeasuresKind::Phone { EpisodeRow::SMALL } else { size(212.0, 119.0) } }
}

/// What stands under an episode's name.
#[derive(Clone, Default)]
pub struct EpisodeText {
    /// How its download stands, and that in words: `DownloadWords.action`.
    pub download: Option<(DownloadStep, String)>,
    /// It is the one on screen.
    pub is_playing: bool,
    /// Its season too, among episodes of others.
    pub says_number: bool,
}

impl EpisodeText {
    pub fn notes(&self, episode: &Episode, details: &Details, now: Date, is_spoken: bool) -> String {
        // The arrow says it by itself.
        let state = self.download.as_ref().filter(|(step, _)| *step != DownloadStep::Done || is_spoken).map(|(_, words)| words.clone());
        [
            if self.says_number { episode.number() } else { None }, state,
            if self.is_playing { Some(tr!("Playing now")) } else { TitleWords::note(episode, details, now, is_spoken) },
            episode.overall.filter(|_| !self.says_number).map(|overall| tr!("%@ overall", overall)),
        ].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    /// The name of the picture before them.
    pub fn icon(&self, episode: &Episode) -> Option<&'static str> {
        match self.download {
            Some((DownloadStep::Done, _)) => Some("drop"),
            Some((DownloadStep::Failed, _)) => Some("info"),
            _ => episode.upcoming.then_some("calendar"),
        }
    }
}
