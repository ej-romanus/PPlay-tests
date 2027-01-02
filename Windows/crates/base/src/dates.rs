//! Dates, numbers, lists and names as they are written in the viewer's language where the viewer is: British "1 January" and "$2.9bn" against American
//! "January 1" and "$2.9B". What `.formatted(…)`, `Calendar` and `Locale` are in the Swift app.
//!
//! The patterns and names come from ICU, which is what Foundation asks too, for each of PPlay's languages in every region there is. `scripts/formats.mjs`
//! writes them down in `data/formats`, and only those of the viewer's language are ever read. What counts from there on, such as how a
//! number is rounded, is done here as Foundation does it.

use std::fmt::Write;
use std::ops::{Add, AddAssign, Sub, SubAssign};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::civil;
use jiff::tz::{Offset, TimeZone};
use jiff::{Span, Timestamp};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::words::{AppLanguage, Language, Viewer};

/// A moment, in seconds since the year 2001 began in Greenwich, as in Swift. That is also how it is written in JSON.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Date(f64);

/// From 1970 to 2001.
const BETWEEN: f64 = 978_307_200.0;

impl Date {
    pub const DISTANT_PAST: Date = Date(-63_114_076_800.0);
    pub const DISTANT_FUTURE: Date = Date(63_113_904_000.0);

    /// A test that turns the clock turns this too.
    pub fn now() -> Date {
        let ahead = crate::clock::now().saturating_duration_since(std::time::Instant::now());
        let now = Date::from(SystemTime::now());
        if ahead.is_zero() { now } else { now + ahead.as_secs_f64() }
    }

    pub const fn from_2001(seconds: f64) -> Date { Date(seconds) }
    pub const fn from_1970(seconds: f64) -> Date { Date(seconds - BETWEEN) }
    pub const fn since_2001(self) -> f64 { self.0 }
    pub const fn since_1970(self) -> f64 { self.0 + BETWEEN }
    /// Below zero for what is still to come.
    pub fn age(self) -> f64 { Date::now() - self }

    /// "2027-01-01T20:30:00Z", also with parts of seconds or another place's time. A day alone is its beginning in Greenwich.
    pub fn from_iso(text: &str) -> Option<Date> {
        let text = text.trim();
        if let Ok(time) = text.parse::<Timestamp>() { return Some(Date::from(time)) }
        if text.contains('T') {
            // Without a place it is Greenwich's.
            let time: civil::DateTime = text.parse().ok()?;
            return TimeZone::UTC.to_timestamp(time).ok().map(Date::from);
        }
        let day: civil::Date = text.parse().ok()?;
        TimeZone::UTC.to_timestamp(day.at(0, 0, 0, 0)).ok().map(Date::from)
    }

    /// "2027-01-01T20:30:00Z"
    pub fn iso(self) -> String {
        let time = civil_in(self, &TimeZone::UTC);
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", time.year(), time.month(), time.day(), time.hour(), time.minute(), time.second())
    }

    /// "2027-01-01", the day in Greenwich: Swift's `.iso8601.year().month().day()`.
    pub fn iso_day(self) -> String { iso_day(civil_in(self, &TimeZone::UTC)) }

    /// The same where the calendar is.
    pub fn iso_day_in(self, calendar: &Calendar) -> String { iso_day(civil_in(self, &calendar.zone)) }

    /// In the viewer's language, region and time zone.
    pub fn formatted(self, style: Style) -> String { self.formatted_in(style, &Calendar::viewers()) }

    pub fn formatted_in(self, style: Style, calendar: &Calendar) -> String { Formats::current().date(civil_in(self, &calendar.zone), style) }

    fn timestamp(self) -> Timestamp {
        // Both ends are within what the calendar knows.
        let seconds = self.since_1970().clamp(Date::DISTANT_PAST.since_1970(), 253_402_207_199.0);
        let whole = seconds.floor();
        Timestamp::new(whole as i64, ((seconds - whole) * 1e9) as i32).unwrap_or(Timestamp::UNIX_EPOCH)
    }
}

impl From<Timestamp> for Date { fn from(time: Timestamp) -> Date { Date(time.as_second() as f64 - BETWEEN + time.subsec_nanosecond() as f64 / 1e9) } }

impl From<SystemTime> for Date {
    fn from(time: SystemTime) -> Date {
        // Less is lost when the whole seconds go first.
        let of = |time: Duration| (time.as_secs() as f64, time.subsec_nanos() as f64 / 1e9);
        match time.duration_since(UNIX_EPOCH) {
            Ok(after) => {
                let (whole, rest) = of(after);
                Date(whole - BETWEEN + rest)
            }
            Err(before) => Date(-before.duration().as_secs_f64() - BETWEEN),
        }
    }
}

impl Add<f64> for Date { type Output = Date; fn add(self, seconds: f64) -> Date { Date(self.0 + seconds) } }
impl Sub<f64> for Date { type Output = Date; fn sub(self, seconds: f64) -> Date { Date(self.0 - seconds) } }
impl Sub for Date { type Output = f64; fn sub(self, other: Date) -> f64 { self.0 - other.0 } }
impl AddAssign<f64> for Date { fn add_assign(&mut self, seconds: f64) { self.0 += seconds } }
impl SubAssign<f64> for Date { fn sub_assign(&mut self, seconds: f64) { self.0 -= seconds } }
impl Serialize for Date { fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> { to.serialize_f64(self.0) } }
impl<'de> Deserialize<'de> for Date { fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> { f64::deserialize(from).map(Date) } }

fn civil_in(date: Date, zone: &TimeZone) -> civil::DateTime { zone.to_datetime(date.timestamp()) }
fn iso_day(time: civil::DateTime) -> String { format!("{:04}-{:02}-{:02}", time.year(), time.month(), time.day()) }

/// The ways in which the app writes dates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// "1 January", `.dateTime.day().month(.wide)`
    Day,
    /// "1 January 2027", the same with `.year()`, and `date: .long`
    DayAndYear,
    /// "1 Jan 2027", `date: .abbreviated`
    Short,
    /// "Friday, 1 January", `.weekday(.wide).day().month(.wide)`
    WeekdayAndDay,
    /// "January 2027", `.month(.wide).year()`
    Month,
    /// "January", on its own
    MonthName,
    /// "Friday", `.weekday(.wide)`
    Weekday,
    /// "Fri", `.weekday(.abbreviated)`
    ShortWeekday,
    /// "21:30" or "9:30 PM", `time: .shortened`
    Time,
}

/// Year, month and so on of a moment, where the calendar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Parts { pub year: i64, pub month: i64, pub day: i64, pub hour: i64, pub minute: i64, pub second: i64 }

/// The Gregorian calendar in one time zone, with the week of one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Calendar {
    zone: TimeZone,
    /// 1 is Sunday and 2 is Monday.
    pub first_weekday: i64,
}

impl Calendar {
    /// The viewer's own week and time zone.
    pub fn viewers() -> Calendar { Calendar { zone: TimeZone::system(), first_weekday: Formats::current().first_weekday } }

    /// - `zone`: such as "Europe/Berlin". One that nobody knows is Greenwich.
    /// - `first_weekday`: 1 for Sunday, 2 for Monday.
    pub fn new(zone: &str, first_weekday: i64) -> Calendar { Calendar { zone: TimeZone::get(zone).unwrap_or(TimeZone::UTC), first_weekday } }

    /// So many seconds ahead of Greenwich all year.
    pub fn with_offset(seconds: i32, first_weekday: i64) -> Calendar {
        Calendar { zone: Offset::from_seconds(seconds).map_or(TimeZone::UTC, TimeZone::fixed), first_weekday }
    }

    pub fn parts(&self, date: Date) -> Parts {
        let time = civil_in(date, &self.zone);
        Parts {
            year: time.year().into(),
            month: time.month().into(),
            day: time.day().into(),
            hour: time.hour().into(),
            minute: time.minute().into(),
            second: time.second().into(),
        }
    }

    pub fn year(&self, date: Date) -> i64 { self.parts(date).year }
    pub fn month(&self, date: Date) -> i64 { self.parts(date).month }
    pub fn day_of_month(&self, date: Date) -> i64 { self.parts(date).day }
    pub fn hour(&self, date: Date) -> i64 { self.parts(date).hour }
    pub fn minute(&self, date: Date) -> i64 { self.parts(date).minute }
    pub fn second(&self, date: Date) -> i64 { self.parts(date).second }
    /// 1 is Sunday.
    pub fn weekday(&self, date: Date) -> i64 { civil_in(date, &self.zone).weekday().to_sunday_one_offset().into() }

    /// `None` for what no calendar has, such as the 32nd. Where the clock leaves an hour out, one in it is as much later.
    pub fn date(&self, year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> Option<Date> {
        let time = civil::DateTime::new(
            year.try_into().ok()?,
            month.try_into().ok()?,
            day.try_into().ok()?,
            hour.try_into().ok()?,
            minute.try_into().ok()?,
            second.try_into().ok()?,
            0,
        )
        .ok()?;
        self.at(time)
    }

    fn at(&self, time: civil::DateTime) -> Option<Date> { self.zone.to_ambiguous_timestamp(time).compatible().ok().map(Date::from) }

    /// Its first moment, which isn't midnight in some places when the clock changes.
    pub fn start_of_day(&self, date: Date) -> Date { self.at(civil_in(date, &self.zone).start_of_day()).unwrap_or(date) }

    /// The start of the day so many days later, whatever the clock does in between.
    pub fn day(&self, date: Date, days: i64) -> Date { self.at(moved(civil_in(date, &self.zone).start_of_day(), Span::new().try_days(days))).unwrap_or(date) }

    /// The same time of day so many days later.
    pub fn plus_days(&self, date: Date, days: i64) -> Date { self.at(moved(civil_in(date, &self.zone), Span::new().try_days(days))).unwrap_or(date) }

    /// The same day so many months later, or the month's last.
    pub fn plus_months(&self, date: Date, months: i64) -> Date { self.at(moved(civil_in(date, &self.zone), Span::new().try_months(months))).unwrap_or(date) }

    /// Whole days from one moment to the other, by the calendar: `dateComponents([.day], from:to:)`.
    pub fn days(&self, from: Date, to: Date) -> i64 {
        let (from, to) = (civil_in(from, &self.zone), civil_in(to, &self.zone));
        let days: i64 = from.date().duration_until(to.date()).as_hours() / 24;
        if days > 0 && to.time() < from.time() { days - 1 } else if days < 0 && to.time() > from.time() { days + 1 } else { days }
    }

    pub fn is_same_day(&self, one: Date, other: Date) -> bool { civil_in(one, &self.zone).date() == civil_in(other, &self.zone).date() }
    pub fn is_same_year(&self, one: Date, other: Date) -> bool { self.year(one) == self.year(other) }
}

fn moved(time: civil::DateTime, by: Result<Span, jiff::Error>) -> civil::DateTime { by.and_then(|span| time.checked_add(span)).unwrap_or(time) }

// How things are written.

static TABLES: [&str; 11] = [
    include_str!("../data/formats/en.txt"),
    include_str!("../data/formats/es.txt"),
    include_str!("../data/formats/pt-BR.txt"),
    include_str!("../data/formats/fr.txt"),
    include_str!("../data/formats/de.txt"),
    include_str!("../data/formats/it.txt"),
    include_str!("../data/formats/ru.txt"),
    include_str!("../data/formats/tr.txt"),
    include_str!("../data/formats/ja.txt"),
    include_str!("../data/formats/ko.txt"),
    include_str!("../data/formats/zh-Hans.txt"),
];

/// What is for texts with a tab between each two. Read where they lie.
#[derive(Clone, Copy, Default)]
struct Tabs(&'static str);
impl Tabs { fn at(self, place: usize) -> &'static str { self.0.split('\t').nth(place).unwrap_or_default() } }

/// A pattern of a date, with the names of months that go with it: "{d} {m}".
#[derive(Clone, Copy)]
struct Dated { pattern: &'static str, months: Tabs }

struct Numbers { decimal: &'static str, group: &'static str, first_group: usize, next_groups: usize, least: usize, minus: &'static str }

/// How everything is written in one language in one region.
pub(crate) struct Formats {
    language: Language,
    day: Dated,
    day_and_year: Dated,
    short: Dated,
    weekday_and_day: Dated,
    weekdays_in_dates: Tabs,
    month: Dated,
    months: Tabs,
    weekdays: Tabs,
    short_weekdays: Tabs,
    time: &'static str,
    halves: Tabs,
    pub first_weekday: i64,
    numbers: Numbers, percent: &'static str, compact: Tabs,
    and: Tabs, units: Tabs,
    /// Hours, minutes, seconds, and bytes.
    counted: [Tabs; 4], sizes: Tabs,
    /// From seconds to years.
    relative: [Tabs; 7],
    named: &'static str,
}

impl Formats {
    fn current() -> &'static Formats {
        let viewer = Viewer::current();
        viewer.formats.get_or_init(|| Formats::of(viewer.language, &viewer.region, viewer.uses_24_hours))
    }

    fn of(language: Language, region: &str, uses_24_hours: Option<bool>) -> Formats {
        // First which regions go together, then a line of places for each such group, an empty one, and the texts at those places.
        let (head, texts) = TABLES[language as usize].split_once("\n\n").unwrap_or_default();
        let mut lines = head.lines();
        let group =
            lines.next().unwrap_or_default().split('|').position(|regions| !region.is_empty() && regions.split(' ').any(|one| one == region)).unwrap_or(0);
        let texts: Vec<&'static str> = texts.split('\n').collect();
        let mut fields = lines
            .nth(group)
            .unwrap_or_default()
            .split(' ')
            .map(|place| place.parse().ok().and_then(|place: usize| texts.get(place).copied()).unwrap_or_default());
        let mut next = || fields.next().unwrap_or_default();
        let (day, day_and_year, short, weekday_and_day) = (
            Dated { pattern: next(), months: Tabs(next()) },
            Dated { pattern: next(), months: Tabs(next()) },
            Dated { pattern: next(), months: Tabs(next()) },
            Dated { pattern: next(), months: Tabs(next()) },
        );
        let (weekdays_in_dates, month, months, weekdays, short_weekdays) =
            (Tabs(next()), Dated { pattern: next(), months: Tabs(next()) }, Tabs(next()), Tabs(next()), Tabs(next()));
        let (to_12, halves, to_24, usual) = (next(), Tabs(next()), next(), next());
        let time = if uses_24_hours.unwrap_or(usual == "24") { to_24 } else { to_12 };
        let first_weekday = next().parse().unwrap_or(2);
        let numbers = Tabs(next());
        let number = |place| numbers.at(place).parse().unwrap_or(3);
        let numbers =
            Numbers { decimal: numbers.at(0), group: numbers.at(1), first_group: number(2), next_groups: number(3), least: number(4), minus: numbers.at(5) };
        Formats {
            language,
            day,
            day_and_year,
            short,
            weekday_and_day,
            weekdays_in_dates,
            month,
            months,
            weekdays,
            short_weekdays,
            time,
            halves,
            first_weekday,
            numbers,
            percent: next(),
            compact: Tabs(next()),
            and: Tabs(next()),
            units: Tabs(next()),
            counted: [Tabs(next()), Tabs(next()), Tabs(next()), Tabs(next())],
            sizes: Tabs(next()),
            relative: std::array::from_fn(|_| Tabs(next())),
            named: next(),
        }
    }

    fn date(&self, time: civil::DateTime, style: Style) -> String {
        let month = time.month() as usize - 1;
        let weekday = time.weekday().to_sunday_zero_offset() as usize;
        let dated = match style {
            Style::Day => self.day,
            Style::DayAndYear => self.day_and_year,
            Style::Short => self.short,
            Style::WeekdayAndDay => self.weekday_and_day,
            Style::Month => self.month,
            Style::MonthName => return self.months.at(month).to_owned(),
            Style::Weekday => return self.weekdays.at(weekday).to_owned(),
            Style::ShortWeekday => return self.short_weekdays.at(weekday).to_owned(),
            Style::Time => Dated { pattern: self.time, months: self.months },
        };
        filled(dated.pattern, 24, |name, text| {
            let _ = match name {
                "d" => write!(text, "{}", time.day()),
                "dd" => write!(text, "{:02}", time.day()),
                "y" => write!(text, "{}", time.year()),
                "m" => write!(text, "{}", dated.months.at(month)),
                "n" => write!(text, "{}", month + 1),
                "w" => write!(text, "{}", self.weekdays_in_dates.at(weekday)),
                "a" => write!(text, "{}", self.halves.at(usize::from(time.hour() >= 12))),
                "H" => write!(text, "{}", time.hour()),
                "HH" => write!(text, "{:02}", time.hour()),
                "h" => write!(text, "{}", (time.hour() + 11) % 12 + 1),
                "hh" => write!(text, "{:02}", (time.hour() + 11) % 12 + 1),
                "k" => write!(text, "{}", time.hour() % 12),
                "mm" if style == Style::Time => write!(text, "{:02}", time.minute()),
                "mm" => write!(text, "{:02}", month + 1),
                _ => Ok(()),
            };
        })
    }

    /// Writes a number that is there in digits as the viewer does.
    fn number(&self, digits: &str, text: &mut String) { self.grouped(digits, self.numbers.least, text) }

    /// - `least`: how many digits must stand before the first group, or there are no groups.
    fn grouped(&self, digits: &str, least: usize, text: &mut String) {
        let (is_below, digits) = match digits.strip_prefix('-') { Some(rest) => (true, rest), None => (false, digits) };
        if is_below { text.push_str(self.numbers.minus) }
        let (whole, part) = digits.split_once('.').map_or((digits, None), |(whole, part)| (whole, Some(part)));
        let groups = whole.len() >= self.numbers.first_group + least && whole.as_bytes()[0].is_ascii_digit();
        for (place, digit) in whole.char_indices() {
            let left = whole.len() - place;
            if groups && place > 0 && left >= self.numbers.first_group && (left - self.numbers.first_group).is_multiple_of(self.numbers.next_groups) {
                text.push_str(self.numbers.group)
            }
            text.push(digit);
        }
        if let Some(part) = part { text.push_str(self.numbers.decimal); text.push_str(part) }
    }

    fn around(&self, pattern: &str, digits: &str) -> String { filled(pattern, digits.len() + 4, |_, text| self.number(digits, text)) }

    /// - `forms`: a pattern each for one, few, many and all others. An empty one is as the last.
    fn counted(&self, forms: [&'static str; 4], number: i64) -> String {
        let form = match self.language {
            Language::Japanese | Language::Korean | Language::Chinese | Language::Turkish => 3,
            Language::Russian => match self.language.form(number) { Some("one") => 0, Some(_) => 1, None => 2 },
            language => if language.form(number).is_some() { 0 } else { 3 },
        };
        let pattern = if forms[form].is_empty() { forms[3] } else { forms[form] };
        self.around(pattern, &number.to_string())
    }

    fn listed(&self, parts: Tabs, items: &[impl AsRef<str>]) -> String {
        let mut text = String::with_capacity(items.iter().map(|item| item.as_ref().len() + 5).sum());
        for (place, item) in items.iter().enumerate() {
            let item = item.as_ref();
            if place > 0 {
                let between = match (place, items.len()) { (_, 2) => 0, (place, count) if place == count - 1 => 3, (1, _) => 1, _ => 2 };
                let between = parts.at(between);
                // "Padres e hijos": in Spanish one doesn't say the same sound twice.
                if self.language == Language::Spanish && between == " y " && begins_with_i(item) { text.push_str(" e ") } else { text.push_str(between) }
            }
            text.push_str(item);
        }
        text
    }
}

/// As ICU hears it: "hielo" and "hiato" begin with another sound.
fn begins_with_i(word: &str) -> bool {
    let mut letters = word.chars().map(|letter| letter.to_ascii_lowercase());
    match letters.next() { Some('i') => true, Some('h') => letters.next() == Some('i') && !matches!(letters.next(), Some('a' | 'e')), _ => false }
}

fn filled(pattern: &str, more: usize, mut put: impl FnMut(&str, &mut String)) -> String {
    let (mut text, mut rest) = (String::with_capacity(pattern.len() + more), pattern);
    while let Some((before, after)) = rest.split_once('{') {
        text.push_str(before);
        let (name, after) = after.split_once('}').unwrap_or((after, ""));
        put(name, &mut text);
        rest = after;
    }
    text.push_str(rest);
    text
}

/// A number of any kind.
pub trait Number { fn digits(&self) -> String; }
macro_rules! whole_numbers { ($($kind:ty)*) => { $(impl Number for $kind { fn digits(&self) -> String { self.to_string() } })* } }
whole_numbers!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);
impl Number for f64 { fn digits(&self) -> String { rounded(&self.to_string(), 0, 6) } }
impl Number for f32 { fn digits(&self) -> String { rounded(&self.to_string(), 0, 6) } }

/// "1,234" or "1.5": `.formatted()`.
pub fn number(value: impl Number) -> String {
    let digits = value.digits();
    let mut text = String::with_capacity(digits.len() + 4);
    Formats::current().number(&digits, &mut text);
    text
}

/// With at least and at most so many digits behind the point: `.number.precision(.fractionLength(least...most))`.
pub fn decimals(value: f64, least: usize, most: usize) -> String {
    let digits = rounded(&value.to_string(), least, most);
    let mut text = String::with_capacity(digits.len() + 4);
    Formats::current().number(&digits, &mut text);
    text
}

/// With so many digits behind the point, and a plus before what is above zero: `.sign(strategy: .always(includingZero: false))`.
pub fn signed(value: f64, digits: usize) -> String {
    let digits = rounded(&value.to_string(), digits, digits);
    let mut text = String::with_capacity(digits.len() + 4);
    let is_zero = digits.bytes().all(|byte| matches!(byte, b'0' | b'.' | b'-'));
    if !is_zero && value > 0.0 { text.push('+') }
    Formats::current().number(if is_zero { digits.trim_start_matches('-') } else { &digits }, &mut text);
    text
}

/// 0.5 is "50%": `.percent.precision(.fractionLength(0))`.
pub fn percent(part: f64) -> String { let formats = Formats::current(); formats.around(formats.percent, &rounded(&shifted(&part.to_string(), 2), 0, 0)) }

/// "2.9bn", with one digit behind the point at most: `.notation(.compactName).precision(.fractionLength(0...1))`.
pub fn compact(value: f64) -> String {
    let (formats, digits) = (Formats::current(), value.to_string());
    let of = |digits: &str| {
        let whole = digits.trim_start_matches('-').split('.').next().unwrap_or_default();
        let power = whole.len();
        // How many digits go, and what stands for them.
        let (gone, pattern) = if power < 4 { (0, "{0}") } else {
            let said = formats.compact.at((power - 4).min(11));
            said.split_once(':').map_or((0, "{0}"), |(gone, pattern)| (gone.parse().unwrap_or(0), pattern))
        };
        (gone, pattern, rounded(&shifted(digits, -gone), 0, 1))
    };
    let (gone, pattern, short) = of(&digits);
    // 999,960 isn't "1000K".
    let whole = shifted(&short, gone);
    let (_, pattern, short) = if whole.split('.').next().map(str::len) > digits.split('.').next().map(str::len) { of(&whole) } else { (gone, pattern, short) };
    // With a word behind them four digits need no group: "1000T".
    filled(pattern, short.len() + 8, |_, text| formats.grouped(&short, formats.numbers.least.max(2), text))
}

/// "$2.9bn"
pub fn money(dollars: f64) -> String { crate::tr!("$%@", compact(dollars)) }

/// "1.5 GB", and "Zero kB" for nothing: `.byteCount(style: .file)`.
pub fn bytes(count: i64) -> String {
    if count != 0 { return bytes_in_digits(count) }
    let (formats, text) = (Formats::current(), |zero: &str| zero.to_owned());
    let zero = match formats.language {
        Language::English | Language::Italian | Language::Portuguese => text("Zero"),
        Language::French => text("Zéro"),
        _ => text("0"),
    };
    formats.sizes.at(0).replace("{0}", &zero)
}

/// The same with "0 bytes" for nothing: `spellsOutZero: false`.
pub fn bytes_in_digits(count: i64) -> String {
    let (formats, size) = (Formats::current(), count.unsigned_abs());
    // Where the number would be rounded up to a thousand, the next one begins.
    let (unit, digits) = match size {
        0..=998 => return formats.counted([0, 1, 2, 3].map(|form| formats.counted[3].at(form)), count),
        999..=999_498 => (1, 0),
        999_499..=999_949_998 => (2, 1),
        999_949_999..=999_994_999_998 => (3, 2),
        999_994_999_999..=999_994_999_999_998 => (4, 2),
        _ => (5, 2),
    };
    let value = count as f64 / 1000f64.powi(unit);
    formats.around(formats.sizes.at(unit as usize - 1), &rounded(&value.to_string(), 0, digits))
}

/// "1 hour, 2 minutes, 3 seconds", and "0 seconds" for nothing: `.units(allowed: [.hours, .minutes, .seconds], width: .wide)`. Parts of seconds don't count.
pub fn duration(seconds: f64) -> String {
    let (formats, seconds) = (Formats::current(), seconds.max(0.0) as i64);
    let all = [seconds / 3600, seconds / 60 % 60, seconds % 60];
    let mut parts: smallvec::SmallVec<[String; 3]> = Default::default();
    for (unit, number) in all.into_iter().enumerate() {
        if number != 0 || seconds == 0 && unit == 2 { parts.push(formats.counted([0, 1, 2, 3].map(|form| formats.counted[unit].at(form)), number)) }
    }
    formats.listed(formats.units, &parts)
}

/// "3 days ago" or "in 2 hours", in the largest unit that there is a whole one of: what `RelativeDateTimeFormatter` says.
pub fn relative(seconds: f64) -> String {
    let (formats, size) = (Formats::current(), seconds.abs());
    let units = [1.0, 60.0, 3600.0, 86_400.0, 604_800.0, 2_629_746.0, 31_556_952.0];
    let unit = units.iter().rposition(|unit| size >= *unit).unwrap_or(0);
    let first = if seconds > 0.0 { 4 } else { 0 };
    formats.counted([0, 1, 2, 3].map(|form| formats.relative[unit].at(first + form)), (size / units[unit]) as i64)
}

/// "a, b and c" in the viewer's language. In English as most of the app has it, without a comma before "and".
pub fn list(items: &[impl AsRef<str>]) -> String { list_in("en-GB", items) }

/// The same where English follows another region: "en" has "a, b, and c". Swift: `.list(type: .and).locale(AppLanguage.locale(english: …))`
pub fn list_in(english: &str, items: &[impl AsRef<str>]) -> String {
    let formats = Formats::current();
    if formats.language != Language::English { return formats.listed(formats.and, items) }
    formats.listed(Tabs(if english == "en" || english.ends_with("US") { " and \t, \t, \t, and " } else { " and \t, \t, \t and " }), items)
}

/// As the viewer's own region writes it: `.list(type: .and)`.
pub fn list_as_here(items: &[impl AsRef<str>]) -> String { let formats = Formats::current(); formats.listed(formats.and, items) }

/// "three": what `NumberFormatter` with `.spellOut` says. From twenty on in digits.
pub fn spelled(number: i64) -> String {
    let words = match AppLanguage::current() {
        Language::English => {
            "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty"
        }
        Language::Spanish => {
            "cero uno dos tres cuatro cinco seis siete ocho nueve diez once doce trece catorce quince dieciséis diecisiete dieciocho diecinueve veinte"
        }
        Language::Portuguese => {
            "zero um dois três quatro cinco seis sete oito nove dez onze doze treze quatorze quinze dezesseis dezessete dezoito dezenove vinte"
        }
        Language::French => "zéro un deux trois quatre cinq six sept huit neuf dix onze douze treize quatorze quinze seize dix-sept dix-huit dix-neuf vingt",
        Language::German => {
            "null eins zwei drei vier fünf sechs sieben acht neun zehn elf zwölf dreizehn vierzehn fünfzehn sechzehn siebzehn achtzehn neunzehn zwanzig"
        }
        Language::Italian => {
            "zero uno due tre quattro cinque sei sette otto nove dieci undici dodici tredici quattordici quindici sedici diciassette diciotto diciannove venti"
        }
        Language::Russian => {
            "ноль один два три четыре пять шесть семь восемь девять десять одиннадцать двенадцать тринадцать \
             четырнадцать пятнадцать шестнадцать семнадцать восемнадцать девятнадцать двадцать"
        }
        Language::Turkish => {
            "sıfır bir iki üç dört beş altı yedi sekiz dokuz on on\u{a0}bir on\u{a0}iki on\u{a0}üç on\u{a0}dört on\u{a0}beş \
             on\u{a0}altı on\u{a0}yedi on\u{a0}sekiz on\u{a0}dokuz yirmi"
        }
        Language::Japanese | Language::Chinese => "〇 一 二 三 四 五 六 七 八 九 十 十一 十二 十三 十四 十五 十六 十七 十八 十九 二十",
        Language::Korean => "영 일 이 삼 사 오 육 칠 팔 구 십 십일 십이 십삼 십사 십오 십육 십칠 십팔 십구 이십",
    };
    let found = usize::try_from(number).ok().and_then(|number| words.split(' ').nth(number));
    found.map_or_else(|| self::number(number), |word| word.replace('\u{a0}', " "))
}

/// The digits with the point so many places further to the right.
fn shifted(digits: &str, by: i32) -> String {
    let (sign, digits) = match digits.strip_prefix('-') { Some(rest) => ("-", rest), None => ("", digits) };
    if by == 0 || !digits.starts_with(|first: char| first.is_ascii_digit()) { return format!("{sign}{digits}") }
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let mut all = format!("{whole}{part}");
    let mut point = whole.len() as i32 + by;
    if point < 1 { all.insert_str(0, &"0".repeat((1 - point) as usize)); point = 1 }
    while (all.len() as i32) < point { all.push('0') }
    let whole = all[..point as usize].trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let part = &all[point as usize..];
    if part.is_empty() { format!("{sign}{whole}") } else { format!("{sign}{whole}.{part}") }
}

/// Rounds the digits that one sees, a half to the next even one, as Foundation does. So 0.25 is 0.2 and 0.35 is 0.4.
fn rounded(digits: &str, least: usize, most: usize) -> String {
    let (sign, digits) = match digits.strip_prefix('-') { Some(rest) => ("-", rest), None => ("", digits) };
    if !digits.starts_with(|first: char| first.is_ascii_digit()) { return format!("{sign}{}", if digits == "inf" { "∞" } else { digits }) }
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let mut kept: Vec<u8> = [whole.as_bytes(), &part.as_bytes()[..part.len().min(most)]].concat();
    let gone = &part.as_bytes()[part.len().min(most)..];
    let is_even = kept.last().is_none_or(|last| (last - b'0').is_multiple_of(2));
    let goes_up = match gone.first() { Some(b'5') => gone[1..].iter().any(|digit| *digit != b'0') || !is_even, Some(first) => *first > b'5', None => false };
    let mut count = part.len().min(most);
    if goes_up {
        let mut place = kept.len();
        loop {
            if place == 0 { kept.insert(0, b'1'); break }
            place -= 1;
            if kept[place] == b'9' { kept[place] = b'0' } else { kept[place] += 1; break }
        }
    }
    while count > least && kept.last() == Some(&b'0') { kept.pop(); count -= 1 }
    while count < least { kept.push(b'0'); count += 1 }
    // Only digits are in there.
    let mut text = String::with_capacity(kept.len() + 2);
    text.push_str(sign);
    let point = kept.len() - count;
    for (place, digit) in kept.iter().enumerate() { if place == point { text.push('.') } text.push(*digit as char) }
    text
}

// What languages and countries are called.

static NAMES: [&str; 11] = [
    include_str!("../data/formats/en-names.txt"),
    include_str!("../data/formats/es-names.txt"),
    include_str!("../data/formats/pt-BR-names.txt"),
    include_str!("../data/formats/fr-names.txt"),
    include_str!("../data/formats/de-names.txt"),
    include_str!("../data/formats/it-names.txt"),
    include_str!("../data/formats/ru-names.txt"),
    include_str!("../data/formats/tr-names.txt"),
    include_str!("../data/formats/ja-names.txt"),
    include_str!("../data/formats/ko-names.txt"),
    include_str!("../data/formats/zh-Hans-names.txt"),
];
static OWN_NAMES: &str = include_str!("../data/formats/own-names.txt");
static LONG_CODES: &str = include_str!("../data/formats/long-codes.txt");

/// The lines are sorted by what is before the tab.
fn named(table: &'static str, code: &str) -> Option<&'static str> {
    let (mut from, mut to) = (0, table.len());
    while from < to {
        let middle = from + (to - from) / 2;
        // A line begins after the one before, which ends before the middle.
        let start = table.as_bytes()[from..middle].iter().rposition(|byte| *byte == b'\n').map_or(from, |place| from + place + 1);
        let end = table.as_bytes()[middle..to].iter().position(|byte| *byte == b'\n').map_or(to, |place| middle + place);
        let (name, said) = table[start..end].split_once('\t')?;
        match name.cmp(code) {
            std::cmp::Ordering::Equal => return Some(said),
            std::cmp::Ordering::Less => from = end + 1,
            std::cmp::Ordering::Greater => to = start,
        }
    }
    None
}

/// The short code of a language that is there by its short or long one: "en" for "eng" and "en". A language without a short one keeps its own. `None` for what
/// isn't the code of a language.
pub fn language_code(code: &str) -> Option<String> {
    let code = code.to_ascii_lowercase();
    if let Some(short) = named(LONG_CODES, &code) { return Some(short.to_owned()) }
    // What older files say.
    let code = match code.as_str() { "iw" => "he".to_owned(), "in" => "id".to_owned(), "ji" => "yi".to_owned(), _ => code };
    named(NAMES[0], &code).map(|_| code)
}

/// "German" for "de" or "deu", in the viewer's language: `Locale.current.localizedString(forLanguageCode:)`.
pub fn language_name(code: &str) -> Option<&'static str> {
    language_name_in(AppLanguage::current(), code)
}
pub fn language_name_in(language: Language, code: &str) -> Option<&'static str> {
    named(NAMES[language as usize], &language_code(code.split(['-', '_']).next()?)?)
}

/// "Germany" for "DE": `localizedString(forRegionCode:)`.
pub fn region_name(code: &str) -> Option<&'static str> {
    region_name_in(AppLanguage::current(), code)
}
pub fn region_name_in(language: Language, code: &str) -> Option<&'static str> {
    if code.len() == 2 { named(NAMES[language as usize], &code.to_ascii_uppercase()) } else { None }
}

/// "English (United Kingdom)" for "en-GB": `localizedString(forIdentifier:)`.
pub fn locale_name(code: &str) -> Option<String> { locale_name_in(AppLanguage::current(), code) }

pub fn locale_name_in(language: Language, code: &str) -> Option<String> {
    let mut parts = code.split(['-', '_']);
    let name = language_name_in(language, parts.next()?)?;
    let mut others = String::new();
    for part in parts {
        let found = match part.len() {
            4 => named(NAMES[language as usize], &capital(part)).map(str::to_owned),
            2 => Some(region_name_in(language, part).map_or_else(|| part.to_ascii_uppercase(), str::to_owned)),
            _ => None,
        };
        let Some(found) = found else { continue };
        if !others.is_empty() { others.push_str(match language { Language::Japanese => "、", Language::Chinese => "，", _ => ", " }) }
        others.push_str(&found);
    }
    if others.is_empty() { return Some(name.to_owned()) }
    Some(filled(Formats::of(language, "", None).named, 40, |place, text| text.push_str(if place == "0" { name } else { &others })))
}

/// "Hans" for "hans".
fn capital(script: &str) -> String { let mut text = script.to_ascii_lowercase(); if let Some(first) = text.get_mut(..1) { first.make_ascii_uppercase() } text }

/// What those who speak it call it: "Deutsch" for "de", "português (Brasil)" for "pt-BR".
pub fn own_language_name(code: &str) -> Option<String> {
    match Language::from_code(code) {
        Some(language) => locale_name_in(language, code),
        None => named(OWN_NAMES, &language_code(code.split(['-', '_']).next()?)?).map(str::to_owned),
    }
}

/// Codes and names of all languages in one language.
pub fn languages_in(language: Language) -> impl Iterator<Item = (&'static str, &'static str)> {
    named_all(language).filter(|(code, _)| code.as_bytes()[0].is_ascii_lowercase())
}

/// Codes and names of all regions in one language.
pub fn regions_in(language: Language) -> impl Iterator<Item = (&'static str, &'static str)> {
    named_all(language).filter(|(code, _)| code.len() == 2 && code.as_bytes()[0].is_ascii_uppercase())
}

fn named_all(language: Language) -> impl Iterator<Item = (&'static str, &'static str)> {
    NAMES[language as usize].lines().filter_map(|line| line.split_once('\t'))
}

#[cfg(test)]
mod tests;
