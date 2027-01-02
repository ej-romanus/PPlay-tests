//! What Play starts on a title's page, and how the episodes follow each other.

use crate::anime::AnimeCounts;
use crate::core::{Details, Episode};
use crate::home::HomeWords;
use crate::player::PlaybackSettings;
use crate::shell::TitleRef;
use pplay_base::{Date, tr};
use std::borrow::Cow;

/// What Play starts on a title's page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NextUp {
    pub id: String,
    pub episode: Option<Episode>,
    /// There is a place saved in it.
    pub is_continued: bool,
    /// Everything that is out was watched, so Play begins with the first one again.
    pub is_again: bool,
}

/// Past this only the credits are left.
const FINISHED: f64 = 0.9;

impl NextUp {
    /// "S1 E2, Night Shift". `None` for a film.
    pub fn label(&self) -> Option<String> { self.episode.as_ref().map(|episode| episode.covered().label()) }

    /// "S1 E2"
    pub fn short(&self) -> Option<String> { self.episode.as_ref().and_then(Episode::number) }

    /// "season 1 episode 2", for the screen reader.
    pub fn spoken(&self) -> Option<String> {
        let episode = self.episode.as_ref()?;
        Some(tr!("season %@ episode %@", episode.season?, episode.episode?))
    }

    fn at(episode: &Episode, is_continued: bool) -> NextUp { NextUp { id: episode.id.clone(), episode: Some(episode.clone()), is_continued, is_again: false } }

    /// `None` for a film without videos. The core finds its sources without one.
    pub fn of(details: &Details) -> Option<NextUp> {
        let progress = details.progress;
        // A film that lists itself as its only video.
        if let [film] = &details.videos[..] && film.number().is_none() {
            let is_last = details.last_video.as_ref() == Some(&film.id);
            return Some(NextUp { id: film.id.clone(), is_continued: is_last && progress > 0.0 && progress < FINISHED, ..NextUp::default() });
        }
        let last = details.last_video.as_ref().and_then(|last| details.videos.iter().find(|episode| episode.id == *last));
        // Without progress it is the one the core moved on to when the episode before it ended.
        // One with a place in it goes on, even if enough of it was seen to count as watched.
        if let Some(last) = last && progress < FINISHED && (progress > 0.0 || !last.watched && !last.upcoming && last.season != Some(0)) {
            return Some(NextUp::at(last, progress > 0.0));
        }

        let in_order = details.in_order();
        let is_next = |episode: &&&Episode| !episode.watched && !episode.upcoming && last.is_none_or(|last| last.id != episode.id);
        let after = last
            .filter(|last| last.season != Some(0))
            .and_then(|last| in_order.iter().position(|episode| episode.id == last.id))
            .map(|place| &in_order[place + 1..]);
        if let Some(next) = after.and_then(|after| after.iter().find(is_next)).or_else(|| in_order.iter().find(is_next)) {
            return Some(NextUp::at(next, false));
        }
        let Some(first) = in_order.iter().find(|episode| !episode.upcoming) else { return in_order.first().map(|first| NextUp::at(first, false)) };
        // Where there are only specials, the one that the core moved on to wasn't seen yet.
        Some(NextUp { is_again: first.watched || progress > 0.0, ..NextUp::at(first, false) })
    }

    /// Where a page shows its series. Mostly that is the one that plays. But whoever has seen everything since where they began waits for the
    /// next one to come out, and doesn't look for the first episode.
    pub fn opens_at<'a>(&'a self, details: &'a Details) -> &'a str {
        if self.is_continued || self.episode.is_none() { return &self.id }
        let in_order = details.in_order();
        let Some(place) = in_order.iter().position(|episode| episode.id == self.id) else { return &self.id };
        let last = details.last_video.as_ref().and_then(|last| in_order.iter().position(|episode| episode.id == *last));
        // Without anything seen it is simply the one that begins the series.
        let Some(from) = last.or(self.is_again.then_some(0)).filter(|from| self.is_again || place < *from) else { return &self.id };
        in_order[from..].iter().find(|episode| episode.upcoming).map_or(&self.id, |episode| &episode.id)
    }
}

impl Details {
    /// The title with the pictures that its own page has.
    pub fn pictured(&self, title: &TitleRef) -> TitleRef {
        let mut title = title.clone();
        title.name = self.name.clone();
        title.poster = self.poster.clone().or(title.poster);
        title.background = self.background.clone().or(title.background);
        title
    }

    /// The episodes as they follow each other. Specials only count when there is nothing else.
    fn in_order(&self) -> Vec<&Episode> {
        let mut usual: Vec<&Episode> = self.videos.iter().filter(|episode| episode.season != Some(0)).collect();
        if usual.is_empty() { usual = self.videos.iter().collect() }
        usual.sort_by_key(|episode| episode.place());
        usual
    }

    /// The one that comes after another, watched or not. `None` after the last one that is out, and after a special.
    pub fn episode_after(&self, video: &str) -> Option<Episode> { self.episodes_after(video, 1).pop() }

    /// Those that come after another one, each after the one before it. Putting a thousand episodes in order takes a moment, so it is only
    /// done once.
    pub fn episodes_after(&self, video: &str, most: usize) -> Vec<Episode> {
        let all = self.in_order();
        let Some(mut at) = all.iter().position(|episode| episode.id == video) else { return Vec::new() };
        let mut list = Vec::new();
        // Without numbers nobody knows what follows what.
        while list.len() < most && at + 1 < all.len() && !all[at + 1].upcoming && all[at].has_number() && all[at + 1].has_number() {
            at += 1;
            list.push(all[at].clone());
        }
        list
    }

    /// Nothing else is known to come after it, not even later.
    pub fn is_last(&self, video: &str) -> bool {
        self.in_order().last().is_some_and(|last| last.id == video && last.has_number() && last.season != Some(0))
    }

    /// The one to start with, if it is out. One without a date may only be announced.
    pub fn opening(&self) -> Option<Episode> {
        let first = *self.in_order().first()?;
        let is_out = first.released.is_some_and(|released| released < Date::now());
        (first.has_number() && first.season != Some(0) && !first.upcoming && is_out).then(|| first.clone())
    }
}

impl Episode {
    fn has_number(&self) -> bool { self.season.is_some() && self.episode.is_some() }

    /// "S1 E2", or "S2 E1 (25)" for anime.
    pub fn number(&self) -> Option<String> { Some(AnimeCounts::named(self.season?, self.episode?, self.overall)) }

    /// "S1 E2, Night Shift"
    pub fn label(&self) -> String {
        match self.number() {
            Some(number) if self.title.is_empty() => number,
            Some(number) => format!("{number}, {}", self.title),
            None => self.title.clone(),
        }
    }

    /// What happens in it, or `None` where the add-on says nothing.
    pub fn story(&self) -> Option<String> { self.overview.as_deref().and_then(HomeWords::story) }

    /// Without its name and picture, for a viewer who hasn't seen it and doesn't want to know.
    pub fn covered(&self) -> Cow<'_, Episode> { self.covered_if(PlaybackSettings::hides_spoilers()) }

    pub fn covered_if(&self, is_covered: bool) -> Cow<'_, Episode> {
        if !is_covered || self.watched || !self.has_number() { return Cow::Borrowed(self) }
        Cow::Owned(Episode { title: String::new(), thumbnail: None, overview: None, ..self.clone() })
    }

    /// Episodes without numbers keep the add-on's order, after the others.
    fn place(&self) -> i64 { self.season.unwrap_or(99_999).saturating_mul(100_000).saturating_add(self.episode.unwrap_or(99_999)) }
}
