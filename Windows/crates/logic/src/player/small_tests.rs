//! The cases and numbers of Tests/SmoothnessTests.swift and BatteryUseTests.swift, and what the statistics say.

use super::look::PictureLoad;
use super::*;
use std::path::Path;

fn steps(from: f64, through: f64, by: f64) -> impl Iterator<Item = f64> { (0..).map(move |step| from + step as f64 * by).take_while(move |value| *value <= through) }

#[test]
fn counts_only_what_the_viewer_did_not_cause() {
    let mut film = Smoothness::default();
    film.went(100.0);
    film.waits(true, 101.0);
    film.waits(false, 103.0);
    assert_eq!(film.stops(), 0, "it has just begun");
    film.waits(true, 120.0);
    film.waits(true, 121.0);
    film.waits(false, 122.5);
    assert!(film.stops() == 1 && film.stood() == 2.5);
    // A skip ends the wait before it.
    film.waits(true, 200.0);
    film.went(201.0);
    film.waits(true, 202.0);
    film.waits(false, 204.0);
    assert!(film.stops() == 2 && film.stood() == 3.5);
    assert_eq!(film.stop_words(), "2, 3.5 s in all");
}

#[test]
fn says_how_much_was_watched() {
    let mut film = Smoothness::default();
    steps(0.0, 59.0, 0.25).for_each(|place| film.plays(place));
    assert_eq!(film.summary(0, None), None, "too short to say anything");
    film.plays(3000.0);
    assert_eq!(film.shown(), 59.0, "that was a skip");
    steps(3000.25, 3061.0, 0.25).for_each(|place| film.plays(place));
    assert_eq!(film.summary(3, None).as_deref(), Some("Watched 2 min: stopped 0 times for 0.0 s, 3 dropped"));
    let load = PictureLoad { milliseconds: 9.0, limit: 41.0, skipped: 2, late: 1, ..PictureLoad::default() };
    assert!(film.summary(0, Some(&load)).is_some_and(|words| words.ends_with("2 skipped and 1 late with shaders")));
}

const PLAYS: BatteryNow = BatteryNow { level: 1.0, is_charging: false, is_playing: true, heat: Heat::Nominal, speed: 1.0, drawn: None };

/// A note every ten seconds, for so many minutes, while the level falls by five hundredths in as many minutes as it says.
fn film(minutes: i64, step: i64, start: f64, mut used: BatteryUse, began: f64) -> BatteryUse {
    for second in (0..=minutes * 60).step_by(10) { used.note(BatteryNow { level: start - (second / (step * 60)) as f64 * 0.05, ..PLAYS }, began + second as f64) }
    used
}
fn fresh(minutes: i64, step: i64) -> BatteryUse { film(minutes, step, 1.0, BatteryUse::default(), 0.0) }

#[test]
fn counts_from_one_step_to_another() {
    assert_eq!(fresh(29, 15).an_hour(), None, "it went down once, and nobody knows how full it was before");
    let used = fresh(50, 15);
    assert!((used.an_hour().unwrap() - 0.2).abs() < 0.001);
    assert_eq!(used.words().as_deref(), Some("20% an hour, lasts 5 hours"));
    assert!(used.summary().is_some_and(|words| words.starts_with("Battery: 20% an hour, after 50 minutes without power")));
}

#[test]
fn a_pause_costs_the_film_nothing() {
    let mut used = fresh(40, 10);
    let before = used.an_hour().unwrap();
    used.note(BatteryNow { level: 0.8, is_playing: false, ..PLAYS }, 2401.0);
    used = film(20, 10, 0.8, used, 90_000.0);
    assert!((used.an_hour().unwrap() - before).abs() < 0.01);
    assert_eq!((used.played() / 60.0) as i64, 60);
}

#[test]
fn power_begins_it_again() {
    let mut used = fresh(40, 10);
    used.note(BatteryNow { level: 0.8, is_charging: true, heat: Heat::Fair, ..PLAYS }, 2410.0);
    assert_eq!(used.an_hour(), None);
    used.note(BatteryNow { level: 0.9, heat: Heat::Serious, ..PLAYS }, 2420.0);
    used.note(BatteryNow { level: 0.9, heat: Heat::Fair, ..PLAYS }, 2430.0);
    assert!(used.an_hour().is_none() && used.hottest() == Heat::Serious);
}

/// An hour at double speed is two hours of film, and most of that is what the log names.
#[test]
fn the_log_tells_speed_and_drawing() {
    let mut used = BatteryUse::default();
    for second in (0..=3000).step_by(10) {
        used.note(BatteryNow { level: 1.0 - (second / 600) as f64 * 0.05, speed: 2.0, drawn: (second > 600).then_some("FSRCNNX"), ..PLAYS }, second as f64);
    }
    assert_eq!(used.summary().as_deref(), Some("Battery: 30% an hour (15% for an hour of film, at 2 times its speed), after 50 minutes without power, at most cool, drawn: FSRCNNX for 80% of the time"));
    assert!(fresh(50, 15).summary().is_some_and(|words| words.ends_with("at most cool, drawn: nothing")));
}

#[test]
fn says_nothing_it_does_not_know() {
    let mut used = BatteryUse::default();
    for second in 0..2000 { used.note(BatteryNow { level: -1.0, ..PLAYS }, second as f64) }
    assert!(used.an_hour().is_none() && used.words().is_none());
    assert_eq!(fresh(5, 1).summary(), None, "too short to say anything");
}

// Without tests in the Swift app

#[test]
fn what_the_engine_says_in_words() {
    assert_eq!(PlaybackInfo::decoder("d3d11va"), "Hardware");
    assert_eq!(PlaybackInfo::decoder("d3d11va-copy"), "Hardware, with a copy");
    assert_eq!(PlaybackInfo::decoder("no"), "Software");
    assert_eq!(PlaybackInfo::decoder("—"), "Not started");
    assert_eq!(PlaybackInfo::sound("truehd (Dolby TrueHD)", 8), "TRUEHD 7.1");
    assert_eq!(PlaybackInfo::sound("aac", 3), "AAC");
    assert_eq!(PlaybackInfo::sound("", 2), "None");
    let rows = PlaybackInfo::rows(&EngineStats { video_codec: "hevc (HEVC)".into(), video_width: 1920, video_height: 1080, fps: 23.976, total_gpu_pass_ms: 9.04, ..EngineStats::default() });
    let value = |name: &str| rows.iter().find(|row| row.name == name).map(|row| row.value.as_str());
    assert_eq!(value("Video"), Some("HEVC 1920×1080"));
    assert_eq!(value("Frame rate"), Some("23.976 fps"));
    assert_eq!(value("Range"), Some("SDR"));
    assert_eq!(value("Drawing"), Some("9 of 41.7 ms per frame"));
}

#[test]
fn a_files_name_says_its_format() {
    pplay_base::Settings::alone();
    assert_eq!(PictureFormat::of(Path::new("A frame.JPG")), Some(PictureFormat::Jpeg));
    assert_eq!(PictureFormat::of(Path::new("A frame.webp")), None);
    PictureFormat::Heic.choose();
    assert_eq!(PictureFormat::chosen(PictureFormat::ALL), PictureFormat::Heic);
    assert_eq!(PictureFormat::chosen(&[PictureFormat::Png]), PictureFormat::Png);
}
