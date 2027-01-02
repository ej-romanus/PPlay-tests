//! The cases and numbers of Tests/TimelineTests.swift.

use super::previews::PreviewTimes;
use super::*;
use crate::core::address;
use crate::platform::Later;
use crate::player::PlayerItem;
use pplay_base::exec::{millis, run_until};
use pplay_base::{Settings, clock};
use pplay_draw::Picture;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

// One finger

fn scrub(reach: i64) -> Scrub { Scrub::new(3600.0, 7200.0, reach) }

#[test]
fn a_finger_on_the_timeline_is_at_that_place() {
    let mut scrub = scrub(2);
    assert!(scrub.stays());
    scrub.moves(175.0, 0.0, 700.0);
    assert!(scrub.to() == 1800.0 && !scrub.is_fine() && !scrub.stays());
    scrub.moves(353.0, 10.0, 700.0);
    assert!(scrub.stays() && scrub.to() == 3600.0);
    scrub.moves(900.0, 0.0, 700.0);
    assert_eq!(scrub.to(), 7200.0);
}

#[test]
fn taking_hold_of_the_knob_moves_nothing() {
    let mut scrub = scrub(2);
    scrub.moves(515.0, 0.0, 1000.0);
    assert_eq!(scrub.to(), 3600.0);
    scrub.moves(615.0, 0.0, 1000.0);
    assert!((scrub.to() - 4320.0).abs() < 0.001);
}

#[test]
fn a_minute_back_is_not_staying() {
    let mut scrub = scrub(2);
    scrub.moves(603.0, 0.0, 1206.0);
    assert!(scrub.stays() && !scrub.has_left());
    scrub.moves(600.0, 0.0, 1206.0);
    assert!(scrub.stays() && scrub.to() == 3600.0);
    scrub.moves(595.0, 0.0, 1206.0);
    assert!(!scrub.stays() && (scrub.to() - 3552.0).abs() < 1.0);
}

#[test]
fn coming_back_stays() {
    let mut scrub = scrub(2);
    scrub.moves(603.0, 0.0, 1206.0);
    scrub.moves(803.0, 0.0, 1206.0);
    assert!(!scrub.stays());
    scrub.moves(607.0, 0.0, 1206.0);
    assert!(scrub.stays() && scrub.has_left() && scrub.to() == 3600.0);
}

#[test]
fn a_swipe_has_its_pictures_closer_together() {
    assert_eq!(Scrub::sweep(1003.0, 7200.0).places(), [1005]);
    assert_eq!(Scrub::sweep(7200.0, 7200.0).places(), [7199]);
}

#[test]
fn above_it_it_goes_picture_by_picture() {
    let mut scrub = scrub(2);
    scrub.moves(175.0, 30.0, 700.0);
    scrub.moves(180.0, 61.0, 700.0);
    assert!(scrub.is_fine() && scrub.to() == 1800.0);
    scrub.moves(221.0, 90.0, 700.0);
    assert_eq!(scrub.to(), 1815.0);
    scrub.moves(100.0, 45.0, 700.0);
    assert!(scrub.is_fine() && scrub.to() == 1770.0);
    scrub.moves(350.0, 39.0, 700.0);
    assert!(!scrub.is_fine() && scrub.to() == 3600.0);
}

#[test]
fn it_stays_within_the_film() {
    let mut scrub = Scrub::new(100.0, 7200.0, 2);
    scrub.moves(1.0, 0.0, 700.0);
    scrub.moves(1.0, 70.0, 700.0);
    scrub.moves(-399.0, 70.0, 700.0);
    assert!(scrub.to() >= 0.0 && scrub.places().iter().all(|place| *place >= 0));
}

#[test]
fn one_step_is_not_staying() {
    let mut scrub = scrub(2);
    scrub.moves(350.0, 0.0, 700.0);
    scrub.moves(350.0, 70.0, 700.0);
    assert!(scrub.stays());
    scrub.moves(390.0, 70.0, 700.0);
    assert!(scrub.to() == 3615.0 && !scrub.stays());
}

#[test]
fn the_middle_comes_first() {
    let mut scrub = scrub(3);
    scrub.moves(176.0, 0.0, 700.0);
    assert_eq!(scrub.places(), [1810]);
    scrub.moves(700.0, 0.0, 700.0);
    assert_eq!(scrub.places(), [7199], "still in the film");
    scrub.moves(175.0, 0.0, 700.0);
    scrub.moves(175.0, 70.0, 700.0);
    assert_eq!(scrub.places(), [1800, 1815, 1785, 1830, 1770, 1845, 1755]);
    assert_eq!(Scrub::new(60.0, 600.0, 2).step(), 5.0);
}

// Its pictures

struct Taker { asked: RefCell<Vec<i64>>, has_pictures: Cell<bool>, stopped: Cell<bool> }

impl PictureTaker for Taker {
    fn picture(&self, second: i64) -> Later<Option<Picture>> {
        self.asked.borrow_mut().push(second);
        let picture = self.has_pictures.get().then(|| Picture::new(1, 1, vec![0; 4]));
        Box::pin(async move { picture })
    }
    fn stop(&self) { self.stopped.set(true) }
}

fn taker() -> Rc<Taker> { Rc::new(Taker { asked: RefCell::default(), has_pictures: Cell::new(true), stopped: Cell::new(false) }) }

fn finger_up(time: f64, lift: f64) -> Option<Scrub> {
    let mut scrub = Scrub::new(0.0, 7200.0, 2);
    scrub.moves(time / 10.0, 0.0, 720.0);
    if lift > 0.0 { scrub.moves(time / 10.0, lift, 720.0) }
    Some(scrub)
}
fn finger(time: f64) -> Option<Scrub> { finger_up(time, 0.0) }

const SOON: PreviewTimes = PreviewTimes { patience: Duration::ZERO, glancing: Duration::from_millis(250), rest: Duration::from_secs(30), grudge: Duration::from_secs(20) };
const BRIEF: PreviewTimes = PreviewTimes { rest: Duration::from_millis(50), ..SOON };

fn previews(taker: &Rc<Taker>, times: PreviewTimes) -> Rc<Previews> {
    let taker = taker.clone();
    Previews::with(times, move || Some(taker.clone()))
}

#[track_caller]
fn wait(is_there: impl Fn() -> bool + 'static) {
    let end = clock::now() + Duration::from_secs(4);
    let came = run_until(async move {
        while !is_there() {
            if clock::now() > end { return false }
            millis(5).await;
        }
        true
    });
    assert!(came);
}
fn rest(time: u64) { run_until(async move { millis(time).await }) }

/// A test on what both have, without words about their clones.
macro_rules! until { ($($name:ident),+ => $test:expr) => {{ $(let $name = $name.clone();)+ wait(move || $test) }}; }

#[test]
fn the_film_opens_once_for_all_pictures() {
    let (taker, opened) = (taker(), Rc::new(Cell::new(0)));
    let (one, count) = (taker.clone(), opened.clone());
    let previews = Previews::with(BRIEF, move || { count.set(count.get() + 1); Some(one.clone()) });
    previews.set_scrub(finger(1000.0));
    until!(previews => previews.current().is_some());
    previews.set_scrub(finger(1003.0));
    previews.set_scrub(finger_up(2000.0, 70.0));
    until!(previews => previews.count() == 6);
    assert_eq!(*taker.asked.borrow(), [1000, 2000, 2015, 1985, 2030, 1970]);
    assert!(opened.get() == 1 && !taker.stopped.get());
    previews.set_scrub(None);
    until!(taker => taker.stopped.get());
    assert_eq!(previews.count(), 6);
    previews.set_scrub(finger(3000.0));
    assert!(previews.current().is_none(), "not the picture of the last time");
    until!(opened => opened.get() == 2);
    previews.close();
}

#[test]
fn the_nearest_picture_comes_first() {
    let taker = taker();
    let previews = previews(&taker, SOON);
    previews.set_scrub(finger(600.0));
    until!(previews => previews.picture(600).is_some());
    previews.set_scrub(finger(2400.0));
    until!(previews => previews.picture(2400).is_some());
    previews.set_scrub(finger(1600.0));
    assert!(previews.current().is_some() && previews.current() == previews.picture(2400), "from far away, but this finger saw it");
    previews.set_scrub(None);
    taker.has_pictures.set(false);
    previews.set_scrub(finger(1500.0));
    assert!(previews.current().is_none(), "an earlier finger saw them");
    previews.set_scrub(finger(620.0));
    assert!(previews.current().is_some() && previews.current() == previews.picture(600));
    previews.close();
}

#[test]
fn the_farthest_pictures_go() {
    let previews = previews(&taker(), SOON);
    previews.want((0..60).map(|place| place * 100).collect());
    until!(previews => previews.count() == 60);
    previews.want(Vec::new());
    previews.set_scrub(finger(7000.0));
    until!(previews => previews.picture(7000).is_some());
    assert!(previews.count() == 60 && previews.picture(0).is_none() && previews.picture(100).is_some());
    previews.close();
}

#[test]
fn a_place_is_kept_until_the_film_is_there() {
    let previews = previews(&taker(), SOON);
    previews.set_scrub(finger(1000.0));
    until!(previews => previews.current().is_some());
    previews.lands(finger(1000.0).unwrap());
    previews.set_scrub(None);
    assert!(previews.landing().is_some_and(|landing| landing.scrub.to() == 1000.0 && landing.picture.is_some()));
    previews.has_landed();
    assert!(previews.landing().is_none());
    previews.close();
}

#[test]
fn a_tap_opens_nothing() {
    let previews = Previews::with(PreviewTimes { patience: Duration::from_millis(60), ..SOON }, || panic!("opened"));
    previews.set_scrub(finger(1000.0));
    previews.set_scrub(None);
    rest(150);
    assert!(previews.count() == 0 && !previews.is_off());
    previews.close();
}

#[test]
fn it_gives_up_on_a_film_without_pictures() {
    let taker = taker();
    taker.has_pictures.set(false);
    let one = previews(&taker, SOON);
    one.set_scrub(finger(1000.0));
    until!(one => one.is_off());
    assert!(taker.asked.borrow().len() == 3 && taker.stopped.get());
    let torrent = Previews::with(SOON, || None);
    torrent.set_scrub(finger(1000.0));
    until!(torrent => torrent.is_off());
}

#[test]
fn a_broken_connection_is_forgiven() {
    let taker = taker();
    let previews = previews(&taker, PreviewTimes { grudge: Duration::from_millis(50), ..SOON });
    previews.set_scrub(finger(1000.0));
    until!(previews => previews.current().is_some());
    taker.has_pictures.set(false);
    previews.set_scrub(finger(2000.0));
    until!(previews => previews.is_off());
    taker.has_pictures.set(true);
    until!(previews => !previews.is_off() && previews.picture(2000).is_some());
    previews.close();
    rest(100);
    assert!(previews.is_off());
}

#[test]
fn a_pointer_sees_it_before_anyone_presses() {
    let taker = taker();
    let previews = previews(&taker, BRIEF);
    previews.set_glance(Some(Scrub::at(100.0, 720.0, 7200.0)));
    assert_eq!(previews.glance().map(|glance| glance.to()), Some(1000.0));
    until!(previews => previews.current().is_some());
    assert!(previews.scrub().is_none());
    // The finger that presses has the say.
    previews.set_scrub(finger(3000.0));
    until!(taker => *taker.asked.borrow() == [1000, 3000]);
    previews.set_scrub(None);
    assert!(!taker.stopped.get());
    previews.set_glance(None);
    until!(taker => taker.stopped.get());
    previews.close();
}

#[test]
fn a_pointer_on_its_way_opens_nothing() {
    let previews = Previews::with(PreviewTimes { glancing: Duration::from_millis(60), ..SOON }, || panic!("opened"));
    previews.set_glance(Some(Scrub::at(100.0, 720.0, 7200.0)));
    previews.set_glance(None);
    rest(150);
    assert!(!previews.is_off());
    previews.close();
}

#[test]
fn a_list_gets_its_pictures_after_the_finger() {
    let taker = taker();
    let previews = previews(&taker, BRIEF);
    previews.want(vec![10, 20, 30]);
    previews.set_scrub(finger(1000.0));
    until!(previews => previews.count() == 4);
    assert_eq!(*taker.asked.borrow(), [1000, 10, 20, 30]);
    previews.set_scrub(None);
    assert!(!taker.stopped.get());
    previews.want(Vec::new());
    until!(taker => taker.stopped.get());
    previews.close();
}

#[test]
fn a_place_without_a_picture_is_asked_once() {
    let taker = taker();
    taker.has_pictures.set(false);
    let previews = previews(&taker, SOON);
    previews.want(vec![10, 20]);
    until!(taker => *taker.asked.borrow() == [10, 20]);
    rest(50);
    assert!(*taker.asked.borrow() == [10, 20] && !previews.is_off());
    previews.close();
}

#[test]
fn only_links_and_files_have_pictures() {
    Settings::alone();
    let has = |text: &str| FilmPictures::has(&PlayerItem::new(address(text).unwrap(), ""));
    assert!(has("https://example.com/a.mkv") && has("file:///tmp/a.mkv"));
    assert!(!has("https://example.com/live.m3u8") && !has("rtsp://example.com/a"));
}
