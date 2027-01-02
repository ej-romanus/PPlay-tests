//! When new episodes of the viewer's series come out.

use super::calendar_days::by_month;
use super::{CalendarWords, ComingDays, ComingSoon, MonthOfYear, Weeks};
use crate::core::{CalendarMonth, Core, CoreCommand, LoadState};
use crate::look::{Measures, MeasuresKind};
use pplay_base::{Calendar, Date, InWords, Signal, tr, untracked};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

type Months = FxHashMap<MonthOfYear, Arc<CalendarMonth>>;

/// When new episodes of the viewer's series come out: a week at the top, and what comes from the chosen day on.
pub struct CalendarPage {
    today: Signal<Date>,
    /// The chosen day. The month on screen is the one it is in.
    day: Signal<Date>,
    /// The core has one month open. What it said about the others stays.
    kept: Signal<Months>,
    /// Those it told about since the page came on screen.
    fresh: RefCell<FxHashSet<MonthOfYear>>,
    /// What Home knew already, for as long as the core has no answer.
    remembered: Signal<Months>,
    is_on_screen: Cell<bool>,
}

impl Default for CalendarPage {
    fn default() -> CalendarPage {
        let today = Calendar::viewers().start_of_day(Date::now());
        CalendarPage {
            today: Signal::new(today), day: Signal::new(today), kept: Signal::default(), fresh: RefCell::default(), remembered: Signal::default(), is_on_screen: Cell::new(false),
        }
    }
}

/// What stands on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarShown {
    pub month: MonthOfYear,
    pub found: ComingDays,
    /// Of the core's answer for this month. `None` while there is none.
    pub state: Option<LoadState>,
    /// The month has no episodes.
    pub is_empty: bool,
}

/// In the place of episodes.
#[derive(Clone, Debug, PartialEq)]
pub enum CalendarAnswer {
    /// It is still on its way.
    Blanks,
    Failed { title: String, text: String },
    Nothing { title: String, text: String },
}

impl CalendarShown {
    pub fn name(&self, today: Date, calendar: &Calendar) -> String { CalendarWords::month(self.month, today, calendar).as_heading() }

    pub fn answer(&self, today: Date, calendar: &Calendar, is_offline: bool) -> Option<CalendarAnswer> {
        if !self.is_empty { return None }
        Some(match self.state {
            Some(LoadState::Failed) => CalendarAnswer::Failed {
                title: if is_offline { tr!("You’re offline") } else { tr!("The calendar didn’t load") },
                text: if is_offline { tr!("Connect to the internet, then try again.") } else { tr!("None of your add-ons said when new episodes come out.") },
            },
            Some(LoadState::Ready | LoadState::Empty) => CalendarAnswer::Nothing {
                title: tr!("Nothing new in %@", CalendarWords::month(self.month, today, calendar)),
                text: tr!("New episodes of the series in your library show up here."),
            },
            None | Some(LoadState::Waiting | LoadState::Loading) => CalendarAnswer::Blanks,
        })
    }

    /// "The calendar didn’t load, so this is from earlier."
    pub fn is_from_earlier(&self) -> bool { !self.is_empty && self.state == Some(LoadState::Failed) }
    /// The days and the way to the next month.
    pub fn has_list(&self) -> bool { !self.is_empty || matches!(self.state, Some(LoadState::Ready | LoadState::Empty)) }
    pub fn to_next(&self, today: Date, calendar: &Calendar) -> String { tr!("Go to %@", CalendarWords::month(self.month.moved(1), today, calendar)) }
}

impl CalendarPage {
    /// Seven columns need the room, and text that fits into them.
    pub fn is_wide(measures: &Measures, has_large_text: bool) -> bool { measures.kind() == MeasuresKind::Wide && !has_large_text }
    pub fn limit(is_wide: bool) -> f64 { if is_wide { 1400.0 } else { 960.0 } }

    pub fn today(&self) -> Date { self.today.get() }
    pub fn day(&self) -> Date { self.day.get() }
    pub fn month(&self) -> MonthOfYear { MonthOfYear::of(self.day.get(), &Calendar::viewers()) }

    /// `turn` comes after it where the month is another.
    pub fn choose(&self, day: Date) { self.day.set(day) }
    /// Another week, by an arrow.
    pub fn move_by_weeks(&self, weeks: i64) { self.choose(Calendar::viewers().day(self.day.peek(), 7 * weeks)) }
    pub fn go_to_today(&self) { self.choose(self.today.peek()) }
    pub fn go_to_next_month(&self) { let calendar = Calendar::viewers(); self.choose(untracked(|| self.month()).moved(1).first(&calendar)) }

    /// The chosen week isn't the one it is.
    pub fn is_away(&self) -> bool { !Calendar::viewers().week(self.day.get()).days.contains(&self.today.get()) }

    pub fn shown(&self, core: &Core) -> CalendarShown {
        let calendar = Calendar::viewers();
        let month = MonthOfYear::of(self.day.get(), &calendar);
        let (kept, remembered) = (self.kept.get(), self.remembered.get());
        // One that is still on its way can have episodes already.
        let early = core.calendar.get().filter(|early| !kept.contains_key(&MonthOfYear::from(&**early)));
        let early_month = early.as_ref().map(|early| MonthOfYear::from(&**early));
        let state = kept.get(&month).or(early.as_ref().filter(|_| early_month == Some(month))).map(|answer| answer.state);
        let has_early = early.as_ref().is_some_and(|early| !early.episodes.is_empty());
        let earlier = remembered.iter().filter(|(month, _)| !kept.contains_key(month) && !(has_early && early_month == Some(**month))).map(|(_, answer)| answer);
        let found = ComingDays::new(kept.values().chain(&early).chain(earlier).map(|answer| &**answer), &calendar);
        let is_empty = found.between(month.first(&calendar), month.moved(1).first(&calendar)).is_empty();
        CalendarShown { month, found, state, is_empty }
    }

    // Asking the core

    /// The page comes on screen or goes, or shows another month.
    pub fn turn(&self, is_on_screen: bool, core: &Core) {
        self.is_on_screen.set(is_on_screen);
        if !is_on_screen {
            self.fresh.borrow_mut().clear();
            return core.send(CoreCommand::CloseCalendar {})
        }
        self.look_at_clock();
        if self.kept.peek_with(|kept| kept.is_empty()) {
            self.remembered.set(by_month(ComingSoon::shared().known(&core.saved.peek(), Date::now(), &Calendar::viewers())));
        }
        let month = untracked(|| self.month());
        core.send(month.opens());
        // The core may have this month open already, and then nothing changes.
        if let Some(answer) = core.calendar.peek().filter(|answer| MonthOfYear::from(&**answer) == month) { self.take(answer, core) }
    }

    /// Whenever the core's answer is another.
    pub fn take(&self, answer: Arc<CalendarMonth>, core: &Core) {
        if !matches!(answer.state, LoadState::Ready | LoadState::Empty) { return }
        let (calendar, month, day) = (Calendar::viewers(), MonthOfYear::from(&*answer), self.day.peek());
        let now = MonthOfYear::of(day, &calendar);
        if self.kept.peek_with(|kept| kept.get(&month) != Some(&answer)) { self.kept.update(|kept| kept.insert(month, answer)); }
        self.fresh.borrow_mut().insert(month);
        let is_fresh = |month: MonthOfYear| self.fresh.borrow().contains(&month);
        let this = MonthOfYear::of(self.today.peek(), &calendar);
        if is_fresh(this) && is_fresh(this.moved(1)) {
            let both = self.kept.peek_with(|kept| [this, this.moved(1)].iter().filter_map(|month| kept.get(month)).map(|month| CalendarMonth::clone(month)).collect::<Vec<_>>());
            if both.len() == 2 { ComingSoon::shared().take(both, core.saved.peek()) }
        }
        if !self.is_on_screen.get() || !is_fresh(now) { return }
        // A week can reach into the next month, and so does the list. From the first week a swipe leads into the month before.
        let is_first = calendar.week(now.first(&calendar)).days.contains(&day);
        let beside = [Some(now.moved(1)), is_first.then(|| now.moved(-1))];
        if let Some(next) = beside.into_iter().flatten().find(|month| !is_fresh(*month)) { core.send(next.opens()) }
    }

    /// Also for a page that is pulled down.
    pub fn ask_again(&self, core: &Core) {
        self.fresh.borrow_mut().clear();
        // The core keeps its answers for as long as the calendar is open.
        core.send(CoreCommand::CloseCalendar {});
        core.send(untracked(|| self.month()).opens());
    }

    /// The connection came back.
    pub fn is_online_again(&self, core: &Core) {
        if self.is_on_screen.get() && untracked(|| self.shown(core)).state.is_none_or(|state| state == LoadState::Failed) { self.ask_again(core) }
    }

    /// The app can be open for days. Whoever was at today stays there. When the page comes, and whenever `Today` changes.
    pub fn look_at_clock(&self) { self.look_at(Date::now(), &Calendar::viewers()) }

    pub(super) fn look_at(&self, now: Date, calendar: &Calendar) {
        let (now, today, day) = (calendar.start_of_day(now), self.today.peek(), self.day.peek());
        // In another time zone the same day starts at another moment.
        let same = if day == today { now } else { calendar.start_of_day(day + 12.0 * 3600.0) };
        self.today.set(now);
        self.day.set(same);
    }
}

/// A whole month, with a mark on the days that have episodes.
pub struct MonthPicker;

impl MonthPicker {
    /// No month has more weeks, and the page doesn't jump when one has fewer.
    pub const ROWS: usize = 6;

    /// The day that is chosen with another month. In this month that is today, and in another one its first day.
    pub fn day(month: MonthOfYear, today: Date, calendar: &Calendar) -> Date { if month == MonthOfYear::of(today, calendar) { today } else { month.first(calendar) } }
}
