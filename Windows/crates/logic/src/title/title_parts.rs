//! What a title's page is put together from, apart from its episodes: its words, and what stands where.

use super::{DataLimit, SourceChoice, SourceStep, TitleWords};
use crate::core::Url;
use pplay_base::dates::{Style, percent};
use pplay_base::{Calendar, Date, tr};
use std::time::Duration;

/// What stands in the place of something that isn't there: a picture among the icons, a title, and what it means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeWords { pub icon: &'static str, pub title: String, pub text: String }

// Play and where it plays from

/// Play on a title's page, and the small one in the strip at the top.
pub struct PlayButton {
    pub label: String,
    /// The same in full words.
    pub spoken: String,
    /// It finds an add-on, as nothing can play without another one.
    pub finds_addon: bool,
    pub is_off: bool,
}

impl PlayButton {
    /// - `label`, `spoken`: what it says where it plays.
    /// - `is_here`: the film or episode is on the device.
    pub fn new(step: &SourceStep, is_here: bool, label: String, spoken: String) -> PlayButton {
        // Where nothing can play without another add-on, that is the thing to do.
        let lacks = matches!(step, SourceStep::NoAddons { .. }) && !is_here;
        let is_hopeless = !matches!(step, SourceStep::Asking(_) | SourceStep::Found(_));
        let (label, spoken) = if lacks { (tr!("Find an add-on"), tr!("Find an add-on")) } else { (label, spoken) };
        PlayButton { label, spoken, finds_addon: lacks, is_off: is_hopeless && !is_here && !lacks }
    }

    pub fn icon(&self) -> &'static str { if self.finds_addon { "plus" } else { "play" } }
}

/// How far the viewer is in what Continue plays, for the screen reader where no words say it.
pub fn watched_part(part: f64) -> String { tr!("%@ watched", percent(part)) }

/// "Ends at 10:41 PM", if it is started now.
pub struct EndsLine;

impl EndsLine {
    /// - `seconds`: how long it takes.
    pub fn words(seconds: f64, now: Date) -> String { tr!("Ends at %@", (now + seconds).formatted(Style::Time)) }

    /// It is only worked out when the clock goes to the next minute.
    pub fn next(now: Date) -> Duration { Duration::from_secs((60 - Calendar::viewers().second(now)).max(1) as u64) }
}

/// What a tap on the line about the source does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceLineAct { Nothing, Choose, AskAgain }

/// Which source Play starts, and the way to another one.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceLine {
    pub small: String,
    pub large: String,
    /// `small` in full words, where it isn't said as it is written.
    pub spoken: Option<String>,
    /// How many add-ons `small` speaks of.
    pub count: Option<usize>,
    /// Shown with its badges instead of `large`.
    pub choice: Option<SourceChoice>,
    pub action: Option<String>,
    pub act: SourceLineAct,
}

/// Where the line about the source stands.
#[derive(Clone, Copy, Default)]
pub struct SourceLinePlace<'a> {
    /// "S1 E2"
    pub episode: Option<&'a str>,
    /// The same in full words.
    pub spoken: Option<&'a str>,
    /// It is a film that nobody can have yet.
    pub is_coming: bool,
    /// The film or episode is on the device.
    pub is_here: bool,
}

impl SourceLine {
    /// - `limit`: what holds now, `DearData::limit`.
    pub fn new(step: &SourceStep, place: SourceLinePlace, limit: DataLimit) -> SourceLine {
        let name = place.episode.map_or_else(|| tr!("Source"), |episode| tr!("Source for %@", episode));
        let full = place.spoken.map(|spoken| tr!("Source for %@", spoken));
        let plain = |small: String, large: String| SourceLine { small, large, spoken: None, count: None, choice: None, action: None,
            act: SourceLineAct::Nothing };
        let named = |large: String| SourceLine { spoken: full.clone(), ..plain(name.clone(), large) };
        let choosing = |line: SourceLine, action: String| SourceLine { action: Some(action), act: SourceLineAct::Choose, ..line };
        let again = |line: SourceLine| SourceLine { action: Some(tr!("Try again")), act: SourceLineAct::AskAgain, ..line };
        let asked = |count: usize, large: String| SourceLine { count: Some(count), ..plain(tr!("Asked %@", TitleWords::addons(count)), large) };
        // Play starts that one, unless another is picked from the add-ons.
        if place.is_here {
            let line = named(tr!("Downloaded"));
            return if matches!(step, SourceStep::Found(_)) { choosing(line, tr!("Change")) } else { line };
        }
        match step {
            SourceStep::Asking(0) => plain(tr!("Asking your add-ons"), tr!("Looking for a source")),
            SourceStep::Asking(count) => SourceLine { count: Some(*count), ..plain(tr!("Asking %@", TitleWords::addons(*count)), tr!("Looking for a source")) },
            SourceStep::Found(choice) => {
                let line = named(choice.short());
                let line = if limit == DataLimit::None { line } else {
                    SourceLine { small: tr!("%@ on mobile data", line.small), spoken: line.spoken.map(|spoken| tr!("%@ on mobile data", spoken)), ..line }
                };
                choosing(SourceLine { choice: Some(choice.clone()), ..line }, tr!("Change"))
            }
            SourceStep::Elsewhere(count) => choosing(asked(*count, tr!("Only in the browser")), tr!("Show")),
            // None of them is for a title of this type.
            SourceStep::Nothing(0) if place.is_coming => named(tr!("Not out yet")),
            SourceStep::Nothing(0) => again(named(tr!("No source found"))),
            // Asking again brings nothing before the day.
            SourceStep::Nothing(count) if place.is_coming => asked(*count, tr!("Not out yet")),
            SourceStep::Nothing(count) => again(asked(*count, tr!("No source found"))),
            // The button above has the way on.
            SourceStep::NoAddons { has_pages: true } => choosing(plain(tr!("No add-on has sources yet"), tr!("Only in the browser")), tr!("Show")),
            SourceStep::NoAddons { has_pages: false } => named(tr!("No add-on has sources yet")),
        }
    }

    /// For the screen reader.
    pub fn label(&self) -> String { format!("{}, {}", self.spoken.as_ref().unwrap_or(&self.small), self.large) }
}

// What it is about

/// The description, and a way to the rest of a long one.
pub struct Synopsis;

impl Synopsis {
    /// One line more takes no more room than the way to it.
    /// - `short`: how high it is with so many lines.
    pub fn fits(whole: f64, short: f64, lines: usize) -> bool { whole <= short * (lines + 1) as f64 / lines as f64 + 4.0 }

    /// Not all of it is shown.
    /// - `opens_aside`: a tap on it opens the rest beside it, because there is no room to grow over artwork, and none for a line more.
    pub fn is_cut(whole: f64, short: f64, lines: usize, opens_aside: bool) -> bool { whole > short + 1.0
        && (opens_aside || !Synopsis::fits(whole, short, lines)) }

    /// The word that opens or closes it, and the same for the screen reader.
    pub fn more(is_open: bool) -> (String, String) {
        if is_open { (tr!("Less"), tr!("Show less of the description")) } else { (tr!("More"; "story"), tr!("Show the whole description")) }
    }
}

/// When a series goes on, and the way to be told of it.
pub struct ComingLine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComingOffer { Ask, Told }

impl ComingLine {
    /// `None` where there is nothing to turn on, or where that was done before.
    /// - `wants_episodes`: the viewer is told of new episodes: `Notices.wanted` has `.episodes`.
    /// - `is_told`: they asked for it here.
    pub fn offer(is_series: bool, wants_episodes: bool, is_told: bool) -> Option<ComingOffer> {
        if !is_series { return None }
        if !wants_episodes { Some(ComingOffer::Ask) } else { is_told.then_some(ComingOffer::Told) }
    }
}

impl ComingOffer {
    pub fn name(self) -> String { match self { ComingOffer::Ask => tr!("Tell me"), ComingOffer::Told => tr!("You’ll be told") } }
}

// Library, trailer, watched

/// What a button on a title's page does.
#[derive(Clone, Debug, PartialEq)]
pub enum TitleAct {
    /// Into the library, or out of it.
    Keep(bool),
    Watch(Url),
    /// Every episode, which is asked first.
    AskAboutAll,
    SetWatched(bool),
    ToggleQueue,
    PlayFromStart,
    Download,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TitleAction {
    pub name: String,
    /// The name of its picture among the icons.
    pub icon: &'static str,
    pub is_on: bool,
    pub hint: String,
    /// The same for what takes the other's place, such as "Add to library" and "In library".
    pub slot: usize,
    /// In its name, such as how much of a download is here.
    pub percent: Option<i64>,
    /// It was asked for, and isn't there yet.
    pub is_on_its_way: bool,
    pub act: TitleAct,
}

impl TitleAction {
    pub fn new(name: String, icon: &'static str, slot: usize, act: TitleAct) -> TitleAction {
        TitleAction { name, icon, is_on: false, hint: String::new(), slot, percent: None, is_on_its_way: false, act }
    }

    pub fn lit(self, hint: String) -> TitleAction { TitleAction { is_on: true, hint, ..self } }

    /// Two are always there, as they help to decide. The others wait in the menu until they say something about the title: that it was
    /// watched, is in the queue or is downloaded.
    pub fn is_in_menu(&self) -> bool { self.slot > 1 && !self.is_on && !self.is_on_its_way }
}

/// In the place of a placeholder when an add-on takes long.
pub fn slow_words() -> String { tr!("This is taking longer than usual.") }
