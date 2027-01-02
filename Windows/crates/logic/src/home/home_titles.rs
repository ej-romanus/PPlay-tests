//! The titles that Home shows large.

use super::HomeWords;
use crate::anime::AnimeCounts;
use crate::core::{About, AboutVideo, KeptTitle, LoadState};
use crate::pictures::WantedStill;
use crate::player::PlaybackSettings;
use crate::shell::{FilmAbout, TitleRef};
use crate::title::Rating;
use pplay_base::{InWords, kept_enum, tr, tr_str};
use std::sync::Arc;

kept_enum!(
    /// Films or series alone.
    pub enum HomeKind { Films = "movie", Series = "series" }
);

impl HomeKind { pub fn name(self) -> &'static str { if self == HomeKind::Films { tr_str!("Films") } else { tr_str!("Series") } } }

fn is_on_its_way(about: &About) -> bool { matches!(about.state, LoadState::Loading | LoadState::Waiting) }

fn joined(parts: [Option<String>; 2], with: &str) -> String { parts.into_iter().flatten().collect::<Vec<_>>().join(with) }

/// One title of "Continue watching".
#[derive(Clone, Debug, PartialEq)]
pub struct HomeKept {
    pub title: KeptTitle,
    pub about: Option<Arc<About>>,
}

impl HomeKept {
    pub fn id(&self) -> &str { &self.title.id }

    /// Not for a viewer who doesn't want to know anything about it yet.
    fn video(&self) -> Option<&AboutVideo> {
        let video = self.about.as_ref()?.video.as_ref().filter(|video| self.title.video.as_ref() == Some(&video.id))?;
        if self.title.episode.is_some() && PlaybackSettings::hides_spoilers() { None } else { Some(video) }
    }

    /// The episode, if its own picture is to be shown.
    pub fn still(&self) -> Option<WantedStill> {
        if self.is_deciding() { return None }
        self.video().map(|video| WantedStill::of_video(video, self.about.as_ref().map_or(&[], |about| &about.genres)))
    }

    /// Which picture it will be isn't known yet.
    pub fn is_deciding(&self) -> bool { self.about.as_deref().is_some_and(is_on_its_way) }

    fn episode(&self) -> Option<String> {
        AnimeCounts::shared().number(&self.title.id, self.title.season, self.title.episode).or_else(|| self.title.episode.map(|episode| format!("E{episode}")))
    }

    /// They finished what was there, and more came out since. Which episode is next has to be looked up.
    fn has_only_new(&self) -> bool { self.title.new_episodes > 0 && self.title.progress == 0.0 }

    /// The core puts whoever is about to start the next episode a thousandth of a second into it.
    pub fn has_started(&self) -> bool { self.title.progress > 0.0001 }

    fn minutes_left(&self) -> Option<i64> { self.title.left.filter(|left| *left > 0.0 && *left < 360_000.0).map(|left| ((left / 60.0).round() as i64).max(1)) }

    /// "29 min left"
    pub fn left(&self) -> Option<String> { self.minutes_left().map(|minutes| tr!("%@ left", HomeWords::length(minutes))) }
    /// "29 minutes left", for the screen reader.
    pub fn spoken_left(&self) -> Option<String> { self.minutes_left().map(|minutes| tr!("%@ left", HomeWords::spoken_length(minutes))) }

    fn news(&self) -> Option<String> { (self.title.new_episodes > 0).then(|| tr!("%lld new episodes", count = self.title.new_episodes)) }

    /// Under its name, such as "S1 E2, 29 min left".
    pub fn detail(&self) -> Option<String> {
        if let Some(news) = self.news() { return Some(news) }
        match (self.episode(), self.left()) {
            (Some(episode), Some(left)) => Some(format!("{episode}, {}", left.after_comma())),
            (episode, left) => episode.or(left),
        }
    }

    fn spoken_episode(&self) -> Option<String> {
        let number = self.title.episode?;
        Some(match self.title.season { Some(season) => tr!("season %@ episode %@", season, number), None => tr!("episode %@", number) })
    }

    /// The same in full words, for the screen reader.
    pub fn spoken(&self) -> String {
        let rest = match self.news() {
            Some(news) => news.in_sentence(),
            None => joined([self.spoken_episode(), self.spoken_left().map(|left| left.after_comma())], ", "),
        };
        if rest.is_empty() { self.title.name.clone() } else { format!("{}, {rest}", self.title.name) }
    }

    fn goes_on(&self) -> String { if self.has_started() { tr!("Continue") } else { tr!("Play") } }

    pub fn play_label(&self) -> String { if self.has_only_new() { tr!("Play") } else { joined([Some(self.goes_on()), self.episode()], " ") } }

    /// "Continue season 1 episode 2", for the screen reader.
    pub fn spoken_play(&self) -> String { if self.has_only_new() { self.play_label() } else { joined([Some(self.goes_on()), self.spoken_episode()], " ") } }

    /// What plays.
    pub fn next(&self) -> TitleRef {
        let mut next = TitleRef::from(&self.title);
        next.background = self.about.as_ref().and_then(|about| about.background.clone());
        if self.has_only_new() { next.video = None }
        next
    }

    pub fn film(&self) -> FilmAbout {
        let detail = self.episode().filter(|_| !self.has_only_new())
            .map(|episode| joined([Some(episode), self.video().map(|video| video.title.clone()).filter(|title| !title.is_empty())], ", "));
        let about = self.about.as_ref();
        FilmAbout {
            title: self.title.name.clone(), detail, art: about.and_then(|about| about.background.clone()), poster: self.title.poster.clone(),
            logo: about.and_then(|about| about.logo.clone()), source: None,
        }
    }
}

/// The title at the top of Home.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeFeatured {
    pub title: TitleRef,
    pub about: Option<Arc<About>>,
    /// `None` for one the viewer hasn't started.
    pub kept: Option<HomeKept>,
}

impl HomeFeatured {
    /// Whether there is a wide picture isn't known yet.
    pub fn is_deciding(&self) -> bool { self.about.as_deref().is_none_or(is_on_its_way) }
    pub fn story(&self) -> Option<String> { self.about.as_ref()?.description.as_deref().and_then(HomeWords::story) }
    pub fn facts(&self) -> Vec<String> { self.about.as_ref().map(|about| HomeWords::facts(about)).unwrap_or_default() }
    /// "8.4"
    pub fn imdb(&self) -> Option<String> { Rating::imdb(self.about.as_ref()?.rating.as_deref()).map(|rating| rating.value) }
    pub fn in_library(&self) -> bool { self.about.as_ref().map_or(self.kept.is_some(), |about| about.in_library) }
    pub fn play_label(&self) -> String { self.kept.as_ref().map_or_else(|| tr!("Play"), HomeKept::play_label) }
    pub fn spoken_play(&self) -> String { self.kept.as_ref().map_or_else(|| tr!("Play"), HomeKept::spoken_play) }

    pub fn film(&self) -> FilmAbout {
        if let Some(kept) = &self.kept { return HomeKept { title: kept.title.clone(), about: self.about.clone() }.film() }
        FilmAbout {
            title: self.title.name.clone(), detail: None, art: self.title.background.clone(), poster: self.title.poster.clone(),
            logo: self.about.as_ref().and_then(|about| about.logo.clone()), source: None,
        }
    }
}
