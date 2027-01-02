use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use pplay_base::AppLanguage;
use pplay_base::exec::{millis, run_until};

use super::*;

/// A film that plays, and keeps how loud it was made.
#[derive(Default)]
struct StandIn { paused: Cell<bool>, fades: RefCell<Vec<f64>> }

impl FilmToStop for StandIn {
    fn is_paused(&self) -> bool { self.paused.get() }
    fn pause(&self) { self.paused.set(true) }
    fn fade(&self, part: f64) { self.fades.borrow_mut().push(part) }
}

fn model(film: &Rc<StandIn>) -> Option<Weak<dyn FilmToStop>> { let film: Rc<dyn FilmToStop> = film.clone(); Some(Rc::downgrade(&film)) }
fn timer(minute: u64, fade: u64) -> Rc<SleepTimer> { SleepTimer::with(Duration::from_millis(minute), Duration::from_millis(fade)) }

async fn wait(is_there: impl Fn() -> bool) {
    for _ in 0..1000 { if is_there() { return } millis(10).await }
    panic!("it never was there");
}

#[test]
fn the_sound_fades_and_the_film_stops() {
    AppLanguage::set("en-GB");
    run_until(async {
        let (film, timer) = (Rc::<StandIn>::default(), timer(20, 100));
        timer.set_model(model(&film));
        timer.set(Some(SleepChoice::Minutes(10)));
        assert!(timer.left.get() == Some(10) && timer.words() == "10 min");
        wait(|| timer.choice.get().is_none()).await;
        assert!(film.paused.get());
        let fades = film.fades.borrow().clone();
        assert_eq!((fades.len(), fades[49], fades[50]), (51, 0.0, 1.0), "the next film can be heard again");
        assert_eq!(timer.words(), "Off");
        assert!(timer.is_asleep.get(), "The room stays dark");
        timer.touched();
        assert!(!timer.is_asleep.get() && timer.choice.get().is_none());
    });
}

#[test]
fn a_touch_while_it_fades_gives_more_time() {
    run_until(async {
        let (film, timer) = (Rc::<StandIn>::default(), timer(100, 900));
        timer.set_model(model(&film));
        timer.touched();
        assert!(timer.choice.get().is_none());
        timer.set(Some(SleepChoice::Minutes(10)));
        wait(|| timer.is_fading.get()).await;
        timer.touched();
        assert!(timer.choice.get() == Some(SleepChoice::Minutes(10)) && timer.left.get() == Some(10) && !timer.is_fading.get());
        assert_eq!(film.fades.borrow().last(), Some(&1.0));
        assert!(!film.paused.get());
        timer.set(None);
    });
}

#[test]
fn it_waits_for_the_next_episode() {
    run_until(async {
        let (film, timer) = (Rc::<StandIn>::default(), timer(1, 10));
        timer.set(Some(SleepChoice::Minutes(10)));
        millis(100).await;
        assert!(timer.choice.get().is_some());
        timer.set_model(model(&film));
        wait(|| timer.choice.get().is_none()).await;
        assert!(film.paused.get());
    });
}

/// The next episode takes over just while the sound fades, and would play on for the whole night.
#[test]
fn it_also_stops_an_episode_that_takes_over_while_it_fades() {
    run_until(async {
        let (film, next, timer) = (Rc::<StandIn>::default(), Rc::<StandIn>::default(), timer(1, 200));
        timer.set_model(model(&film));
        timer.set(Some(SleepChoice::Minutes(10)));
        wait(|| timer.is_fading.get()).await;
        timer.set_model(None);
        millis(700).await;
        timer.set_model(model(&next));
        wait(|| timer.choice.get().is_none()).await;
        assert!(next.paused.get());
    });
}

#[test]
fn at_the_end_nothing_counts() {
    AppLanguage::set("en-GB");
    let timer = SleepTimer::new();
    timer.set(Some(SleepChoice::AtEnd));
    assert!(timer.left.get().is_none() && timer.words() == "At the end");
}
