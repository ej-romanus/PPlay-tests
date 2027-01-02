//! How the calendar names days, months and episodes.

use super::{ComingGroup, MonthOfYear};
use crate::anime::AnimeCounts;
use crate::core::{Coming, Words};
use crate::player::PlaybackSettings;
use pplay_base::dates::Style;
use pplay_base::{Calendar, Date, InWords, tr};

pub struct CalendarWords;

/// What the screen reader says of a day. What holding it shows with the largest text is the date.
#[derive(Clone, Debug, PartialEq)]
pub struct DayWords { pub name: String, pub value: String, pub date: String }

impl CalendarWords {
    /// "Today", "Tomorrow" or "Sunday 27 December", in the order of the viewer's language.
    pub fn day(day: Date, today: Date, calendar: &Calendar) -> String {
        if day == calendar.day(today, -1) { tr!("Yesterday") }
            else if day == calendar.day(today, 0) { tr!("Today") }
            else if day == calendar.day(today, 1) { tr!("Tomorrow") }
            else { CalendarWords::date(day, calendar) }
    }

    pub fn date(day: Date, calendar: &Calendar) -> String { day.formatted_in(Style::WeekdayAndDay, calendar).as_heading() }

    /// "Fri"
    pub fn weekday(day: Date, calendar: &Calendar) -> String { day.formatted_in(Style::ShortWeekday, calendar) }

    /// "Friday"
    pub fn weekday_name(day: Date, calendar: &Calendar) -> String { day.formatted_in(Style::Weekday, calendar).as_heading() }

    /// Only the number. Japanese would write the word for "day" behind it, for which a week has no room.
    pub fn number(day: Date, calendar: &Calendar) -> String { calendar.day_of_month(day).to_string() }

    /// "December", or "January 2027" in another year than this.
    pub fn month(month: MonthOfYear, today: Date, calendar: &Calendar) -> String {
        month.first(calendar).formatted_in(if month.year == calendar.year(today) { Style::MonthName } else { Style::Month }, calendar)
    }

    /// "S2 E1, Reply"
    pub fn detail(episode: &Coming) -> String {
        let number = AnimeCounts::shared().number(&episode.title, episode.season, episode.episode);
        [number.as_deref(), name(episode)].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    /// "S2 E1 and E2" or "S2, 5 episodes" where more of a series come out on one day.
    pub fn detail_of(group: &ComingGroup) -> String {
        let Some(other) = group.others.first() else { return CalendarWords::detail(&group.first) };
        let first = &group.first;
        let season = first.season.filter(|season| group.others.iter().all(|one| one.season == Some(*season)));
        if group.count() == 2 && season.is_some() && let Some(next) = other.episode
            && let Some(number) = AnimeCounts::shared().number(&first.title, first.season, first.episode) {
            return Words::list(&[number, format!("E{next}")])
        }
        [season.map(|season| format!("S{season}")), Some(CalendarWords::count(group.count()))].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    pub fn spoken_of(group: &ComingGroup) -> String {
        if group.others.is_empty() { CalendarWords::spoken(&group.first) } else { format!("{}, {}", group.first.name, CalendarWords::count(group.count())) }
    }

    /// The same in full words, for the screen reader.
    pub fn spoken(episode: &Coming) -> String {
        let number = episode.season.zip(episode.episode).map(|(season, episode)| tr!("season %@ episode %@", season, episode));
        [Some(episode.name.as_str()), number.as_deref(), name(episode)].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    pub fn count(episodes: usize) -> String { tr!("%lld episodes", count = episodes) }

    pub fn day_words(day: Date, today: Date, episodes: usize, calendar: &Calendar) -> DayWords {
        let date = CalendarWords::date(day, calendar);
        DayWords {
            name: if day == today { tr!("Today, %@", date) } else { date.clone() },
            value: if episodes > 0 { CalendarWords::count(episodes) } else { String::new() },
            date,
        }
    }
}

fn name(episode: &Coming) -> Option<&str> {
    if episode.episode.is_some() && PlaybackSettings::hides_spoilers() { return None }
    let name = episode.episode_name.as_deref()?.trim();
    // The number says as much.
    let is_number = episode.season.and(episode.episode).is_some_and(|number| name.to_lowercase() == format!("episode {number}"));
    (!name.is_empty() && !is_number).then_some(name)
}
