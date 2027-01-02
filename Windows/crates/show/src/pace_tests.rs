//! A film, a display and a sound device that are only numbers.

use std::collections::BTreeMap;

use super::*;

const FILM: f64 = 24000.0 / 1001.0;

/// Always the same accidents.
struct Dice(u64);
impl Dice {
    /// From -1 to 1.
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 30) as f64 - 1.0
    }
}

struct Trial {
    fps: f64, hertz: f64, speed: f64, may_lock: bool,
    /// What the file says about it.
    says: f64,
    /// How much faster the display really is than it says, against the sound's clock.
    drift: f64,
    /// Windows puts the window together first, which takes so many refreshes.
    composed: i64,
    /// Shows a picture when it comes, but no more often than `hertz`.
    is_variable: bool,
    /// How long a picture takes to draw, in seconds, and every how many pictures one takes how long.
    takes: f64, hitch: (usize, f64),
    /// How far off what the sound device says is, and when pictures are due, in seconds.
    noise: f64, wavers: f64,
    minutes: f64,
}
impl Default for Trial {
    fn default() -> Self {
        Trial { fps: FILM, hertz: 60.0, speed: 1.0, may_lock: true, says: 0.0, drift: 0.0, composed: 0, is_variable: false, takes: 0.004, hitch: (0, 0.0), noise: 0.002, wavers: 0.0,
                minutes: 10.0 }
    }
}
#[derive(Debug)]
struct Came {
    /// For how many refreshes pictures stayed, and how often, after the first half minute.
    stays: BTreeMap<i64, u32>, drops: usize, shown: usize, factor: f64,
    /// How much later than the sound pictures were, in milliseconds: the earliest and the latest.
    off: (f64, f64),
    /// The longest row of pictures that were left out.
    row: usize, tally: Tally, lead: i32, is_variable: bool, is_locked: bool,
    /// Where pictures of a clean film stay for two or three refreshes in turn, how often two of a kind came after another.
    repeats: usize,
}

fn play(trial: Trial) -> Came {
    let mut dice = Dice(7);
    let real = SECOND / (trial.hertz * (1.0 + trial.drift));
    let phase = 0.37 * real;
    let mut pace = Pace::new(0, trial.hertz, if trial.says > 0.0 { 1.0 / trial.says } else { 1.0 / trial.fps });
    pace.set_may_lock(trial.may_lock);
    let count = (trial.minutes * 60.0 * trial.fps) as usize;
    let times: Vec<f64> = (0..count + 8).map(|number| ((number as f64 / trial.fps + dice.roll() * trial.wavers) * 1000.0).round() / 1000.0).collect();
    // The sound: where the film was when its speed last changed.
    let (mut heard, mut since, mut factor) = (0.0f64, 0.0f64, 1.0f64);
    let (mut now, mut last, mut last_place, mut before, mut row) = (0.0f64, 0i64, f64::NEG_INFINITY, 0i64, 0usize);
    let (mut came, mut queue) = (Came { stays: BTreeMap::new(), drops: 0, shown: 0, factor: 1.0, off: (1e9, -1e9), row: 0, tally: Tally::default(), lead: 0, is_variable: false,
                                        is_locked: false, repeats: 0 }, Vec::<(Turn, f64, f64)>::new());
    let mut number = 1;
    while number < count {
        // What Windows says came to the screen since.
        while queue.first().is_some_and(|(_, _, at)| *at <= now) {
            let (turn, handed, at) = queue.remove(0);
            pace.seen(&turn, handed as Tick, (at + dice.roll() * 2000.0) as Tick, now as Tick);
        }
        if pace.factor() != factor { heard += (now - since) / SECOND * trial.speed * factor; (since, factor) = (now, pace.factor()) }
        let clock = |at: f64| heard + (at - since) / SECOND * trial.speed * factor;
        pace.read(clock(now) + dice.roll() * trial.noise, now as Tick, trial.speed, true);
        let takes = if trial.hitch.0 > 0 && number % trial.hitch.0 == 0 { trial.hitch.1 } else { trial.takes } * SECOND;
        match pace.plan(now as Tick, times[number], Some(times[number + 1]), (trial.takes * SECOND) as Tick) {
            Plan::Stands => panic!("it plays"),
            Plan::Drop => { pace.dropped(); (came.drops, row) = (came.drops + 1, row + 1); came.row = came.row.max(row); number += 1; continue }
            // The sound says more by then.
            Plan::Show(turn) if (turn.begin((trial.takes * SECOND) as Tick, pace.period()) as f64 - now) > 0.04 * SECOND => { now += (turn.hand_over as f64 - now) / 2.0; continue }
            Plan::Show(turn) => {
                let handed = (now + 2000.0).max(turn.hand_over as f64 + dice.roll().abs() * 5000.0);
                let ready = handed.max(now + takes);
                let at = if trial.is_variable { (ready + 3000.0).max(last_place + real) } else {
                    ((((ready - phase) / real).ceil() as i64 + trial.composed).max(last + 1)) as f64 * real + phase
                };
                let slot = ((at - phase) / real).round() as i64;
                if number > (30.0 * trial.fps) as usize {
                    let stayed = slot - last;
                    *came.stays.entry(stayed).or_default() += 1;
                    came.repeats += (stayed == before) as usize;
                    before = stayed;
                    let off = (at - (since + (number as f64 / trial.fps - heard) / trial.speed / factor * SECOND)) / 1e4;
                    came.off = (came.off.0.min(off), came.off.1.max(off));
                }
                (last, last_place, row) = (slot, at, 0);
                came.shown += 1;
                pace.presented(&turn, handed as Tick);
                queue.push((turn, handed, at));
                now = handed.max(now + takes.min(0.5 * SECOND)) + 3000.0;
                number += 1;
            }
        }
    }
    Came { factor: pace.factor(), tally: pace.tally, lead: pace.lead(), is_variable: pace.is_variable(), is_locked: pace.is_locked(), ..came }
}

/// That many of a kind, in a thousand.
fn share(came: &Came, stays: i64) -> f64 { came.stays.get(&stays).copied().unwrap_or(0) as f64 * 1000.0 / came.stays.values().sum::<u32>().max(1) as f64 }

#[test]
fn every_film_on_every_display() {
    println!("   film  display   sound  drops  shortest..latest ms   refreshes");
    for fps in [FILM, 24.0, 25.0, 30000.0 / 1001.0, 50.0, 60000.0 / 1001.0] {
        for hertz in [50.0, 60000.0 / 1001.0, 60.0, 75.0, 120.0, 144.0, 165.0, 240.0] {
            let came = play(Trial { fps, hertz, ..Trial::default() });
            println!("{fps:7.3} {hertz:8.3} {:+.4}% {:5} {:6.1}..{:<6.1} {:?}", (came.factor - 1.0) * 100.0, came.drops, came.off.0, came.off.1, came.stays);
            // Never further from the sound than a refresh, or 20 ms where the sound keeps to the display.
            let refresh = 1000.0 / hertz;
            let most = if came.is_locked { refresh.max(20.0) } else { refresh * 0.62 } + 2.5;
            assert!(-came.off.0 < most && came.off.1 < most, "{came:?}");
            // Only what the display has no room for is left out, and never two in a row.
            let room = (fps - hertz).max(0.0) * 600.0;
            assert!((came.drops as f64) < room * 1.01 + 2.0 && came.row <= 1, "{came:?}");
            // No more than two kinds of stays, next to each other, as the film and the display have it.
            let each = hertz / fps;
            let right = [each.floor() as i64, each.ceil() as i64, if each < 1.0 { 2 } else { each.round() as i64 }];
            let odd: f64 = came.stays.keys().filter(|stays| !right.contains(stays)).map(|stays| share(&came, *stays)).sum();
            assert!(odd < 0.4, "{odd} {came:?}");
            // What fits with a little help is perfectly even.
            if let Some(lock) = lock(1.0 / fps, 1.0 / hertz, LOCK) {
                assert!(came.is_locked);
                if lock.pictures == 1 { assert_eq!(came.stays.len(), 1, "{came:?}") }
                // 2, 3, 2, 3, and never the same twice.
                if lock.pictures == 2 { assert_eq!(came.repeats, 0, "{came:?}") }
            } else { assert_eq!(came.factor, 1.0) }
        }
    }
}

#[test]
fn the_sound_gives_way_by_no_more_than_nobody_hears() {
    let fits = |fps: f64, hertz: f64| lock(1.0 / fps, 1.0 / hertz, LOCK);
    let lock = fits(FILM, 60.0).unwrap();
    assert!((lock.factor - 1.001).abs() < 1e-9 && (lock.refreshes, lock.pictures) == (5, 2));
    for (hertz, refreshes) in [(24.0, 1), (48.0, 2), (120.0, 5), (144.0, 6), (240.0, 10)] { assert_eq!(fits(FILM, hertz).map(|lock| (lock.refreshes, lock.pictures)), Some((refreshes, 1))) }
    assert!(fits(25.0, 60.0).is_some_and(|lock| lock.refreshes == 12 && lock.pictures == 5) && fits(FILM, 165.0).is_none() && fits(24.0, 50.0).is_none());
    assert!(fits(0.0, 60.0).is_none() && fits(f64::NAN, 60.0).is_none());
    // And back to its own speed where the sound can't.
    let came = play(Trial { hertz: 144.0, may_lock: false, ..Trial::default() });
    assert!(came.factor == 1.0 && share(&came, 7) < 7.0 && share(&came, 6) > 990.0, "{came:?}");
}

#[test]
fn a_display_that_runs_a_little_faster_than_it_says() {
    for drift in [-0.0002, -0.00005, 0.0001, 0.0002] {
        for (fps, hertz) in [(FILM, 120000.0 / 1001.0), (FILM, 144.0), (25.0, 50.0), (60000.0 / 1001.0, 60.0)] {
            let came = play(Trial { fps, hertz, drift, minutes: 20.0, ..Trial::default() });
            assert!(came.is_locked && came.off.0 > -24.0 && came.off.1 < 24.0 && came.stays.len() <= 2 && came.drops <= 1, "{drift} {fps} {hertz} {came:?}");
            assert!((came.factor - 1.0).abs() <= LOCK + 1e-12);
        }
    }
}

#[test]
fn windows_puts_the_window_together_first() {
    for composed in [1, 2] {
        for (fps, hertz) in [(FILM, 60.0), (FILM, 144.0), (25.0, 60.0), (50.0, 60.0)] {
            let came = play(Trial { fps, hertz, composed, ..Trial::default() });
            assert!(came.lead as i64 == composed && came.off.1 < 24.0 && came.off.0 > -24.0 && came.drops <= 2, "{fps} {hertz} {came:?}");
        }
    }
}

#[test]
fn a_display_that_waits_for_the_film() {
    for (fps, hertz) in [(FILM, 144.0), (50.0, 165.0), (60000.0 / 1001.0, 120.0)] {
        let came = play(Trial { fps, hertz, is_variable: true, ..Trial::default() });
        assert!(came.is_variable && !came.is_locked && came.drops == 0, "{came:?}");
        assert!(came.tally.uneven <= 2 && came.off.0 > -2.0 && came.off.1 < 6.0, "{came:?}");
    }
    // And an ordinary one is never taken for that.
    assert!(!play(Trial { hertz: 240.0, ..Trial::default() }).is_variable);
}

#[test]
fn rates_that_waver_and_rates_that_are_wrong() {
    // A telephone's film, whose pictures come when they come.
    let came = play(Trial { fps: 30.0, hertz: 60.0, wavers: 0.004, ..Trial::default() });
    assert!(came.factor == 1.0 && came.drops < 10 && came.stays.keys().all(|stays| (1..=3).contains(stays)), "{came:?}");
    // The file says 24 or 25, and it is 23.976.
    for says in [24.0, 25.0, 30.0, 23.9] {
        let came = play(Trial { says, hertz: 120.0, ..Trial::default() });
        assert!((came.factor - 1.001).abs() < 2e-4 && share(&came, 5) > 999.0, "{says} {came:?}");
    }
    // Nobody says anything, and the times are rounded.
    let mut rhythm = Rhythm::new(0.0);
    for number in 0..600 { rhythm.add((number as f64 / FILM * 1000.0).round() / 1000.0); }
    assert!((rhythm.length - 1.0 / FILM).abs() < 1e-12 && rhythm.is_steady(), "{rhythm:?}");
}

#[test]
fn other_speeds() {
    for speed in [0.5, 0.75, 1.25, 1.5, 1.75, 2.0] {
        for (fps, hertz) in [(FILM, 60.0), (FILM, 144.0), (50.0, 60.0), (60000.0 / 1001.0, 60.0)] {
            let came = play(Trial { fps, hertz, speed, ..Trial::default() });
            let (needs, count) = (fps * speed, fps * 600.0);
            let room = (1.0 - hertz / needs).max(0.0) * count;
            assert!((came.drops as f64) < room * 1.01 + 2.0, "{speed} {fps} {hertz}: {room} {came:?}");
            assert!(came.row <= 1 && came.off.0 > -24.0 && came.off.1 < 24.0, "{speed} {fps} {hertz} {came:?}");
        }
    }
    // Twice as fast as the display: every second one, always.
    let came = play(Trial { fps: 60.0, hertz: 60.0, speed: 2.0, ..Trial::default() });
    assert!(came.stays.keys().all(|stays| *stays == 1), "{came:?}");
}

#[test]
fn a_slow_graphics_card_leaves_out_as_few_as_possible() {
    // One that takes 120 ms now and then costs the two that were due meanwhile, and nothing after that.
    let came = play(Trial { hertz: 60.0, hitch: (240, 0.12), minutes: 5.0, ..Trial::default() });
    let hitches = (5.0 * 60.0 * FILM / 240.0) as usize;
    assert!(came.drops <= hitches * 3 && came.row <= 2, "{hitches} {came:?}");
    // One that needs 60 ms for a picture of 42 shows two of three, evenly.
    let came = play(Trial { hertz: 60.0, takes: 0.06, minutes: 2.0, ..Trial::default() });
    assert!(came.row <= 1 && came.shown * 3 > came.drops * 5, "{came:?}");
}

#[test]
fn nothing_while_it_stands_and_the_same_answer_twice() {
    let mut pace = Pace::new(0, 60.0, 0.04);
    assert!(matches!(pace.plan(0, 1.0, None, 0), Plan::Stands));
    pace.read(1.0, 0, 1.0, false);
    assert!(matches!(pace.plan(0, 1.0, None, 0), Plan::Stands));
    pace.read(1.0, 0, 1.0, true);
    let Plan::Show(one) = pace.plan(0, 1.04, None, 0) else { panic!() };
    let Plan::Show(two) = pace.plan(0, 1.04, None, 0) else { panic!() };
    assert_eq!((one.due, one.hand_over), (two.due, two.hand_over));
    // Long gone, with others behind it, and alone.
    assert!(matches!(pace.plan(SECOND as Tick, 1.04, Some(1.08), 0), Plan::Drop));
    assert!(matches!(pace.plan(SECOND as Tick, 1.04, None, 0), Plan::Show(turn) if turn.is_late));
}

#[test]
fn a_jump_and_a_pause_leave_nothing_behind() {
    let mut pace = Pace::new(0, 60.0, 1.0 / FILM);
    let mut now = 0;
    for start in [0.0, 500.0, 20.0] {
        pace.jumped();
        pace.read(start, now, 1.0, true);
        for number in 0..48 {
            let at = start + number as f64 / FILM;
            pace.read(start + number as f64 / FILM - 0.02, now, 1.0, true);
            let Plan::Show(turn) = pace.plan(now, at, Some(at + 1.0 / FILM), 20_000) else { panic!("{start} {number}") };
            assert!(turn.due - now < 800_000 && turn.due >= now, "{start} {number} {turn:?} {now}");
            pace.presented(&turn, turn.hand_over.max(now));
            now += (SECOND / FILM) as Tick;
        }
        assert!(pace.is_locked());
        pace.rested();
        now += 3 * SECOND as Tick;
    }
    assert_eq!(pace.tally.drops, 0);
}

#[test]
fn where_the_refreshes_are() {
    let mut dice = Dice(3);
    let (period, mut grid) = (SECOND / 59.94, Grid::new(123_456, SECOND / 60.0));
    for number in 1..4000i64 {
        let at = number as f64 * 2.0 * period + 70_000.0;
        let right = grid.feed((at + dice.roll() * 2000.0) as Tick);
        if number > 40 {
            let place = grid.place(at as Tick);
            assert!(right && (place - place.round()).abs() < 0.08, "{number} {place}");
        }
    }
    // After a moment of silence it begins afresh, and a single wrong one changes nothing.
    let before = grid.at(grid.number + 1);
    assert!(!grid.feed(grid.at(grid.number + 2) + (period / 2.0) as Tick));
    assert_eq!(grid.at(grid.number + 1), before);
    let far = grid.at(grid.number) + 30_000_000 + (period / 2.0) as Tick;
    grid.feed(far);
    assert_eq!(grid.at(grid.number), far);
}

// From scripts/converter-tests/PlaybackPolicy.cpp.

#[test]
fn nearly_all_of_them_stay_equally_long() {
    for each in [2i64, 5] {
        let length = 1001.0 / 24000.0;
        let refresh = length / each as f64;
        let (mut plain, mut all) = (0.0f64, 0.0);
        for phase in 0..200 {
            for even in [false, true] {
                let (mut beat, mut last, mut odd) = (Beat::default(), 0i64, 0);
                for number in 0..1500 {
                    let time = (number as f64 * length * 1000.0).round() / 1000.0;
                    let place = if even { beat.of(time, length) } else { time };
                    let shown = ((place + phase as f64 * refresh / 200.0) / refresh).ceil() as i64;
                    odd += (number > 100 && shown - last != each) as i32;
                    last = shown;
                }
                if even { all += odd as f64 / 1400.0 / 200.0 } else { plain = plain.max(odd as f64 / 1400.0) }
            }
        }
        assert!(plain > 0.4 && all < 0.005, "{plain} {all}");
    }
    let mut beat = Beat::default();
    assert!(beat.of(10.0, 0.04) == 10.0 && (beat.of(10.0405, 0.04) - 10.040025).abs() < 1e-9);
    // Another place in the film, one before, the same once more, and a film without a beat.
    assert!(beat.of(90.0, 0.04) == 90.0 && beat.of(50.0, 0.04) == 50.0 && beat.of(50.0, 0.04) == 50.0 && beat.of(50.017, 0.04) == 50.017 && beat.of(50.05, 0.0) == 50.05);
}

#[test]
fn whether_there_is_time_for_pictures_in_between() {
    // At 30 a second one that takes 20 ms fits as well as at 24, and so does the longest of them.
    let fits = |made: f64, a_second: f64, clock: f64| Smoother::fits(made / 1000.0, 1.0 / a_second, 1.0 / clock);
    assert!(fits(20.0, 24.0, 60.0) && fits(24.0, 24.0, 60.0) && fits(20.0, 25.0, 60.0) && fits(20.0, 30.0, 60.0) && fits(24.0, 30.0, 60.0));
    assert!(fits(24.0, 30000.0 / 1001.0, 60.0) && fits(24.0, 30.0, 59.94) && fits(40.0, 12.0, 60.0));
    assert!(!fits(30.0, 24.0, 60.0) && !fits(30.0, 30.0, 60.0) && !fits(13.0, 36.0, 60.0) && fits(18.0, 36.0, 120.0));
    assert!(!fits(20.0, 48.0, 60.0) && !fits(20.0, 48.0, 120.0) && !fits(20.0, 60.0, 120.0));
    // The first one and a clock that is still slow after a pause are no reason.
    let (mut begins, mut slow) = (Smoother::default(), Smoother::default());
    for i in 0..60 { assert!(!begins.goes(if i % 20 != 0 { 0.02 } else { 0.09 }, 1.0 / 24.0, if i % 20 == 7 { 0.1 } else { 1.0 / 60.0 })) }
    for _ in 0..7 { assert!(!slow.goes(0.03, 1.0 / 24.0, 1.0 / 60.0)) }
    assert!(slow.goes(0.03, 1.0 / 24.0, 1.0 / 60.0));
    // What can't be kept up with goes after three seconds, and one left out each second is too much as well. A jump, or something that is busy now and then,
    // is no reason, nor is anything from before a pause or at another speed.
    let after = |missed: fn(i32) -> f64| {
        let mut one = Smoother::default();
        (1..=60).find(|&i| { one.plays(1.0); one.missed += missed(i); one.goes_for_good() }).unwrap_or(0)
    };
    assert!(after(|_| 4.0) == 3 && after(|i| (i % 2 * 4) as f64) <= 7 && after(|_| 1.0) == 14);
    assert!(after(|i| if i % 7 == 5 { 20.0 } else { 0.0 }) == 0 && after(|i| (i == 9 || i == 10) as i32 as f64) == 0);
    let mut paused = Smoother::default();
    for i in 0..60 { paused.plays(if i % 3 != 0 { 1.0 } else { 0.0 }); paused.missed += 3.0; assert!(!paused.goes_for_good()) }
}

#[test]
fn what_was_too_much_is_tried_again() {
    // Too much at normal speed: again after 30 s, then after a minute. At twice the speed: as soon as that ends, however long it lasts.
    let mut one = Breather::default();
    assert!(!one.ends(1000.0, 1.0));
    one.stop(100.0, 1.0);
    assert!(one.is_on && !one.ends(129.0, 1.0) && !one.ends(110.0, 0.0) && one.ends(131.0, 1.0) && !one.is_on);
    one.stop(200.0, 1.0);
    assert!(!one.ends(231.0, 1.0) && one.ends(261.0, 1.0));
    one.stop(300.0, 2.0);
    assert!(!one.ends(9000.0, 2.0) && !one.ends(9000.0, 0.0) && one.ends(9001.0, 1.5) && !one.is_on);
    one.stop(9100.0, 1.5);
    assert!(!one.ends(9101.0, 2.0) && one.ends(9102.0, 1.0));
    // Half speed is no reason to try again at once.
    one.stop(9200.0, 1.0);
    assert!(!one.ends(9201.0, 0.5) && !one.ends(9229.0, 0.75) && one.ends(9201.0 + 960.0, 0.5));
    one.stop(20000.0, 2.0);
    assert!(one.ends(20001.0, 0.5));
}

/// What Tests/FrameStepTests.swift does with a real player: every press is one picture.
#[test]
fn every_press_is_one_picture() {
    for rate in [24.0, FILM] {
        // Where the film is, and which picture that is. Times are rounded to thousandths of a second.
        let begins = |number: i32| (number as f64 / rate * 1000.0).round() / 1000.0;
        let number = |at: f64| (0..).take_while(|number| begins(*number) <= at).last().unwrap_or(0);
        for start in [2.2, 2.231, 2.2499, 4.0] {
            let (mut now, mut stepped) = (start, None);
            let mut wanted = number(now);
            for way in [1, 1, 1, -1, -1, -1, -1, 1, 5, -3] {
                let to = step_to(way, now, stepped, Some(begins(number(now))), rate, 10.0).unwrap();
                wanted += way;
                assert_eq!(number(to), wanted, "{rate} {start} {way}");
                assert_eq!((to * rate).floor() as i32, wanted);
                (now, stepped) = (to, Some(to));
            }
        }
    }
    // There is none before the first, or after the last.
    assert_eq!(step_to(-1, 0.02, None, Some(0.0), 24.0, 10.0), Some(1.0 / 48.0));
    assert_eq!(step_to(9, 9.9, None, None, 24.0, 10.0), Some(10.0 - 1.0 / 48.0));
    assert!(step_to(0, 1.0, None, None, 24.0, 10.0).is_none() && step_to(1, f64::NAN, None, None, 24.0, 10.0).is_none());
}

#[test]
fn a_watch_goes_by_itself() {
    let watch = Watch::new();
    watch.go_to(5.0, 3);
    let stands = watch.read();
    assert!((stands.at, stands.serial, stands.moves) == (5.0, 3, false));
    watch.set_speed(2.0);
    watch.play(true);
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(watch.lock_to(1.001) && watch.read().at >= 5.04 && watch.read().speed == 2.0);
}
