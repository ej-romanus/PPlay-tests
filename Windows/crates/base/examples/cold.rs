//! How long the settings and the words take when PPlay starts: `cargo run --release -p pplay-base --example cold`.

use std::hint::black_box;
use std::time::Instant;

use pplay_base::{AppLanguage, Calendar, Date, Setting, Settings, dates, places, tr, tr_str};

const SHOWS: Setting<bool> = Setting::new("Setting 7", true);

fn main() {
    let folder = std::env::temp_dir().join("pplay-cold");
    places::use_root(&folder);
    if std::env::args().nth(1).as_deref() == Some("fill") {
        // As many as somebody has after years.
        for number in 0..150 { Settings::set(&format!("Setting {number}"), number % 2 == 0) }
        for number in 0..30 { Settings::set(&format!("List {number}"), vec!["something of middle length".to_owned(); 40]) }
        return Settings::flush()
    }
    let begun = Instant::now();
    black_box(SHOWS.get());
    let settings = begun.elapsed();
    AppLanguage::from_system(&["de-DE".to_owned()], "DE", true);
    black_box(tr_str!("Settings"));
    let words = begun.elapsed() - settings;
    black_box(Date::now().formatted(dates::Style::DayAndYear));
    let date = begun.elapsed() - words - settings;
    println!("settings {settings:?}, first sentence {words:?}, first date {date:?}");
    let each = |name: &str, work: &dyn Fn()| {
        let begun = Instant::now();
        for _ in 0..100_000 {
            work()
        }
        println!("{name}: {:.0} ns", begun.elapsed().as_nanos() as f64 / 1e5);
    };
    let calendar = Calendar::viewers();
    each("a setting", &|| { black_box(SHOWS.get()); });
    each("a sentence", &|| { black_box(tr_str!("Settings")); });
    each("a sentence with two values", &|| { black_box(tr!("%@ and %lld others", "Dune", count = black_box(5))); });
    each("a date", &|| { black_box(Date::from_2001(black_box(8e8)).formatted_in(dates::Style::DayAndYear, &calendar)); });
    each("a number", &|| { black_box(dates::compact(black_box(2.94e9))); });
}
