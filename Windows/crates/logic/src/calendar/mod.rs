//! What comes out when.

mod calendar_days;
mod calendar_page;
mod calendar_week;
mod calendar_words;
mod coming_list;
mod coming_soon;

pub use calendar_days::{ComingDay, ComingDays, ComingGroup, MonthOfYear, Week, Weeks};
pub use calendar_page::{CalendarAnswer, CalendarPage, CalendarShown, MonthPicker};
pub use calendar_week::{WeekColumns, WeekPager};
pub use calendar_words::{CalendarWords, DayWords};
pub use coming_list::{ComingList, ComingSection};
pub use coming_soon::{ComingSoon, ComingUp};

#[cfg(test)]
mod tests;
