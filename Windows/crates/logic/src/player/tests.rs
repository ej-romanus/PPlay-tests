//! The small answers of the player.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use pplay_base::AppLanguage;
use pplay_base::exec::run_until;
use pplay_base::net::NetError;

use super::tracks::{Spoken, TrackName};
use super::*;
use crate::core::Url;
use crate::look::{BadgeShape, FormatBadge};

// Links.

#[test]
fn accepts_links() {
    let read = |text: &str| LinkParser::url(text).map(String::from);
    for text in ["https://example.com/a.mkv", "  https://example.com/a.mkv\n",
        "example.com/a.mkv"] {
        assert_eq!(read(text).as_deref(), Some("https://example.com/a.mkv"))
    }
    for text in ["http://nas:8080/film.mkv", "http://[fd00::5]/film.mkv", "http://192.168.1.5/film.mkv"] { assert_eq!(read(text).as_deref(), Some(text)) }
    for text in ["", "hello", "https://", "not a link", "ftp://example.com/a.mkv", "file:///etc/passwd",
        "magnet:?xt=urn:btih:abc"] {
        assert_eq!(read(text), None, "{text}")
    }
}

#[test]
fn links_have_titles() {
    let title = |text| LinkParser::title(&Url::parse(text).unwrap());
    assert_eq!(title("https://example.com/Big.Buck_Bunny.mkv?token=1"), "Big Buck Bunny");
    assert_eq!(title("https://example.com/"), "example.com");
}

// Times.

#[test]
fn clock() { assert_eq!([0.0, 65.9, 3661.0, -3.0, f64::NAN].map(Clock::text), ["0:00", "1:05", "1:01:01", "0:00", "0:00"]) }

#[test]
fn resume() {
    assert_eq!([(5.0, 100.0), (50.0, 100.0), (96.0, 100.0), (50.0, 0.0)].map(|(position, duration)| Resume::start(position, duration)), [0.0, 50.0, 0.0, 0.0]);
}

#[test]
fn end() {
    assert!(Resume::is_end(7000.0, 7200.0) && !Resume::is_end(2400.0, 7200.0));
    // The last report comes a moment before.
    assert!(Resume::is_end(1.7, 3.0));
    // Nobody said how long it is.
    assert!(Resume::is_end(40.0, 0.0));
}

#[test]
fn only_a_dead_link_leaps_to_the_end() {
    assert!(Resume::leaps_to_end(3000.0, 6600.0, 6600.0));
    for (from, to, duration) in [(6599.0, 6600.0, 6600.0), (3000.0, 3000.0, 6600.0), (0.0, 3.0, 3.0),
        (0.0, 70.0, 0.0)] {
        assert!(!Resume::leaps_to_end(from, to, duration))
    }
}

// The sound between two films, and what stops a film.

#[test]
fn the_sound_stays_between_two_films() {
    let (first, second, third) = (Rc::new(1), Rc::new(1), Rc::new(1));
    let mut hold = SoundHold::default();
    hold.opens(&first);
    // The next one is on screen before the last one is gone.
    hold.opens(&second);
    assert_eq!(hold.closes(&first), SoundLeft::NextHasIt);
    // The add-ons are asked in between.
    hold.expects_more = true;
    assert_eq!(hold.closes(&second), SoundLeft::Held);
    hold.opens(&third);
    assert!(!hold.let_go());
    assert_eq!(hold.closes(&third), SoundLeft::Free);
    // Nobody has the next one.
    hold.opens(&first);
    hold.expects_more = true;
    hold.closes(&first);
    assert!(hold.let_go() && !hold.let_go());
}

#[test]
fn resumes_what_it_stopped() {
    for playing in [true, false] {
        let mut state = Interruption::default();
        state.began(playing);
        assert_eq!(state.ended(true, false, 0.0), playing, "a film that was paused stays so");
    }
}

#[test]
fn waits_for_the_app_to_return() {
    let mut state = Interruption::default();
    state.began(true);
    assert!(!state.ended(true, true, 100.0));
    assert!(state.returned(110.0) && !state.returned(110.0));
}

#[test]
fn stays_paused_when_the_app_returns_much_later() {
    let mut state = Interruption::default();
    state.began(true);
    state.ended(true, true, 100.0);
    assert!(!state.returned(200.0));
}

#[test]
fn the_viewers_choice_wins() {
    let mut state = Interruption::default();
    state.began(true);
    state.cancel();
    assert!(!state.ended(true, false, 0.0));
}

// Names of tracks and what they are made of.

#[test]
fn names() {
    AppLanguage::set("en-GB");
    let text = TrackName::text;
    assert_eq!(text("Commentary", "", "aac", 2), "Commentary");
    assert_eq!(text("", "und", "aac", 2), "Track 2 (AAC)");
    assert_eq!(text("", "", "", 3), "Track 3");
    assert_eq!(text("English (SDH)", "en-US", "", 3), "English (SDH)");
    // It counts as Chinese, but a film from Hong Kong has both.
    let cantonese = Spoken::name("yue").unwrap();
    assert!(Some(&cantonese) != Spoken::name("zh").as_ref() && Spoken::name_of("zh", Some("yue")).as_ref() == Some(&cantonese));
    assert_eq!(text("", "yue", "", 2), cantonese);
    assert_eq!(Some(text("", "chi", "", 1)), Spoken::name("zh"));
    assert_eq!(text(&cantonese, "yue-HK", "", 2), cantonese);
    assert_eq!(text("", "ger", "", 4), text("", "de", "", 4));
}

fn sound(codec: &str, profile: &str, channels: i64, has_height: bool) -> TrackSound {
    TrackSound { codec: codec.to_owned(), profile: profile.to_owned(), channels, has_height, is_separate: false }
}

#[test]
fn both_players_say_the_same() {
    AppLanguage::set("en-GB");
    assert_eq!(sound("A_TRUEHD", "", 8, true).words(), "Dolby TrueHD with Atmos, 7.1");
    assert_eq!(sound("truehd", "Dolby TrueHD + Dolby Atmos", 8, false).words(), "Dolby TrueHD with Atmos, 7.1");
    assert_eq!(sound("A_DTS/LOSSLESS", "", 8, true).words(), "DTS:X, 7.1");
    for codec in ["A_EAC3", "eac3", "ec-3"] { assert_eq!(sound(codec, "", 6, false).words(), "Dolby Digital Plus, 5.1") }
    for codec in ["A_AAC/MPEG4/LC", "aac", "aac ", "mp4a"] { assert_eq!(sound(codec, "", 2, false).words(), "AAC, stereo") }
    for codec in ["A_PCM/INT/LIT", "pcm_s24le"] { assert_eq!(sound(codec, "", 1, false).words(), "PCM, mono") }
}

#[test]
fn says_only_what_is_known() {
    AppLanguage::set("en-GB");
    assert!(TrackSound::default().words().is_empty());
    assert_eq!(TrackSound { is_separate: true, ..TrackSound::default() }.words(), "separate file");
    for (codec, profile, channels, words) in [("dts", "DTS-HD MA", 6, "DTS-HD MA, 5.1"), ("dts", "", 4, "DTS, 4 channels"),
        ("A_DTS/LOSSLESS", "", 0, "DTS-HD MA"),
        ("dts", "DTS-HD HRA", 7, "DTS-HD HRA, 6.1"), ("dts", "DTS-HD MA + DTS:X", 8, "DTS:X, 7.1"), ("wmapro", "", 6, "WMAPRO, 5.1")] {
        assert_eq!(sound(codec, profile, channels, false).words(), words);
    }
}

fn badge(words: &str, shape: BadgeShape, text: &str) -> FormatBadge { FormatBadge { words: words.to_owned(), shape, text: text.to_owned() } }
fn mark(name: &'static str) -> BadgeShape { BadgeShape::Mark(name) }

#[test]
fn has_the_mark_of_its_makers() {
    AppLanguage::set("en-GB");
    let truehd = badge("Dolby TrueHD with Atmos, 7.1, lossless", mark("mark-dolby"), "Lossless Atmos 7.1");
    assert_eq!(sound("A_TRUEHD", "", 8, true).badge(), Some(truehd));
    assert_eq!(sound("dts", "", 6, false).badge(), Some(badge("DTS, 5.1", mark("mark-dts"), "5.1")));
    assert_eq!(sound("aac", "", 2, false).badge().unwrap().shape, BadgeShape::Line);
    assert_eq!(sound("wmapro", "", 6, false).badge(), Some(badge("WMAPRO, 5.1", BadgeShape::Plain, "WMAPRO, 5.1")));
    assert_eq!(TrackSound::default().badge(), None);
    assert_eq!(TrackSound { is_separate: true, ..TrackSound::default() }.badge(), None);
}

// The words over the film.

fn labels(rows: &[(&str, &str)], track: Option<&TrackSound>) -> Vec<FormatBadge> { AppLanguage::set("en-GB"); FilmLabels::all(rows.iter().copied(), track) }
fn words(rows: &[(&str, &str)]) -> Vec<String> { labels(rows, None).into_iter().map(|badge| badge.words).collect() }

#[test]
fn what_the_film_is() {
    assert_eq!(words(&[("Video", "HEVC 3840×1600"), ("Range", "Dolby Vision 8"), ("Sound", "Dolby Atmos")]), ["4K", "Dolby Vision", "Dolby Atmos"]);
    assert_eq!(words(&[("Video", "H264 1920×804"), ("Range", "SDR"), ("Sound", "AAC stereo")]), ["1080p"]);
    assert_eq!(words(&[("Video", "HEVC 1920×1080"), ("Range", "HDR10"), ("Sound", "TRUEHD 7.1")]),
        ["1080p", "HDR, high dynamic range", "Dolby TrueHD, 7.1, lossless"]);
    assert_eq!(words(&[("Video", "HEVC 3840×2160"), ("Sound", "DTS:X")]), ["4K", "DTS:X"]);
    assert!(words(&[("Range", "Not started")]).is_empty() && words(&[]).is_empty());
}

#[test]
fn sound_has_the_mark_of_its_makers() {
    let of = |row, track: Option<&TrackSound>| labels(&[("Sound", row)], track).into_iter().next().unwrap();
    assert_eq!(of("Dolby Atmos", None), badge("Dolby Atmos", mark("mark-dolby"), "Atmos"));
    assert_eq!(of("DTS:X", None), badge("DTS:X", mark("mark-dtsx"), ""));
    assert_eq!(of("EAC3 5.1", None), badge("Dolby Digital Plus, 5.1", mark("mark-dolby"), "5.1"));
    assert_eq!(of("DTS 7.1", Some(&sound("dts", "DTS-HD MA", 8, false))), badge("DTS-HD Master Audio, 7.1, lossless", mark("mark-dts"), "7.1"));
    assert_eq!(of("AAC 5.1", None), badge("AAC, 5.1", BadgeShape::Plain, "5.1"));
}

/// A player may not say how many speakers there are, but its track does.
#[test]
fn the_track_says_what_the_player_does_not() {
    let track = sound("A_EAC3", "", 6, false);
    assert_eq!(labels(&[("Sound", "EAC3")], Some(&track))[0].text, "5.1");
    for rows in [&[("Sound", "None")][..], &[("Sound", " ")], &[]] { assert!(labels(rows, Some(&track)).is_empty()) }
}

/// What plays counts: mpv plays a track with Atmos without its height.
#[test]
fn height_only_where_it_plays() { assert_eq!(labels(&[("Sound", "TRUEHD 7.1")], Some(&sound("truehd", "", 8, true)))[0].text, "7.1") }

/// Small words over the film stand in no box.
#[test]
fn no_lines_over_the_film() {
    assert!(labels(&[("Video", "HEVC 3840×2160"), ("Range", "HDR10+"), ("Sound", "FLAC 5.1")], None).iter().all(|badge| badge.shape != BadgeShape::Line));
}

#[test]
fn sizes() {
    for (size, word) in [("7680×4320", "8K"), ("3840×2160", "4K"), ("2160×3840", "4K"), ("2560×1440", "1440p"), ("1440×1080", "1080p"), ("1280×536", "720p"),
        ("720×576", "SD")] {
        assert_eq!(FilmLabels::size(&format!("HEVC {size}")), Some(word));
    }
    for nothing in ["", "HEVC", "HEVC 0×0"] { assert_eq!(FilmLabels::size(nothing), None) }
}

// Waiting for more of the film.

#[test]
fn connects_again_once_and_then_gives_up() {
    let mut stall = Stall::default();
    let asked = [(7.0, 100.0), (8.0, 101.0), (8.0, 120.0), (8.0, 101.0 + Stall::FORGETS)].map(|(quiet, now)| stall.waits(quiet, false, now));
    assert_eq!(asked, [Advice::Wait, Advice::Reconnect, Advice::OtherSource, Advice::Reconnect]);
}

#[test]
fn a_skip_may_take_longer() {
    let mut stall = Stall::default();
    assert_eq!([stall.waits(19.0, true, 0.0), stall.waits(20.0, true, 1.0)], [Advice::Wait, Advice::Reconnect]);
}

#[test]
fn running_dry_often() {
    let mut stall = Stall::default();
    assert!([0.0, 60.0, 120.0].iter().all(|now| stall.ran_dry(*now) == Advice::Wait));
    assert_eq!([stall.ran_dry(180.0), stall.ran_dry(181.0)], [Advice::OtherSource, Advice::Wait]);
    let mut slowly = Stall::default();
    assert!([0.0, 200.0, 400.0, 600.0, 800.0].iter().all(|now| slowly.ran_dry(*now) == Advice::Wait));
}

#[test]
fn a_computer_at_home_needs_no_internet() {
    for (link, is_needed) in [("https://example.com/a.mkv", true), ("http://nas:8080/a.mkv", false), ("http://nas.local/a.mkv", false),
        ("http://192.168.1.5/a.mkv", false),
        ("http://[fd00::5]/a.mkv", false), ("file:///films/a.b.mkv", false)] {
        assert_eq!(Reach::is_needed(&Url::parse(link).unwrap()), is_needed, "{link}");
    }
}

#[test]
fn any_answer_is_one() {
    use std::io::{Read, Write};
    let there = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let place = |listener: &std::net::TcpListener| Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let (answers, hangs) = (place(&there), place(&silent));
    std::thread::spawn(move || {
        let (mut stream, _) = there.accept().unwrap();
        let _ = stream.read(&mut [0; 2048]);
        let _ = stream.write_all(b"HTTP/1.1 503 Busy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    });
    let long = Duration::from_secs(20);
    let begins = std::time::Instant::now();
    assert!(run_until(Reach::answers_from([hangs.clone(), answers], long)) && begins.elapsed() < long);
    assert!(!run_until(Reach::answers_from([hangs], Duration::from_millis(200))));
}

// Dragging, and how long things take.

#[test]
fn only_short_videos_drag_to_the_exact_frame() {
    assert!(Dragging::needs_exact_place(1000.0, 400.0));
    assert!(!Dragging::needs_exact_place(5400.0, 2000.0) && !Dragging::needs_exact_place(5400.0, -2000.0));
    // A short way in a film is exact too.
    assert!(Dragging::needs_exact_place(7200.0, 60.0) && Dragging::needs_exact_place(7200.0, -48.0));
}

#[test]
fn stopwatch_keeps_the_first_stop() {
    let mut watch = Stopwatch::default();
    watch.stop(5.0);
    assert_eq!(watch.seconds(), None);
    watch.start(10.0);
    assert_eq!(watch.seconds(), None);
    watch.stop(12.0);
    watch.stop(20.0);
    assert_eq!(watch.seconds(), Some(2.0));
}

#[test]
fn steps_are_counted_from_the_start() {
    let mut watch = StepWatch::default();
    watch.note("early", 4.0);
    assert_eq!(watch.words(), "nothing done");
    watch.start(10.0);
    watch.note("given", 10.42);
    watch.note("ready", 11.08);
    assert_eq!(watch.words(), "given 0.4 s, ready 1.1 s");
    watch.start(20.0);
    assert_eq!(watch.words(), "nothing done");
}

#[test]
fn says_how_much_was_in_hand() {
    let mut film = InHand::default();
    film.stops(3.0);
    assert_eq!(film.words().unwrap(), "in hand 3 s when it stopped");
    film.starts(100.0);
    assert!(film.words().is_none() && !film.looks(104.9));
    film.has(6.2, 105.0);
    film.has(9.0, 106.0);
    assert_eq!(film.words().unwrap(), "in hand 6 s after 5 s");
    film.has(4.0, 110.2);
    film.stops(-0.1);
    assert_eq!(film.words().unwrap(), "in hand 6, 4 s after 5, 10 s and 0 s when it stopped");
    film.has(2.0, 125.0);
    film.has(1.0, 130.0);
    assert_eq!(film.words().unwrap(), "in hand 6, 4, 2 s after 5, 10, 20 s and 0 s when it stopped");
    film.starts(200.0);
    assert_eq!(film.words(), None);
}

// The log.

#[test]
fn keeps_the_last_lines_and_no_addresses() {
    let folder = std::env::temp_dir().join(format!("PPlay log {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let file = folder.join("players.txt");
    let lines = || { PlayerLog::finish(); std::fs::read_to_string(&file).unwrap().lines().map(str::to_owned).collect::<Vec<_>>() };
    for number in 1..=100 { PlayerLog::note_in(&format!("line {number}"), &file, PlayerLog::MOST) }
    let all = lines();
    assert!(all.len() == 100 && all[0].ends_with("Z line 1") && all[99].ends_with("Z line 100"));
    // When it gets too long, the older half goes.
    for number in 101..=200 { PlayerLog::note_in(&format!("line {number}"), &file, 4000) }
    let left = lines();
    assert!(left.len() < 150 && left.len() > 40 && left.last().unwrap().ends_with("Z line 200"));
    assert!(left.iter().all(|line| line.contains("Z line ") && line.starts_with("20")), "whole lines only");
    assert_eq!(left.iter().collect::<HashSet<_>>().len(), left.len());
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(PlayerLog::words_of_error(&NetError::TimedOut), "NetError TimedOut");
    assert!(!PlayerLog::words_of_error(&NetError::Other("https://films.example/secret".to_owned())).contains("films"));
    assert_eq!(PlayerLog::words_of_film("h264", 10, (1920, 1080), "sdr", true), "h264 10 bits 1920x1080 sdr, stored again");
}
