use super::*;

const DAYS: [f64; 3] = [1_804_280_820.0, 1_789_171_500.0, 1_798_720_200.0];

/// `tests/written.tsv` has what ICU itself writes, once for each way that any region has.
#[test]
fn every_region_is_written_as_icu_does() {
    let (greenwich, mut count) = (Calendar::new("UTC", 2), 0);
    // What wrote the file puts a usual space where ICU has a narrow one in dates.
    let narrow = |text: &str| text.replace('\u{202f}', " ");
    let day = |at: usize, style| Date::from_1970(DAYS[at]).formatted_in(style, &greenwich);
    for line in include_str!("../../tests/written.tsv").lines() {
        let mut expected = line.split('\t');
        let (language, region) = (expected.next().unwrap(), expected.next().unwrap());
        let mut is = |found: String| { count += 1; assert_eq!(Some(narrow(&found)), expected.next().map(narrow), "{language} in {region}"); };
        let wear = |uses_24_hours| AppLanguage::set_viewer(&[language], region, uses_24_hours);
        wear(None);
        for at in 0..3 {
            for style in
                [Style::Day, Style::DayAndYear, Style::Short, Style::WeekdayAndDay, Style::Month, Style::MonthName, Style::Weekday, Style::ShortWeekday]
            {
                is(day(at, style))
            }
        }
        for uses_24_hours in [false, true] { wear(Some(uses_24_hours)); for at in 0..3 { is(day(at, Style::Time)) } }
        for value in [0.0, 950.0, 1234.0, 12345.0, 1_234_567.891, -1234.5, 0.1234567, -7.0] { is(number(value)) }
        for value in [0.0, 0.425, 0.435, 1.0, 12.5] { is(percent(value)) }
        for value in [7.25, 950.0, 1234.0, 12345.0, 999_960.0, 2.94e9, 2.95e9, 12.345e9, 1.5e12, 9.99e5, 45e6] { is(compact(value)) }
        for length in 1..=4 { is(list_as_here(&["A1", "A2", "A3", "A4"][..length])) }
        is(duration(3600.0 + 2.0 * 60.0 + 25.9));
        for seconds in [-3.5 * 86_400.0, 21.0 * 3600.0, -400.0 * 86_400.0, 15.0 * 86_400.0] { is(relative(seconds)) }
        is(locale_name("de-AT").unwrap());
        assert_eq!(expected.next(), None);
    }
    assert!(count > 6700, "{count}");
}

/// The texts of the app's pages, as they are on a Mac.
#[test]
fn each_language_writes_in_its_own_way() {
    let (new_year, greenwich) = (Date::from_iso("2027-01-01T20:05:00Z").unwrap(), Calendar::new("UTC", 2));
    let rows: [(&str, &str, [&str; 12]); 13] = [
        (
            "en",
            "US",
            [
                "January 1",
                "January 1, 2027",
                "Jan 1, 2027",
                "Friday, January 1",
                "January 2027",
                "Fri",
                "8:05\u{202f}PM",
                "1,234.5",
                "50%",
                "$2.9B",
                "1.5 GB",
                "1 hour, 1 second",
            ],
        ),
        (
            "en",
            "GB",
            [
                "1 January",
                "1 January 2027",
                "1 Jan 2027",
                "Friday 1 January",
                "January 2027",
                "Fri",
                "20:05",
                "1,234.5",
                "50%",
                "$2.9bn",
                "1.5 GB",
                "1 hour, 1 second",
            ],
        ),
        (
            "de",
            "DE",
            [
                "1. Januar",
                "1. Januar 2027",
                "1. Jan. 2027",
                "Freitag, 1. Januar",
                "Januar 2027",
                "Fr",
                "20:05",
                "1.234,5",
                "50\u{a0}%",
                "2,9\u{a0}Mrd. $",
                "1,5 GB",
                "1 Stunde, 1 Sekunde",
            ],
        ),
        (
            "fr",
            "FR",
            [
                "1 janvier",
                "1 janvier 2027",
                "1 janv. 2027",
                "vendredi 1 janvier",
                "janvier 2027",
                "ven.",
                "20:05",
                "1\u{202f}234,5",
                "50\u{202f}%",
                "2,9\u{a0}Md $",
                "1,5 Go",
                "1 heure et 1 seconde",
            ],
        ),
        (
            "es",
            "ES",
            [
                "1 de enero",
                "1 de enero de 2027",
                "1 ene 2027",
                "viernes, 1 de enero",
                "enero de 2027",
                "vie",
                "20:05",
                "1234,5",
                "50\u{a0}%",
                "",
                "1,5 GB",
                "1 hora y 1 segundo",
            ],
        ),
        (
            "it",
            "IT",
            [
                "1 gennaio",
                "1 gennaio 2027",
                "1 gen 2027",
                "venerdì 1 gennaio",
                "gennaio 2027",
                "ven",
                "20:05",
                "1234,5",
                "50%",
                "",
                "1,5 GB",
                "1 ora e 1 secondo",
            ],
        ),
        (
            "pt-BR",
            "BR",
            [
                "1 de janeiro",
                "1 de janeiro de 2027",
                "1 de jan. de 2027",
                "sexta-feira, 1 de janeiro",
                "janeiro de 2027",
                "sex.",
                "20:05",
                "1.234,5",
                "50%",
                "",
                "1,5 GB",
                "1 hora e 1 segundo",
            ],
        ),
        (
            "ru",
            "RU",
            [
                "1 января",
                "1 января 2027\u{202f}г.",
                "1 янв. 2027\u{202f}г.",
                "пятница, 1 января",
                "январь 2027\u{202f}г.",
                "пт",
                "20:05",
                "1 234,5",
                "50\u{a0}%",
                "",
                "1,5 ГБ",
                "1 час 1 секунда",
            ],
        ),
        ("tr", "TR", ["1 Ocak", "1 Ocak 2027", "1 Oca 2027", "1 Ocak Cuma", "Ocak 2027", "Cum", "20:05", "1.234,5", "%50", "", "1,5 GB", "1 saat 1 saniye"]),
        ("ja", "JP", ["1月1日", "2027年1月1日", "2027年1月1日", "1月1日金曜日", "2027年1月", "金", "20:05", "1,234.5", "50%", "", "1.5 GB", "1 時間 1 秒"]),
        (
            "ko",
            "KR",
            ["1월 1일", "2027년 1월 1일", "2027년 1월 1일", "1월 1일 금요일", "2027년 1월", "금", "오후 8:05", "1,234.5", "50%", "", "1.5GB", "1시간 1초"],
        ),
        (
            "zh-Hans",
            "CN",
            ["1月1日", "2027年1月1日", "2027年1月1日", "1月1日星期五", "2027年1月", "周五", "20:05", "1,234.5", "50%", "", "1.5 GB", "1小时1秒钟"],
        ),
        (
            "en",
            "DE",
            [
                "1 January",
                "1 January 2027",
                "1 Jan 2027",
                "Friday, 1 January",
                "January 2027",
                "Fri",
                "20:05",
                "1.234,5",
                "50\u{a0}%",
                "",
                "1,5 GB",
                "1 hour, 1 second",
            ],
        ),
    ];
    // ICU has changed its mind about the width of its spaces before.
    let plain = |text: &str| text.replace(['\u{a0}', '\u{202f}', '\u{2009}'], " ");
    for (language, region, expected) in rows {
        AppLanguage::set_viewer(&[language], region, None);
        let dates = [Style::Day, Style::DayAndYear, Style::Short, Style::WeekdayAndDay, Style::Month, Style::ShortWeekday, Style::Time]
            .map(|style| new_year.formatted_in(style, &greenwich));
        let found = dates.into_iter().chain([
            number(1234.5),
            percent(0.5),
            if expected[9].is_empty() { String::new() } else { money(2.94e9) },
            bytes(1_500_000_000),
            duration(3601.0),
        ]);
        for (found, expected) in found.zip(expected) {
            assert_eq!(plain(&found), plain(expected), "{language} in {region}")
        }
    }
}

#[test]
fn numbers_are_rounded_as_foundation_does() {
    AppLanguage::set("en");
    assert_eq!([number(3), number(1234), number(-5i64), number(1.5), number(0.1 + 0.2), number(f64::NAN)], ["3", "1,234", "-5", "1.5", "0.3", "NaN"]);
    assert_eq!([0.25, 0.35, 0.05, 2.0, 9.96, -0.04].map(|value| decimals(value, 1, 1)), ["0.2", "0.4", "0.0", "2.0", "10.0", "-0.0"]);
    assert_eq!([0.25, 2.0, 1.999].map(|value| decimals(value, 0, 2)), ["0.25", "2", "2"]);
    assert_eq!([0.5, -0.5, 0.0, 0.04, -0.04, 1234.0].map(|value| signed(value, 1)), ["+0.5", "-0.5", "0.0", "0.0", "0.0", "+1,234.0"]);
    assert_eq!([0.0, 0.005, 0.015, 0.29, 1.0, 0.999].map(percent), ["0%", "0%", "2%", "29%", "100%", "100%"]);
    assert_eq!([0.0, 999.94, 999.96, 1000.0, 1e15, 2.5e6].map(compact), ["0", "999.9", "1K", "1K", "1000T", "2.5M"]);
    assert_eq!(rounded("99.95", 0, 1), "100");
    assert_eq!((shifted("0.005", 2), shifted("12", -3), shifted("1.5", 3), shifted("-0.05", 1)), ("0.5".into(), "0.012".into(), "1500".into(), "-0.5".into()));
}

/// The cases of swift-foundation's own tests, and the borders of each unit.
#[test]
fn sizes_of_files() {
    let plain = |text: String| text.replace(['\u{a0}', '\u{202f}'], " ");
    AppLanguage::set("en");
    for (count, expected) in [
        (0, "Zero kB"),
        (1, "1 byte"),
        (998, "998 bytes"),
        (999, "1 kB"),
        (1000, "1 kB"),
        (1500, "2 kB"),
        (2500, "2 kB"),
        (999_498, "999 kB"),
        (999_499, "1 MB"),
        (1_550_000, "1.6 MB"),
        (999_949_998, "999.9 MB"),
        (999_949_999, "1 GB"),
        (1_234_000_000, "1.23 GB"),
        (14_000_000_000, "14 GB"),
        (999_994_999_999, "1 TB"),
        (-1, "-1 byte"),
    ] {
        assert_eq!(plain(bytes(count)), expected)
    }
    assert_eq!(plain(bytes_in_digits(0)), "0 bytes");
    for (language, zero, none) in [
        ("fr", "Zéro ko", "0 octet"),
        ("it", "Zero kB", "0 byte"),
        ("pt-BR", "Zero kB", "0 byte"),
        ("de", "0 kB", "0 Byte"),
        ("ru", "0 кБ", "0 байт"),
        ("ko", "0kB", "0바이트"),
    ] {
        AppLanguage::set(language);
        assert_eq!((plain(bytes(0)).as_str(), plain(bytes_in_digits(0)).as_str()), (zero, none), "{language}");
    }
}

#[test]
fn lengths_and_waits() {
    AppLanguage::set("en");
    assert_eq!([0.0, -3.0, 59.9, 60.0, 7325.0].map(duration), ["0 seconds", "0 seconds", "59 seconds", "1 minute", "2 hours, 2 minutes, 5 seconds"]);
    assert_eq!([0.0, 1.0, -61.0, -7200.0, 86_400.0].map(relative), ["0 seconds ago", "in 1 second", "1 minute ago", "2 hours ago", "in 1 day"]);
    AppLanguage::set("ru");
    assert_eq!(duration(21.0 * 3600.0 + 3.0 * 60.0 + 11.0), "21 час 3 минуты 11 секунд");
}

#[test]
fn lists_follow_their_language() {
    AppLanguage::set("en-GB");
    assert_eq!(list(&["a", "b", "c"]), "a, b and c");
    assert_eq!(list_in("en", &["a", "b", "c"]), "a, b, and c");
    assert_eq!((list(&["a", "b"]), list_in("en", &["a", "b"]), list(&["a"]), list(&[""; 0])), ("a and b".into(), "a and b".into(), "a".into(), String::new()));
    AppLanguage::set("es");
    assert_eq!(
        [list(&["padres", "hijos"]), list(&["agua", "hielo"]), list(&["a", "Irene", "b", "italiano"])],
        ["padres e hijos", "agua y hielo", "a, Irene, b e italiano"]
    );
    AppLanguage::set("ja");
    assert_eq!(list_in("en", &["一", "二", "三"]), "一、二、三");
}

#[test]
fn numbers_in_words() {
    for (language, three) in [
        ("en", "three"),
        ("es", "tres"),
        ("pt-BR", "três"),
        ("fr", "trois"),
        ("de", "drei"),
        ("it", "tre"),
        ("ru", "три"),
        ("tr", "üç"),
        ("ja", "三"),
        ("ko", "삼"),
        ("zh-Hans", "三"),
    ] {
        AppLanguage::set(language);
        assert_eq!(spelled(3), three);
        assert!((0..=20).all(|number| spelled(number).chars().all(|letter| !letter.is_ascii_digit())), "{language}");
    }
    AppLanguage::set("en");
    assert_eq!((spelled(20).as_str(), spelled(21).as_str(), spelled(-1).as_str()), ("twenty", "21", "-1"));
}

#[test]
fn languages_and_countries_have_names() {
    AppLanguage::set("de");
    assert_eq!(
        (language_name("en"), language_name("eng"), language_name("en-GB"), language_name("iw")),
        (Some("Englisch"), Some("Englisch"), Some("Englisch"), Some("Hebräisch"))
    );
    assert_eq!((language_name("yue"), language_name("xx"), language_name("")), (Some("Kantonesisch"), None, None));
    assert_eq!(
        (region_name("gb"), region_name("US"), region_name("XX"), region_name("USA")),
        (Some("Vereinigtes Königreich"), Some("Vereinigte Staaten"), None, None)
    );
    assert_eq!(locale_name("en-GB").as_deref(), Some("Englisch (Vereinigtes Königreich)"));
    assert_eq!(region_name_in(Language::English, "KR"), Some("South Korea"));
    assert_eq!(
        [("de", "Deutsch"), ("pt-BR", "português (Brasil)"), ("zh-Hans", "中文（简体）"), ("vi", "Tiếng Việt"), ("no", "norsk")]
            .map(|(code, _)| own_language_name(code).unwrap()),
        ["Deutsch", "português (Brasil)", "中文（简体）", "Tiếng Việt", "norsk"]
    );
    assert_eq!(
        (AppLanguage::name(), language_code("GER"), language_code("fre"), language_code("xyz")),
        ("Deutsch".into(), Some("de".into()), Some("fr".into()), None)
    );
    // Every one can be found, in every language.
    for language in Language::ALL {
        assert!(languages_in(language).all(|(code, name)| !name.is_empty() && language_name_in(language, code).is_some()));
        assert!(regions_in(language).all(|(code, name)| region_name_in(language, code) == Some(name)) && regions_in(language).count() > 240);
    }
}

#[test]
fn moments_are_read_and_written() {
    let date = Date::from_iso("2027-01-01T20:05:09Z").unwrap();
    assert_eq!((date.since_1970(), date.since_2001()), (1_798_833_909.0, 820_526_709.0));
    assert_eq!((date.iso().as_str(), date.iso_day().as_str()), ("2027-01-01T20:05:09Z", "2027-01-01"));
    for text in ["2027-01-01T20:05:09.000Z", "2027-01-01T21:05:09+01:00", "2027-01-01T20:05:09", " 2027-01-01T20:05:09+00:00 "] {
        assert_eq!(Date::from_iso(text), Some(date), "{text}")
    }
    assert_eq!(Date::from_iso("2027-01-01").unwrap().since_1970(), 1_798_761_600.0);
    for text in ["", "soon", "2027-13-01", "2027-02-30T00:00:00Z", "01.01.2027"] { assert_eq!(Date::from_iso(text), None, "{text}") }
    assert_eq!(serde_json::to_string(&Date::from_2001(1.5)).unwrap(), "1.5");
    assert_eq!(serde_json::from_str::<Date>("7").unwrap(), Date::from_2001(7.0));
    assert!((Date::now() - Date::from(SystemTime::now())).abs() < 1.0);
    for far in [Date::DISTANT_PAST, Date::DISTANT_FUTURE, Date::from_2001(f64::MAX), Date::from_2001(f64::NAN)] {
        assert!(!far.iso().is_empty())
    }
    assert_eq!(
        (Date::DISTANT_PAST.iso().as_str(), Date::DISTANT_FUTURE.iso().as_str()),
        ("0000-12-30T00:00:00Z", "4001-01-01T00:00:00Z"),
        "the first is counted in the old calendar, as Foundation does"
    );
    crate::clock::turn(Duration::from_secs(3600));
    assert!((Date::now() - Date::from(SystemTime::now()) - 3600.0).abs() < 1.0);
}

#[test]
fn days_follow_the_clock_of_the_place() {
    let berlin = Calendar::new("Europe/Berlin", 2);
    let at = |month, day, hour, minute| berlin.date(2026, month, day, hour, minute, 0).unwrap();
    // The clock goes an hour ahead on 29 March 2026.
    assert_eq!(berlin.start_of_day(at(3, 29, 15, 0)), at(3, 29, 0, 0));
    assert_eq!(berlin.day(at(3, 28, 23, 0), 2) - at(3, 29, 0, 0), 23.0 * 3600.0);
    assert_eq!(berlin.parts(berlin.date(2026, 3, 29, 2, 30, 0).unwrap()), Parts { year: 2026, month: 3, day: 29, hour: 3, minute: 30, second: 0 });
    assert_eq!(
        (berlin.days(at(3, 28, 12, 0), at(3, 30, 11, 0)), berlin.days(at(3, 28, 12, 0), at(3, 30, 12, 0)), berlin.days(at(3, 30, 11, 0), at(3, 28, 12, 0))),
        (1, 2, -1)
    );
    assert_eq!(berlin.weekday(at(3, 29, 1, 0)), 1);
    // In Beirut the day begins at one on that day.
    let beirut = Calendar::new("Asia/Beirut", 2);
    let day = beirut.date(2026, 3, 29, 12, 0, 0).unwrap();
    assert_eq!(beirut.hour(beirut.start_of_day(day)), 1);
    assert_eq!(beirut.start_of_day(beirut.start_of_day(day)), beirut.start_of_day(day));
    assert_eq!(berlin.plus_months(berlin.date(2026, 1, 31, 9, 0, 0).unwrap(), 1), at(2, 28, 9, 0));
    assert_eq!(berlin.plus_days(at(3, 28, 9, 0), 1), at(3, 29, 9, 0));
    assert_eq!(berlin.date(2026, 2, 30, 0, 0, 0), None);
    let night = Date::from_iso("2026-12-31T23:30:00Z").unwrap();
    assert_eq!((night.iso_day(), night.iso_day_in(&berlin)), ("2026-12-31".into(), "2027-01-01".into()));
    assert!(!berlin.is_same_year(night, at(12, 31, 12, 0)) && berlin.is_same_day(night, berlin.day(night, 0)));
    AppLanguage::set("en-US");
    assert_eq!(Calendar::viewers().first_weekday, 1);
    AppLanguage::set("de");
    assert_eq!(Calendar::viewers().first_weekday, 2);
}
