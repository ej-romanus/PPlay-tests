//! Where a subtitle file belongs in a film.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use pplay_base::exec::{millis, run_until};

use super::*;
use crate::core::Url;

/// Lines as people speak them, the same each time.
struct Talker(u64);

impl Talker {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / f64::from(1u32 << 31)
    }

    fn lines(&mut self, count: usize) -> Vec<f64> {
        let mut time = 0.0;
        (0..count).map(|_| { time += 0.9 + self.next() * self.next() * 9.0; time }).collect()
    }

    /// The same with an end.
    fn ranges(&mut self, count: usize) -> Vec<Range<f64>> {
        let starts = self.lines(count);
        (0..count).map(|place| starts[place]..(starts[place] + 0.8 + self.next() * 2.0).min(starts.get(place + 1).copied().unwrap_or(f64::INFINITY))).collect()
    }

    /// What there is to hear while these are said, over something like music.
    fn heard(&mut self, lines: &[Range<f64>], end: f64) -> Heard {
        let mut levels: Vec<f32> = (0..(end * 50.0) as usize).map(|place| (-50.0 + 5.0 * (place as f64 / 50.0).sin() + self.next()) as f32).collect();
        let mut voices: Vec<f32> = levels.iter().map(|_| (0.01 + 0.05 * self.next()) as f32).collect();
        for line in lines.iter().filter(|line| line.start < end) {
            let pace = 3.5 + self.next() * 2.0;
            for place in (line.start * 50.0) as usize..levels.len().min((line.end * 50.0) as usize) {
                levels[place] = (-32.0 + 9.0 * (std::f64::consts::TAU * pace * place as f64 / 50.0).sin() + 3.0 * self.next()) as f32;
                voices[place] = (0.99 - 0.1 * self.next()) as f32;
            }
        }
        Heard { levels, voices }
    }
}

fn first(heard: &Heard, seconds: f64) -> Heard {
    let count = heard.levels.len().min((seconds * 50.0) as usize);
    Heard { levels: heard.levels[..count].to_vec(), voices: heard.voices[..count].to_vec() }
}

fn clues(heard: Heard, now: f64) -> FitClues { FitClues { lines: Vec::new(), heard: Arc::new(heard), now } }
/// With the network from the app's files.
fn answer(file: &[Range<f64>], heard: Heard, now: f64) -> Option<FitAnswer> {
    let clues = clues(heard, now);
    SubtitleFit::answer(file, &clues, SubtitleFit::speech(&clues).as_ref())
}
fn timing(delay: f64, rate: f64) -> SubtitleTiming { SubtitleTiming { delay, rate } }
/// The file that needs this timing to fit the film.
fn file_for(timing: SubtitleTiming, film: &[Range<f64>]) -> Vec<Range<f64>> {
    film.iter().map(|line| timing.moment(line.start)..timing.moment(line.end)).filter(|line| line.start > 0.0).collect()
}

fn srt(starts: impl Iterator<Item = f64>) -> String {
    let clock = |seconds: f64| {
        let all = (seconds * 1000.0).round() as i64;
        format!("{:02}:{:02}:{:02},{:03}", all / 3_600_000, all / 60_000 % 60, all / 1000 % 60, all % 1000)
    };
    starts.enumerate().map(|(place, start)| format!("{}\n{} --> {}\nLine\n", place + 1, clock(start), clock(start + 1.0))).collect::<Vec<_>>().join("\n")
}

#[test]
fn finds_how_far_a_file_is_off() {
    for delay in [-42.3, -3.7, 0.0, 0.8, 31.5] {
        let film = Talker(7).lines(400);
        let file: Vec<f64> = film.iter().map(|line| line - delay).filter(|line| *line > 0.0).collect();
        assert!((SubtitleFit::delay(&file, &film[100..125]).unwrap() - delay).abs() < 0.01, "{delay}");
    }
}

/// Another language breaks some lines elsewhere, and is a little sooner or later.
#[test]
fn another_language_is_close_enough() {
    let mut speech = Talker(11);
    let film = speech.lines(400);
    let mut file: Vec<f64> = film.iter().map(|line| if speech.next() < 0.2 { line + 1.0 + speech.next() } else { line - 5.0 + (speech.next() - 0.5) * 0.2 })
        .collect();
    file.sort_by(f64::total_cmp);
    assert!((SubtitleFit::delay(&file, &film[200..240]).unwrap() - 5.0).abs() < 0.15);
}

#[test]
fn leaves_another_films_file_alone() {
    for seed in 1..=12 {
        let mut speech = Talker(seed);
        let (film, other) = (speech.lines(80), speech.lines(400));
        for count in (8..=80).step_by(12) { assert_eq!(SubtitleFit::delay(&other, &film[..count]), None, "{seed} {count}") }
    }
}

#[test]
fn a_few_lines_are_not_enough() {
    let film = Talker(3).lines(60);
    assert_eq!(SubtitleFit::delay(&film, &film[..6]), None);
    assert_eq!(SubtitleFit::delay(&[], &film), None);
}

#[test]
fn a_file_for_another_frame_rate_is_stretched() {
    for rate in SubtitleTiming::RATES {
        let (film, right) = (Talker(13).lines(400), timing(6.0, rate));
        let file: Vec<f64> = film.iter().map(|line| right.moment(*line)).collect();
        let found = SubtitleFit::timing(&file, &film[100..150]).unwrap();
        assert_eq!(found.rate, rate);
        assert!(found.distance(right, film[125]) < 0.05, "{rate}");
    }
}

#[test]
fn hears_where_a_file_belongs() {
    for right in [timing(0.0, 1.0), timing(3.4, 1.0), timing(-22.0, 1.0), timing(2.0, 25.0 / 23.976), timing(0.0, 24.0 / 25.0)] {
        let mut speech = Talker(17);
        let film = speech.ranges(400);
        let found = answer(&file_for(right, &film), speech.heard(&film, 400.0), 400.0).unwrap();
        assert!(found.is_heard && found.timing.rate == right.rate, "{right:?}");
        assert!(found.timing.distance(right, 300.0) < 0.3, "{right:?}");
    }
}

/// Someone jumped to the middle of the film, so most of it is missing.
#[test]
fn hears_a_part_of_the_film() {
    let (mut speech, right) = (Talker(19), timing(-4.0, 1.0));
    let film = speech.ranges(800);
    let mut heard = speech.heard(&film, 1300.0);
    heard.levels[..50_000].fill(f32::NAN);
    heard.voices[..50_000].fill(f32::NAN);
    assert!(answer(&file_for(right, &film), heard, 1290.0).unwrap().timing.distance(right, 1200.0) < 0.3);
}

#[test]
fn sound_alone_must_not_put_another_films_file_anywhere() {
    for seed in 20..=27 {
        let mut speech = Talker(seed);
        let (film, other) = (speech.ranges(300), speech.ranges(300));
        let heard = speech.heard(&film, 600.0);
        assert_eq!(answer(&film, first(&heard, 20.0), 20.0), None, "too little");
        assert_eq!(answer(&other, heard, 600.0), None, "{seed}");
    }
}

/// The film goes on after a minute that the file knows nothing of.
#[test]
fn a_break_in_the_film_is_followed() {
    let mut speech = Talker(23);
    let film = speech.ranges(300);
    let after: Vec<Range<f64>> = film.iter().map(|line| if line.start < 300.0 { line.clone() } else { line.start + 60.0..line.end + 60.0 }).collect();
    let heard = speech.heard(&after, 480.0);
    let before = answer(&film, first(&heard, 290.0), 290.0).unwrap();
    assert!(before.timing.distance(timing(0.0, 1.0), 290.0) < 0.2 && before.likely > SubtitleFit::SURE);
    let later = answer(&film, heard, 480.0).unwrap();
    assert!(later.timing.distance(timing(60.0, 1.0), 480.0) < 0.2 && later.likely > SubtitleFit::SURE);
}

/// Each is up to 0.4 seconds too soon or too late on its own, which moving the whole file can't change.
#[test]
fn each_line_goes_where_somebody_begins_to_speak() {
    let mut speech = Talker(29);
    let right = speech.ranges(80);
    let (heard, timing) = (speech.heard(&right, 300.0), timing(4.0, 25.0 / 23.976));
    let file: Vec<Range<f64>> = right.iter().map(|line| {
        let step = (speech.next() - 0.5) * 0.8;
        timing.moment(line.start + step)..timing.moment(line.end + step)
    }).collect();
    let talk = SubtitleFit::speech(&clues(heard, 100.0)).unwrap();
    let places = SubtitleFit::places(&file, timing, 100.0, &talk);
    let pairs = places.pairs();
    // Without a pause before it, nobody can hear where a line begins.
    let steps: Vec<f64> = (1..right.len()).filter(|place| right[*place].start - right[place - 1].end > 0.4)
        .filter_map(|place| pairs.iter().find(|pair| pair.file == file[place].start).map(|pair| (pair.film - right[place].start).abs())).collect();
    assert!(steps.len() >= 30);
    assert!(steps.iter().filter(|step| **step < 0.1).count() >= steps.len() * 9 / 10, "{steps:?}");
    assert!(pairs.windows(2).all(|two| two[0].film < two[1].film && two[0].file < two[1].file), "no line comes before the one ahead of it");
}

/// Where nobody is heard, or where signs lie over each other, the file as a whole counts.
#[test]
fn other_lines_stay_where_they_are() {
    let lines = |length| (0..20).map(|place| f64::from(place) * 4.0..f64::from(place) * 4.0 + length).collect::<Vec<_>>();
    let timing = timing(1.0, 1.0);
    let silent = SubtitlePlaces::new(&lines(2.0), timing, 0.0..100.0, |_| None);
    assert!(!silent.pairs().is_empty() && silent.pairs().iter().all(|pair| (timing.place(pair.file) - pair.film).abs() < 0.001));
    assert!(SubtitlePlaces::new(&lines(9.0), timing, 0.0..100.0, |moment| Some(moment + 0.3)).pairs().is_empty());
    assert!(SubtitlePlaces::new(&[], timing, 0.0..100.0, Some).pairs().is_empty());
}

#[test]
fn reads_every_kind_of_file() {
    let starts = |data: &[u8]| SubtitleFit::lines(data).iter().map(|line| line.start).collect::<Vec<_>>();
    assert_eq!(starts("1\r\n00:01:02,500 --> 00:01:04,000\r\nCaf\u{e9}\r\n".as_bytes()), [62.5]);
    assert_eq!(starts(b"WEBVTT\n\n01:02.250 --> 01:04.000 line:80%\nA\n\n1:00:00.000 --> 1:00:01.000\nB"), [62.25, 3600.0]);
    let styled = b"[Events]\nFormat: Layer, Start, End, Text\nDialogue: 0,0:00:09.10,0:00:10.00,B\nDialogue: 0,0:00:02.05,0:00:03.00,A\nDialogue: 1,0:00:02.05,0:00:03.00,A";
    assert_eq!(starts(styled), [2.05, 2.05, 9.1]);
    assert_eq!(SubtitleFit::lines(styled).last(), Some(&(9.1..10.0)));
    let wide = |text: &str, bytes: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(bytes).collect::<Vec<u8>>();
    assert_eq!(starts(&wide("\u{feff}1\n00:00:01,000 --> 00:00:02,000\nA", u16::to_le_bytes)), [1.0]);
    for order in [u16::to_le_bytes, u16::to_be_bytes] { assert_eq!(starts(&wide("1\n00:00:01,000 --> 00:00:02,000\n中文", order)), [1.0]) }
    assert!(starts(b"<html>404</html>").is_empty());
    assert_eq!(starts(b"99999999999999999999:00:00,000 --> 99999999999999999999:00:01,000\nA\n\n00:00:01,000 --> 00:00:02,000\nB"), [1.0]);
}

/// Times that aren't whole, as in the patterns of the other app.
#[test]
fn reads_only_whole_times() {
    let lines = |text: &str| SubtitleFit::lines(text.as_bytes());
    assert_eq!(lines("x1:2.5-->1:3.25y"), [62.5..63.25]);
    assert_eq!(lines("123:45.5 --> 24:45.5"), [23.0 * 60.0 + 45.5..24.0 * 60.0 + 45.5]);
    assert_eq!(lines("00:00:05:10 --> 00:00:04:10"), [5.1..5.1], "it can't end before it begins");
    for text in ["00:00:01,0000 --> 00:00:02,000", "00:001,000 --> 00:02,000", "00:01,000 -> 00:02,000", "--> 00:02,000", "00:01,000 -->", "-->-->-->"] {
        assert!(lines(text).is_empty(), "{text}");
    }
    assert!(lines(" Dialogue: 0,0:00:09.10,0:00:10.00,B").is_empty());
}

/// A film that plays, as the fitter sees it.
struct Film { heard: Heard, until: Rc<Cell<f64>>, looks: Rc<Cell<usize>>, found: Rc<RefCell<Vec<FitAnswer>>> }

impl FitsSubtitles for Film {
    async fn learn(&self) -> FitClues {
        self.looks.set(self.looks.get() + 1);
        clues(first(&self.heard, self.until.get()), self.until.get())
    }
    fn current(&self) -> SubtitleTiming { self.found.borrow().last().map_or_else(SubtitleTiming::default, |answer| answer.timing) }
    fn done(&self, answer: Option<FitAnswer>) { self.found.borrow_mut().extend(answer) }
}

async fn wait(is_done: impl Fn() -> bool) { for _ in 0..3000 { if is_done() { return } millis(10).await } panic!("it never was done") }

/// Nobody asked, so chance must not move anything.
#[test]
fn what_is_heard_has_to_be_found_twice() {
    let (mut speech, right) = (Talker(5), timing(5.0, 1.0));
    let film = speech.ranges(200);
    let heard = speech.heard(&film, 400.0);
    let path = std::env::temp_dir().join(format!("PPlay fitter {}.srt", std::process::id()));
    std::fs::write(&path, srt(file_for(right, &film).iter().map(|line| line.start))).unwrap();
    let file = Url::from_file_path(&path).unwrap();
    run_until(async move {
        let (until, looks, found) = (Rc::new(Cell::new(300.0)), Rc::new(Cell::new(0)), Rc::new(RefCell::new(Vec::<FitAnswer>::new())));
        let fitter = SubtitleFitter::new();
        let plan = FitPlan { pause: 0.005, rest: 0.005, ..FitPlan::default() };
        fitter.look(file, plan, Film { heard, until: until.clone(), looks: looks.clone(), found: found.clone() });
        wait(|| looks.get() > 8).await;
        assert!(found.borrow().is_empty() && fitter.state.get() == FitState::Looking);
        until.set(340.0);
        wait(|| !found.borrow().is_empty()).await;
        assert!(found.borrow()[0].timing.distance(right, 300.0) < 0.4);
        until.set(380.0);
        looks.set(0);
        wait(|| looks.get() > 8).await;
        assert!(found.borrow().len() == 1 && fitter.state.get() == FitState::Fits, "once it fits, nothing moves again");
        fitter.stop();
    });
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_file_that_cant_be_read_says_so() {
    run_until(async {
        let (fitter, found) = (SubtitleFitter::new(), Rc::default());
        let film = Film { heard: Heard::default(), until: Rc::default(), looks: Rc::default(), found };
        fitter.look(Url::parse("file:///nowhere/at/all.srt").unwrap(), FitPlan::default(), film);
        wait(|| fitter.state.get() == FitState::Unreadable).await;
    });
}

/// How long a whole look takes: a file of 1,400 lines and 20 minutes of sound. Run it with --release --ignored --nocapture.
#[test]
#[ignore = "only tells how fast it is"]
fn how_fast_it_is() {
    let mut speech = Talker(31);
    let film = speech.ranges(1400);
    let clues = clues(speech.heard(&film, 1200.0), 600.0);
    LineNet::shared();
    let begins = std::time::Instant::now();
    let talk = SubtitleFit::speech(&clues).unwrap();
    let heard = begins.elapsed();
    talk.fit(&film, 600.0).unwrap();
    println!("speech took {heard:?}, and the places took {:?}", begins.elapsed() - heard);
}
