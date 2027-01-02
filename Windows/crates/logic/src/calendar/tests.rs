use super::*;
use crate::core::{CalendarMonth, Coming, LoadState};
use pplay_base::tidy::Today;
use pplay_base::{AppLanguage, Calendar, Date, Settings};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

fn english() { AppLanguage::set_viewer(&["en"], "GB", None) }

/// - `first`: 1 is Sunday, 2 Monday, 7 Saturday.
fn calendar_in(zone: &str, first: i64) -> Calendar { english(); Calendar::new(zone, first) }
fn calendar() -> Calendar { calendar_in("UTC", 2) }

fn moment(text: &str) -> Date { Date::from_iso(text).unwrap() }
fn numbers(week: &Week, calendar: &Calendar) -> Vec<i64> { week.days.iter().map(|day| calendar.day_of_month(*day)).collect() }

fn coming(id: &str, released: &str) -> Coming {
    Coming {
        id: id.into(), title: "kestrel".into(), r#type: "series".into(), name: "Kestrel Station".into(), poster: None, episode_name: Some("Reply".into()), season: Some(2),
        episode: Some(1), released: moment(released),
    }
}

fn episode(id: &str, released: &str, episode: i64) -> Coming { Coming { episode: Some(episode), ..coming(id, released) } }
fn month(year: i64, month: i64, episodes: Vec<Coming>) -> CalendarMonth { CalendarMonth { year, month, state: LoadState::Ready, problem: None, episodes } }
fn december(episodes: Vec<Coming>) -> CalendarMonth { month(2026, 12, episodes) }
fn library(ids: &[&str]) -> Arc<FxHashSet<String>> { Arc::new(ids.iter().map(|id| (*id).to_owned()).collect()) }

// Coming soon

#[test]
fn the_next_days_are_kept_once() {
    let special = Coming { season: Some(0), ..coming("special", "2026-12-29T10:00:00Z") };
    let month = december(vec![coming("late", "2027-01-20T10:00:00Z"), coming("b", "2026-12-30T10:00:00Z"), coming("a", "2026-12-27T08:00:00Z"),
                              coming("gone", "2026-12-26T23:00:00Z"), special]);
    let soon = ComingSoon::soon(&[month.clone(), month], moment("2026-12-27T15:00:00Z"), &calendar());
    assert_eq!(soon.iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
}

#[test]
fn a_week_has_each_series_once() {
    let (calendar, now, kestrel) = (calendar(), moment("2026-12-27T15:00:00Z"), library(&["kestrel"]));
    let episodes = [episode("1", "2026-12-28T10:00:00Z", 3), episode("2", "2026-12-28T11:00:00Z", 4), episode("3", "2026-12-30T10:00:00Z", 5)];
    let week = ComingUp::week(&episodes, &kestrel, now, &calendar);
    assert!(week.len() == 1 && week[0].what() == "2 episodes" && week[0].when(now, &calendar) == "Tomorrow");
    assert!(ComingUp::week(&episodes, &library(&[]), now, &calendar).is_empty());
    // A week later it would be the same weekday again.
    assert!(ComingUp::week(&[coming("4", "2027-01-03T10:00:00Z")], &kestrel, now, &calendar).is_empty());
    let last = &ComingUp::week(&[episode("5", "2027-01-02T10:00:00Z", 6)], &kestrel, now, &calendar)[0];
    assert!(last.when(now, &calendar) == "Saturday" && last.what() == "S2 E6");
    assert_eq!(ComingUp::week(&[coming("6", "2026-12-27T10:00:00Z")], &kestrel, now, &calendar)[0].what(), "Season 2");
}

/// Nobody touches the device at midnight, and the page still has to say something else.
#[test]
fn midnight_makes_another_day() {
    let (calendar, clock, kestrel) = (calendar_in("America/New_York", 2), Rc::new(Cell::new(moment("2027-01-01T04:59:00Z"))), library(&["kestrel"]));
    let (time, zone) = (clock.clone(), calendar.clone());
    let today = Today::new(move || time.get(), move || zone.clone());
    let episodes = [episode("1", "2026-12-31T15:00:00Z", 3), episode("2", "2027-01-01T15:00:00Z", 4)];
    let week = |episodes: &[Coming]| ComingUp::week(episodes, &kestrel, today.start(), &calendar);
    let words = || week(&episodes).iter().map(|one| one.when(today.start(), &calendar)).collect::<Vec<_>>();
    assert_eq!(words(), ["Today"]);
    clock.set(moment("2027-01-01T05:01:00Z"));
    today.look();
    assert!(words() == ["Today"] && week(&episodes)[0].episode.id == "2");
    clock.set(moment("2026-12-31T15:30:00Z"));
    today.look();
    assert_eq!(week(&episodes[1..])[0].when(today.start(), &calendar), "Tomorrow");
}

// Weeks

#[test]
fn a_month_is_whole_weeks_from_the_viewers_first_day() {
    for (first, start, count) in [(2, 30, 5), (1, 29, 5), (7, 28, 5)] {
        let calendar = calendar_in("UTC", first);
        let weeks = calendar.weeks(MonthOfYear::new(2026, 12));
        assert!(numbers(&weeks[0], &calendar)[0] == start && weeks.len() == count);
        assert!(weeks.iter().all(|week| calendar.weekday(week.id()) == first));
        // Every day of the month once.
        assert_eq!(weeks.iter().flat_map(|week| week.days).filter(|day| calendar.month(*day) == 12).count(), 31);
    }
}

#[test]
fn a_month_can_have_four_or_six_weeks() {
    // February 2027 starts on a Monday.
    assert_eq!(calendar_in("UTC", 2).weeks(MonthOfYear::new(2027, 2)).len(), 4);
    assert_eq!(calendar_in("UTC", 1).weeks(MonthOfYear::new(2027, 5)).len(), 6);
}

#[test]
fn the_week_of_christmas() {
    for (first, start) in [(2, 21), (1, 20), (7, 19)] {
        let calendar = calendar_in("UTC", first);
        assert_eq!(numbers(&calendar.week(moment("2026-12-25T10:00:00Z")), &calendar), (start..start + 7).collect::<Vec<_>>());
    }
}

/// In Beirut the clock goes from 0:00 to 1:00, so that day has no midnight.
#[test]
fn a_day_without_midnight_is_there_once() {
    let calendar = calendar_in("Asia/Beirut", 2);
    let days: Vec<Date> = calendar.weeks(MonthOfYear::new(2026, 3)).iter().flat_map(|week| week.days).collect();
    assert!(days.windows(2).all(|two| two[0] < two[1]));
    assert!(days.iter().all(|day| calendar.start_of_day(*day) == *day));
    assert_eq!(days.iter().map(|day| calendar.day_of_month(*day)).collect::<Vec<_>>(), (23..=28).chain(1..=31).chain(1..=5).collect::<Vec<_>>());
}

#[test]
fn months_go_on_into_other_years() {
    assert_eq!(MonthOfYear::new(2026, 12).moved(1), MonthOfYear::new(2027, 1));
    assert_eq!(MonthOfYear::new(2026, 1).moved(-1), MonthOfYear::new(2025, 12));
    assert_eq!(MonthOfYear::new(2026, 5).moved(-17), MonthOfYear::new(2024, 12));
}

#[test]
fn another_week_keeps_the_weekday_within_the_month() {
    let (calendar, month) = (calendar(), MonthOfYear::new(2026, 12));
    let (weeks, friday) = (calendar.weeks(month), calendar.start_of_day(moment("2026-12-25T10:00:00Z")));
    let monday = calendar.day(friday, -4);
    assert_eq!(calendar.day_of_month(calendar.day_like(friday, &weeks[1], month)), 11);
    assert_eq!(calendar.day_like(monday, &weeks[0], month), month.first(&calendar));
    assert_eq!(calendar.day_of_month(calendar.day_like(friday, weeks.last().unwrap(), month)), 31);
}

/// The weeks beside a month's own, which a swipe goes on into.
#[test]
fn the_weeks_go_on_past_the_months_end() {
    for first in 1..=7 {
        let calendar = calendar_in("UTC", first);
        for month in (0..24).map(|months| MonthOfYear::new(2026, 1).moved(months)) {
            let (weeks, own) = (calendar.weeks_around(month), calendar.weeks(month));
            assert_eq!(weeks.len(), own.len() + 2);
            assert!(weeks.windows(2).all(|two| calendar.day(two[0].id(), 7) == two[1].id()));
            assert!(own.iter().all(|week| calendar.month_of(week, month) == month));
            let (before, after) = (weeks.first().unwrap(), weeks.last().unwrap());
            assert!(calendar.month_of(before, month) == month.moved(-1) && calendar.month_of(after, month) == month.moved(1));
            // The other month has that week, so nothing moves when it takes over.
            assert!(calendar.weeks(month.moved(1)).contains(after) && calendar.weeks(month.moved(-1)).contains(before));
            let day = calendar.day_like(month.first(&calendar), after, month.moved(1));
            assert!(MonthOfYear::of(day, &calendar) == month.moved(1) && after.days.contains(&day));
            // So does the pager say it.
            let pager = WeekPager::new(month.first(&calendar), &calendar);
            assert!(pager.place(month.first(&calendar)) == Some(1) && pager.rested(weeks.len() - 1, month.first(&calendar)) == Some(day));
            assert!(pager.swiped(weeks.len() - 1, day).is_none() && pager.rested(1, day).is_none() && pager.swiped(2, month.first(&calendar)).is_some());
        }
    }
}

// Episodes

#[test]
fn a_series_stands_once_on_a_day() {
    Settings::alone();
    english();
    let (one, two, three) = (coming("a", "2026-12-25T10:00:00Z"), episode("b", "2026-12-25T11:00:00Z", 2), episode("c", "2026-12-25T12:00:00Z", 3));
    let other = Coming { title: "moth".into(), episode_name: None, ..coming("x", "2026-12-25T10:30:00Z") };
    assert_eq!(ComingGroup::all(&[one.clone(), other, two.clone()]).iter().map(ComingGroup::count).collect::<Vec<_>>(), [2, 1]);
    let group = |others: &[&Coming]| ComingGroup { first: one.clone(), others: others.iter().map(|one| (*one).clone()).collect() };
    assert_eq!(CalendarWords::detail_of(&group(&[])), "S2 E1, Reply");
    assert_eq!(CalendarWords::detail_of(&group(&[&two])), "S2 E1 and E2");
    assert_eq!(CalendarWords::detail_of(&group(&[&two, &three])), "S2, 3 episodes");
    assert_eq!(CalendarWords::spoken_of(&group(&[&two])), "Kestrel Station, 2 episodes");
}

#[test]
fn the_calendar_opens_with_what_home_knows() {
    let (file, calendar) = (std::env::temp_dir().join(format!("pplay-coming-{}.json", std::process::id())), calendar());
    // The days are as the Swift app writes them, from the beginning of 2001 on: the 31st of December 2026 and the 2nd of January 2027, each at 10.
    let saved = |id: &str, episode: i64, released: f64| {
        format!(r#"{{"id": "{id}", "title": "kestrel", "type": "series", "name": "Kestrel Station", "season": 2, "episode": {episode}, "released": {released}}}"#)
    };
    std::fs::write(&file, format!("[{}, {}]", saved("a", 1, 820_404_000.0), saved("b", 2, 820_576_800.0))).unwrap();
    pplay_base::exec::run_until(async move {
        let (soon, now, kestrel) = (ComingSoon::with(file.clone()), Date::now(), library(&["kestrel"]));
        assert_eq!(soon.episodes()[0].released, moment("2026-12-31T10:00:00Z"));
        let known = soon.known(&kestrel, now, &calendar);
        assert!(known.iter().map(|month| month.month).collect::<FxHashSet<_>>() == [12, 1].into_iter().collect() && known.iter().all(|month| month.state == LoadState::Loading));
        assert_eq!(ComingDays::new(&known, &calendar).days().len(), 2);
        assert!(soon.known(&library(&[]), now, &calendar).is_empty(), "it was taken out of the library");
        let released = calendar.day(now, 2) + 36_000.0;
        let whole = vec![december(vec![Coming { released, ..coming("c", "2026-12-20T10:00:00Z") }])];
        soon.take(whole.clone(), kestrel.clone());
        assert_eq!(soon.known(&kestrel, Date::now(), &calendar), whole);
        assert_ne!(soon.known(&kestrel, Date::now() + 7.0 * 3600.0, &calendar), whole);
        // The next launch has it too.
        soon.flush().await;
        let next = ComingSoon::with(file.clone()).episodes();
        assert!(next.len() == 1 && (next[0].released - released).abs() < 0.001);
        let _ = std::fs::remove_file(file);
    });
}

fn days(zone: &str, months: &[CalendarMonth]) -> Vec<(i64, String)> {
    let calendar = calendar_in(zone, 2);
    ComingDays::new(months, &calendar).days().iter().map(|day| (calendar.day_of_month(day.date), day.episodes.iter().map(|one| one.id.as_str()).collect())).collect()
}

#[test]
fn episodes_stand_on_the_viewers_own_day() {
    let month = [december(vec![coming("a", "2026-12-25T10:30:00Z"), coming("b", "2026-12-25T23:30:00Z")])];
    assert_eq!(days("UTC", &month), [(25, "ab".into())]);
    assert_eq!(days("Pacific/Kiritimati", &month), [(26, "ab".into())]); // 14 hours ahead
    assert_eq!(days("Pacific/Pago_Pago", &month), [(24, "a".into()), (25, "b".into())]); // 11 hours behind
}

#[test]
fn days_that_arent_whole_are_left_out() {
    let (edge, inside) = (coming("e", "2026-12-31T12:00:00Z"), coming("i", "2026-11-30T12:00:00Z"));
    let whole = december(vec![inside, edge.clone()]);
    assert_eq!(days("Pacific/Kiritimati", std::slice::from_ref(&whole)), [(1, "i".into())]);
    // January knows it, too, and has all of that day.
    assert_eq!(days("Pacific/Kiritimati", &[month(2027, 1, vec![edge]), whole]), [(1, "i".into()), (1, "e".into())]);
}

#[test]
fn a_day_keeps_the_order_of_its_episodes() {
    let calendar = calendar();
    let day = calendar.start_of_day(moment("2026-12-25T10:00:00Z"));
    let episodes = vec![coming("b", "2026-12-25T20:00:00Z"), coming("a", "2026-12-25T08:00:00Z"), coming("c", "2026-12-25T20:00:00Z"), coming("d", "2026-12-27T20:00:00Z")];
    let found = ComingDays::new(&[december(episodes)], &calendar);
    assert_eq!(found.on(day).iter().map(|one| one.id.as_str()).collect::<String>(), "abc");
    assert!(found.on(calendar.day(day, 1)).is_empty());
    assert!(found.between(calendar.day(day, 1), calendar.day(day, 2)).is_empty());
    assert_eq!(found.between(day, calendar.day(day, 3)).len(), 2);
}

#[test]
fn the_list_goes_on_from_the_chosen_day() {
    let calendar = calendar();
    let today = calendar.start_of_day(moment("2026-12-08T10:00:00Z"));
    let episodes = vec![coming("a", "2026-12-08T08:00:00Z"), coming("b", "2026-12-10T08:00:00Z"), coming("c", "2026-12-17T08:00:00Z"), coming("d", "2026-12-29T08:00:00Z")];
    let found = ComingDays::new(&[december(episodes)], &calendar);
    let names = |day: Date, is_wide: bool| ComingList::sections(day, today, &found, &calendar, is_wide).into_iter().map(|one| (one.name, one.days.len())).collect::<Vec<_>>();
    assert_eq!(names(today, true), [("Next week".to_owned(), 1), ("Later".to_owned(), 1)]);
    let all = names(calendar.day(today, 1), false);
    assert!(all.len() == 4 && all[0] == ("Tomorrow".to_owned(), 1));
    // Nothing stands there when the month has nothing.
    assert!(ComingList::sections(moment("2026-10-08T00:00:00Z"), today, &found, &calendar, false).is_empty());
}

// Words

#[test]
fn names_of_days_and_months() {
    let calendar = calendar();
    let today = calendar.start_of_day(moment("2026-12-25T10:00:00Z"));
    let name = |days: i64| CalendarWords::day(calendar.day(today, days), today, &calendar);
    assert_eq!([name(-1), name(0), name(1)], ["Yesterday", "Today", "Tomorrow"]);
    assert!(name(2).contains("Sunday") && name(2).contains("27 December"));
    assert_eq!(CalendarWords::month(MonthOfYear::of(today, &calendar), today, &calendar), "December");
    assert_eq!(CalendarWords::month(MonthOfYear::new(2027, 1), today, &calendar), "January 2027");
    assert_eq!(CalendarWords::weekday(today, &calendar), "Fri");
    AppLanguage::set_viewer(&["de"], "DE", None);
    assert_eq!(CalendarWords::month(MonthOfYear::of(today, &calendar), today, &calendar), "Dezember");
    assert!(name(2).contains("Sonntag"));
}

#[test]
fn what_is_under_a_name() {
    Settings::alone();
    english();
    let one = coming("a", "2026-12-25T10:00:00Z");
    assert_eq!(CalendarWords::detail(&one), "S2 E1, Reply");
    assert_eq!(CalendarWords::detail(&Coming { episode_name: Some("Episode 1".into()), ..one.clone() }), "S2 E1");
    assert_eq!(CalendarWords::detail(&Coming { episode_name: None, season: None, episode: None, ..one.clone() }), "");
    assert_eq!(CalendarWords::spoken(&one), "Kestrel Station, season 2 episode 1, Reply");
}

/// The app can be open for days.
#[test]
fn whoever_was_at_today_stays_there() {
    let (calendar, page) = (calendar(), CalendarPage::default());
    let noted = RefCell::new(Vec::new());
    page.look_at(moment("2026-12-25T10:00:00Z"), &calendar);
    page.look_at(moment("2026-12-26T10:00:00Z"), &calendar);
    noted.borrow_mut().push((page.day() == page.today(), calendar.day_of_month(page.today())));
    page.choose(calendar.day(page.today(), -3));
    page.look_at(moment("2026-12-27T10:00:00Z"), &calendar);
    noted.borrow_mut().push((page.day() == page.today(), calendar.day_of_month(page.day())));
    assert_eq!(*noted.borrow(), [(true, 26), (false, 23)]);
}
