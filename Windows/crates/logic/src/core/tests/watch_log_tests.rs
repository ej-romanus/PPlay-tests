use crate::core::{CoreCommand, WatchLog};
use crate::player::PlayerReport;
use std::time::{Duration, Instant};

/// Commands can hold a password, so they never say what is in them.
macro_rules! told { ($heard:expr, $expected:expr) => { assert!($heard == $expected) } }

struct Heard { log: WatchLog, began: Instant }

impl Heard {
    fn new(start: f64) -> Heard { Heard::with(start, false) }
    fn with(start: f64, paused: bool) -> Heard { Heard { log: WatchLog::new(start, paused), began: Instant::now() } }

    /// What the core hears from positions at moments, both in seconds.
    fn hear(&mut self, reports: &[(f64, f64)]) -> Vec<CoreCommand> {
        reports.iter().flat_map(|(at, place)| self.at(*at, PlayerReport::Moved { to: *place, of: 5400.0 })).collect()
    }

    fn at(&mut self, at: f64, report: PlayerReport) -> Vec<CoreCommand> { self.log.commands(&report, self.began + Duration::from_secs_f64(at)) }
    fn now(&mut self, report: PlayerReport) -> Vec<CoreCommand> { self.log.commands(&report, Instant::now()) }
}

fn played(position: f64) -> CoreCommand { CoreCommand::Played { position, length: 5400.0 } }
fn skipped(position: f64) -> CoreCommand { CoreCommand::Skipped { position, length: 5400.0 } }
fn paused(paused: bool) -> CoreCommand { CoreCommand::Paused { paused } }
fn closed() -> CoreCommand { CoreCommand::ClosePlayer {} }

#[test]
fn playing_is_told_now_and_then() {
    let mut log = Heard::new(60.0);
    let reports: Vec<_> = (0..=48).map(|at| (f64::from(at) / 4.0, 60.0 + f64::from(at) / 4.0)).collect();
    told!(log.hear(&reports), [played(60.0), paused(false), played(65.0), played(70.0)]);
    told!(log.log.close(), [played(72.0), closed()]);
}

#[test]
fn a_skip_is_not_watched() {
    let mut log = Heard::new(0.0);
    log.hear(&[(0.0, 0.0), (1.0, 1.0)]);
    told!(log.hear(&[(1.25, 11.0)]), [played(1.0), skipped(11.0)]);
    told!(log.hear(&[(1.5, 1.0)]), [skipped(1.0)]);
    assert!(log.hear(&[(1.75, 1.25)]).is_empty());
}

#[test]
fn playing_at_double_speed_is_watched() {
    let mut log = Heard::new(0.0);
    told!(log.hear(&[(0.0, 0.0), (1.0, 2.0), (2.0, 4.0), (3.0, 6.0)]).last(), Some(&played(6.0)));
}

#[test]
fn after_a_stall_a_skip_is_still_a_skip() {
    let mut log = Heard::new(0.0);
    log.hear(&[(0.0, 0.0), (1.0, 1.0)]);
    told!(log.hear(&[(60.0, 1.25), (120.0, 41.0)]), [played(1.25), skipped(41.0)]);
}

#[test]
fn the_credits_are_the_last_tenth() {
    let mut log = Heard::new(0.0);
    assert!(!log.log.is_in_credits());
    log.hear(&[(0.0, 4860.0)]);
    assert!(!log.log.is_in_credits());
    log.hear(&[(0.25, 4861.0)]);
    assert!(log.log.is_in_credits());
}

#[test]
fn an_episode_with_long_credits_is_over_once_they_begin() {
    let mut log = Heard::new(0.0);
    assert!(log.now(PlayerReport::Credits(Some(4500.0))).is_empty());
    log.hear(&[(0.0, 4502.0)]);
    assert!(!log.log.is_in_credits());
    log.hear(&[(5.0, 4506.0)]);
    assert!(log.log.is_in_credits());
    told!(log.log.close(), [played(4506.0), skipped(5399.0), closed()]);
}

#[test]
fn a_long_film_is_not_over_before_its_credits() {
    let mut log = Heard::new(0.0);
    log.now(PlayerReport::Credits(Some(5200.0)));
    log.hear(&[(0.0, 5000.0)]);
    assert!(!log.log.is_in_credits());
    told!(log.log.close(), [skipped(5400.0 * 0.895), closed()]);
    // What the core would do anyway needs no word.
    let mut log = Heard::new(0.0);
    log.now(PlayerReport::Credits(Some(5200.0)));
    log.hear(&[(0.0, 5300.0)]);
    told!(log.log.close(), [closed()]);
}

#[test]
fn a_log_that_starts_paused_says_so() {
    let mut log = Heard::with(0.0, true);
    told!(log.hear(&[(0.0, 0.0)]), [played(0.0), paused(true)]);
}

#[test]
fn opening_at_an_earlier_keyframe_is_a_skip() {
    let mut log = Heard::new(60.0);
    told!(log.hear(&[(0.0, 55.0)]), [played(60.0), paused(false), skipped(55.0)]);
}

#[test]
fn moving_while_paused_is_a_skip() {
    let mut log = Heard::new(0.0);
    log.hear(&[(0.0, 0.0), (1.0, 1.0)]);
    told!(log.at(1.0, PlayerReport::Paused(true)), [played(1.0), paused(true)]);
    assert!(log.at(2.0, PlayerReport::Paused(true)).is_empty());
    told!(log.hear(&[(600.0, 90.0)]), [skipped(90.0)]);
    // The time that it was paused doesn't make the next skip look like playing.
    told!(log.at(900.0, PlayerReport::Paused(false)), [paused(false)]);
    told!(log.hear(&[(900.25, 120.0)]), [skipped(120.0)]);
}

#[test]
fn the_end_is_told_after_the_last_of_it() {
    let mut log = Heard::new(5398.0);
    log.hear(&[(0.0, 5398.0), (2.0, 5400.0)]);
    told!(log.now(PlayerReport::Ended), [played(5400.0), CoreCommand::Ended {}]);
    told!(log.log.close(), [closed()]);
}

#[test]
fn a_failure_stops_the_count_until_it_plays_again() {
    let mut log = Heard::new(0.0);
    log.hear(&[(0.0, 0.0), (2.0, 2.0)]);
    told!(log.now(PlayerReport::Failed), [played(2.0), CoreCommand::Failed {}]);
    told!(log.hear(&[(9.0, 2.0)]), [paused(false)]);
}

#[test]
fn nothing_is_told_before_it_plays() {
    let mut log = Heard::new(60.0);
    assert!(log.now(PlayerReport::Paused(true)).is_empty());
    assert!(log.now(PlayerReport::Paused(false)).is_empty());
    assert!(log.now(PlayerReport::Moved { to: 0.0, of: 0.0 }).is_empty());
    told!(log.log.close(), [closed()]);
}
