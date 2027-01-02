//! How a title's page puts what is known into words, and its episodes into seasons.

use super::NextUp;
use crate::core::{Details, Episode};
use crate::home::HomeWords;
use pplay_base::dates::Style;
use pplay_base::{Calendar, Date, tr, tr_known};
use rustc_hash::{FxHashMap, FxHashSet};
use std::ops::Range;

/// The episodes that a title's page shows together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Season {
    /// `None` for videos without a season.
    pub number: Option<i64>,
    pub episodes: Vec<Episode>,
}

impl Season {
    pub fn name(&self) -> String {
        match self.number {
            None => tr!("Episodes"),
            Some(0) => tr!("Specials"),
            Some(number) => tr!("Season %@", number),
        }
    }

    pub fn count(&self) -> String { tr!("%lld episodes", count = self.episodes.len() as i64) }

    /// "25 to 47" or "60 overall", for anime that is also counted in one go.
    pub fn range(&self) -> Option<String> {
        let numbers = || self.episodes.iter().filter_map(|episode| episode.overall);
        let (first, last) = (numbers().min()?, numbers().max()?);
        Some(if first == last { tr!("%@ overall", first) } else { tr!("%@ to %@", first, last) })
    }

    /// "Season 2 (25 to 47)"
    pub fn full_name(&self) -> String { self.range().map_or_else(|| self.name(), |range| format!("{} ({range})", self.name())) }

    /// Its name in the menu that has them all.
    /// - `says_watched`: also how far one is in it.
    pub fn menu_name(&self, says_watched: bool) -> String {
        let out = || self.episodes.iter().filter(|episode| !episode.upcoming);
        let (all, seen) = (out().count(), out().filter(|episode| episode.watched).count());
        if !says_watched || seen == 0 { return self.full_name() }
        if seen == all { tr!("%@, watched", self.full_name()) } else { tr!("%@, %@ of %@ watched", self.full_name(), seen, all) }
    }

    /// "47 episodes, 25 to 71", where there is room for both. The menu has the range too, so that goes first where there is little.
    pub fn count_and_range(&self) -> String { match self.range() { Some(range) => format!("{}, {range}", self.count()), None => self.count() } }

    /// Upcoming ones don't count.
    pub fn is_watched(&self) -> bool { Season::are_watched(&self.episodes) }

    pub fn are_watched<'a>(episodes: impl IntoIterator<Item = &'a Episode>) -> bool {
        let mut out = episodes.into_iter().filter(|episode| !episode.upcoming).peekable();
        out.peek().is_some() && out.all(|episode| episode.watched)
    }

    /// So many are shown at once of a season that has many more.
    const PART: usize = 50;

    /// A season of hundreds in parts of fifty. `None` for one that is short enough to scroll through.
    pub fn parts(&self) -> Option<Vec<EpisodePart>> {
        let episodes = &self.episodes;
        if episodes.len() <= Season::PART + 25 { return None }
        Some((0..episodes.len()).step_by(Season::PART).map(|first| {
            let end = (first + Season::PART).min(episodes.len());
            let number = |place: usize| episodes[place].episode.unwrap_or(place as i64 + 1);
            EpisodePart { places: first..end, first: number(first), last: number(end - 1) }
        }).collect())
    }

    /// In order, with the specials after the others.
    pub fn all(videos: &[Episode]) -> Vec<Season> {
        let mut by_season: FxHashMap<Option<i64>, Vec<&Episode>> = FxHashMap::default();
        for video in videos { by_season.entry(video.season).or_default().push(video); }
        let mut seasons: Vec<_> = by_season.into_iter().collect();
        seasons.sort_unstable_by_key(|(number, _)| match number { None => i64::MAX, Some(0) => i64::MAX - 1, Some(number) => *number });
        seasons.into_iter().map(|(number, mut episodes)| {
            // Those without a number stay as the add-on has them.
            episodes.sort_by_key(|episode| episode.episode.unwrap_or(i64::MAX));
            Season { number, episodes: episodes.into_iter().cloned().collect() }
        }).collect()
    }
}

/// Some of a long season's episodes, one after another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpisodePart {
    pub places: Range<usize>,
    /// The numbers of the two at its ends.
    pub first: i64,
    pub last: i64,
}

impl EpisodePart {
    /// Where it begins, which no other part does.
    pub fn id(&self) -> usize { self.places.start }

    pub fn name(&self) -> String { if self.first == self.last { self.first.to_string() } else { tr!("%@ to %@", self.first, self.last) } }

    /// For the screen reader.
    pub fn spoken(&self) -> String { tr!("Episodes %@", self.name()) }

    /// How many before the next one are left out at first, so that nobody has to scroll past a season they have seen. The last one
    /// before it stays, and a few aren't worth a button.
    pub fn hidden(before: Option<usize>) -> usize { before.filter(|place| *place > 3).map_or(0, |place| place - 1) }
}

/// How a title's page puts what is known into words.
pub struct TitleWords;

/// Past this only the credits are left.
const FINISHED: f64 = 0.9;

/// A place is saved in it.
fn is_begun(details: &Details) -> bool { details.progress > 0.0 && details.progress < FINISHED }

fn joined(parts: [Option<String>; 2]) -> String { parts.into_iter().flatten().collect::<Vec<_>>().join(" ") }

impl TitleWords {
    pub fn facts(details: &Details, has_episodes: bool) -> Vec<String> {
        let length = if has_episodes {
            let seasons = details.videos.iter().filter_map(|episode| episode.season).filter(|season| *season != 0).collect::<FxHashSet<_>>().len();
            (seasons > 0).then(|| tr!("%lld seasons", count = seasons as i64))
        } else {
            details.runtime.as_deref().and_then(HomeWords::runtime)
        };
        [details.genres.first().map(|genre| tr_known(genre)), length, TitleWords::episodes(details), details.release.as_deref().and_then(HomeWords::year)
            .map(str::to_owned)]
            .into_iter().flatten().filter(|fact| !fact.is_empty()).collect()
    }

    /// "59 episodes" so far, for anime that is also counted in one go.
    fn episodes(details: &Details) -> Option<String> {
        if details.videos.iter().all(|episode| episode.overall.is_none()) { return None }
        let out = details.videos.iter().filter(|episode| episode.season.unwrap_or(0) > 0 && episode.released.is_some() && !episode.upcoming).count();
        (out > 0).then(|| tr!("%lld episodes", count = out as i64))
    }

    /// "Play", "Continue" or "Continue S1 E2". "Watch again" says by itself that it is from the beginning.
    /// - `is_spoken`: in full words, for the screen reader.
    pub fn play(next: Option<&NextUp>, details: Option<&Details>, is_spoken: bool) -> String {
        if let Some(next) = next && next.is_again { return joined([Some(tr!("Watch again")), if is_spoken { next.spoken() } else { None }]) }
        let has_place = next.map_or_else(|| details.is_some_and(|details| details.videos.is_empty() && is_begun(details)), |next| next.is_continued);
        let episode = next.and_then(|next| if is_spoken { next.spoken().or_else(|| next.short()) } else { next.short() });
        joined([Some(if has_place { tr!("Continue") } else { tr!("Play") }), episode])
    }

    /// The place that is saved in an episode, from 0 to 1.
    pub fn progress(episode: &Episode, details: &Details) -> Option<f64> {
        (details.last_video.as_ref() == Some(&episode.id) && is_begun(details)).then_some(details.progress)
    }

    /// Where Continue goes on, from 0 to 1, and in words: "29 min left in Night Shift". `None` when Play begins something.
    /// - `is_spoken`: in full words, for the screen reader.
    pub fn place(next: Option<&NextUp>, details: Option<&Details>, is_spoken: bool) -> Option<(f64, String)> {
        let details = details.filter(|details| is_begun(details))?;
        if !next.map_or(details.videos.is_empty(), |next| next.is_continued) { return None }
        let covered = next.and_then(|next| next.episode.as_ref()).map(Episode::covered);
        let episode = covered.as_ref().map_or("", |episode| episode.title.trim());
        let words = match TitleWords::left(details, is_spoken) {
            None => episode.to_owned(),
            Some(left) if episode.is_empty() => left,
            Some(left) => tr!("%@ in %@", left, episode),
        };
        Some((details.progress, words))
    }

    /// How many seconds of a film are left, all of them if it isn't begun. `None` when nobody says how long it is, or it isn't out yet.
    pub fn rest(details: &Details) -> Option<f64> {
        if details.released.is_some_and(|released| released - Date::now() > 0.0) { return None }
        if is_begun(details) && let Some(left) = details.left { return (left > 0.0).then_some(left) }
        details.runtime.as_deref().and_then(HomeWords::minutes).filter(|minutes| *minutes < 1000).map(|minutes| minutes as f64 * 60.0)
    }

    fn left(details: &Details, is_spoken: bool) -> Option<String> {
        let minutes = ((details.left? / 60.0).round() as i64).max(1);
        Some(tr!("%@ left", if is_spoken { HomeWords::spoken_length(minutes) } else { HomeWords::length(minutes) }))
    }

    pub fn name(episode: &Episode) -> String {
        let title = episode.title.trim();
        match episode.episode {
            None if title.is_empty() => tr!("Episode"),
            None => title.to_owned(),
            Some(number) if title.is_empty() || title.to_lowercase() == format!("episode {number}") => tr!("Episode %@", number),
            Some(number) => format!("{number}. {title}"),
        }
    }

    /// "Season finale", for the last episode of a season that is surely over: a later one has begun, or the series has ended. One that
    /// only pauses looks the same otherwise.
    pub fn finale(episode: &Episode, details: &Details) -> Option<String> {
        let (season, number) = (episode.season.filter(|season| *season > 0)?, episode.episode?);
        let (mut count, mut last) = (0, number);
        for one in details.videos.iter().filter(|one| one.season == Some(season)) {
            if one.upcoming && one.id != episode.id { return None }
            if let Some(number) = one.episode { (count, last) = (count + 1, last.max(number)); }
        }
        if count < 4 || last != number { return None }
        let years: Vec<&str> = details.release.iter().flat_map(|release| release.split(['-', '–', '—'])).filter(|year| !year.is_empty()).map(str::trim)
            .collect();
        let has_ended = years.len() == 2 && years.iter().all(|year| year.chars().count() == 4 && year.chars().all(char::is_numeric));
        (has_ended || details.videos.iter().any(|one| one.season.unwrap_or(0) > season && !one.upcoming)).then(|| tr!("Season finale"))
    }

    /// What is under an episode's name.
    pub fn note(episode: &Episode, details: &Details, now: Date, is_spoken: bool) -> Option<String> {
        if TitleWords::progress(episode, details).is_some() { return Some(TitleWords::left(details, is_spoken).unwrap_or_else(|| tr!("Not finished"))) }
        if episode.watched { return Some(tr!("Watched"; "single")) }
        let Some(released) = episode.released else { return if episode.upcoming { Some(tr!("Not out yet")) } else { TitleWords::finale(episode, details) } };
        if episode.upcoming { return Some(tr!("Out on %@", TitleWords::day(released, now, &Calendar::viewers()))) }
        let day = released.formatted(Style::Short);
        Some(match TitleWords::finale(episode, details) { Some(finale) => format!("{finale}, {day}"), None => day })
    }

    /// "New episode tomorrow", or "Season 3 begins on March 2". `None` when nobody knows of one with a date.
    pub fn next_episode<'a>(episodes: impl IntoIterator<Item = &'a Episode>, now: Date, calendar: &Calendar) -> Option<String> {
        let known = episodes.into_iter().filter(|episode| episode.upcoming && episode.season != Some(0)).filter_map(|episode| Some((episode, episode.released?)));
        let (next, day) = known.filter(|(_, day)| *day - now > 0.0).min_by(|(_, one), (_, other)| (*one - *other).total_cmp(&0.0))?;
        let when = TitleWords::when(day, now, calendar);
        if next.episode == Some(1) && let Some(season) = next.season && season > 1 { return Some(tr!("Season %@ begins %@", season, when)) }
        Some(tr!("New episode %@", when))
    }

    /// "Comes out on March 14" for a film that nobody can have yet.
    pub fn coming(released: Option<Date>, now: Date, calendar: &Calendar) -> Option<String> {
        let released = released.filter(|released| *released - now > 0.0)?;
        Some(tr!("Comes out %@", TitleWords::when(released, now, calendar)))
    }

    /// The same for now and here.
    pub fn coming_now(released: Option<Date>) -> Option<String> { released.and_then(|_| TitleWords::coming(released, Date::now(), &Calendar::viewers())) }

    /// The same for a series, for whoever has seen all of it that is out and waits.
    /// - `is_up_to_date`: there is nothing to watch before that one.
    pub fn series_goes_on(episodes: &[Episode], is_up_to_date: bool) -> Option<String> {
        let coming = TitleWords::next_episode(episodes, Date::now(), &Calendar::viewers())?;
        Some(if is_up_to_date { tr!("You’re up to date.") + " " + &coming } else { coming })
    }

    fn when(day: Date, now: Date, calendar: &Calendar) -> String {
        match calendar.days(calendar.start_of_day(now), calendar.start_of_day(day)) {
            0 => tr!("today"),
            1 => tr!("tomorrow"),
            _ => tr!("on %@", TitleWords::day(day, now, calendar)),
        }
    }

    /// A day, with its year only where one could take it for another year's. In December "5 January" is next week.
    fn day(day: Date, now: Date, calendar: &Calendar) -> String {
        let is_clear = calendar.is_same_year(day, now) || calendar.days(now, day).abs() < 180;
        day.formatted_in(if is_clear { Style::Day } else { Style::DayAndYear }, calendar)
    }

    pub fn addons(count: usize) -> String { tr!("%lld add-ons", count = count as i64) }
}
