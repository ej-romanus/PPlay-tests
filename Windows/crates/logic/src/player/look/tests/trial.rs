use super::*;
use pplay_base::exec::{millis, run_until, spawn};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

fn share(share: f64) -> TrialSecond { TrialSecond { share: Some(share), ..TrialSecond::default() } }

fn answer(seconds: impl Fn(usize) -> TrialSecond) -> Option<usize> {
    let mut trial = ShaderTrial::default();
    loop {
        if let TrialStep::Done(best) = trial.count(seconds(trial.size())) { return best }
    }
}

#[test]
fn finds_the_most_that_runs_well() {
    assert_eq!(answer(|_| share(0.3)), Some(3));
    assert_eq!(answer(|size| share(0.3 * (size + 1) as f64)), Some(1));
    assert_eq!(answer(|size| TrialSecond { skipped: if size == 3 { 2 } else { 0 }, ..share(0.3) }), Some(2));
    assert_eq!(answer(|size| TrialSecond { gave_up: size == 2, ..TrialSecond::default() }), Some(1));
    assert_eq!(answer(|_| TrialSecond { gave_up: true, ..TrialSecond::default() }), None);
    assert_eq!(answer(|_| share(2.0)), None);
}

#[test]
fn the_first_pictures_are_slow_for_everyone() {
    let mut trial = ShaderTrial::default();
    for _ in 0..2 { assert_eq!(trial.count(TrialSecond { skipped: 9, ..share(3.0) }), TrialStep::GoOn) }
    assert_eq!(trial.count(share(0.9)), TrialStep::GoOn, "one bad second is no reason either");
    for _ in 3..7 { assert_eq!(trial.count(share(0.2)), TrialStep::GoOn) }
    assert!(trial.count(share(0.2)) == TrialStep::Next(1) && trial.size() == 1 && trial.part() == 0.25);
}

/// A film for which the shaders take that much time for each size.
struct Playing { chosen: RefCell<PictureLook>, tried: RefCell<Vec<Option<PictureLook>>>, is_paused: Cell<bool>, share: fn(usize) -> f64 }

impl Playing {
    fn new(share: fn(usize) -> f64) -> Rc<Playing> {
        Rc::new(Playing { chosen: RefCell::new(preset(PicturePreset::Film)), tried: RefCell::default(), is_paused: Cell::new(true), share })
    }

    fn size(&self) -> usize {
        let tried = self.tried.borrow();
        let files = tried.last().cloned().flatten().and_then(|look| look.shaders).unwrap_or_default();
        (0..4).find(|size| ShaderSet::anime_4k(*size, false) == files).unwrap_or(0)
    }
}

impl TrialFilm for Playing {
    fn picture(&self) -> PictureLook { self.chosen.borrow().clone() }
    fn set_picture(&self, look: PictureLook) { self.chosen.replace(look); }
    fn try_picture(&self, look: Option<PictureLook>) { self.tried.borrow_mut().push(look) }
    fn picture_state(&self) -> PictureState { PictureState::Working(vec![]) }
    fn picture_load(&self) -> Option<PictureLoad> { Some(PictureLoad { milliseconds: 40.0 * (self.share)(self.size()), limit: 40.0, ..PictureLoad::default() }) }
    fn refresh_info(&self) {}
    fn is_ready(&self) -> bool { true }
    fn is_paused(&self) -> bool { self.is_paused.get() }
    fn resume(&self) { self.is_paused.set(false) }
    fn is_buffering(&self) -> bool { false }
    fn is_in_4k(&self) -> bool { false }
    fn is_anime(&self) -> bool { false }
    fn upscales_anime(&self) -> bool { false }
}

#[test]
fn the_test_finds_the_most_that_runs_well() {
    world(0.0);
    let film = Playing::new(|size| if size > 2 { 1.2 } else { 0.4 });
    let (run, playing) = (Rc::new(ShaderTrialRun::default()), film.clone());
    let running = run.clone();
    run_until(async move { running.run(&*playing, false, Duration::from_millis(1)).await });
    assert_eq!(run.state.peek(), TrialState::Found(Some(2)));
    assert_eq!(ShaderTrial::last(), Some(2));
    assert!(!film.is_paused.get());
    assert_eq!(film.chosen.borrow().shaders, Some(ShaderSet::anime_4k(2, false)));
    assert_eq!(film.chosen.borrow().preset, Some(PicturePreset::Own));
}

#[test]
fn a_stopped_test_leaves_the_film_as_it_was() {
    world(0.0);
    let (film, run) = (Playing::new(|_| 0.4), Rc::new(ShaderTrialRun::default()));
    let (playing, running, seen) = (film.clone(), run.clone(), film.clone());
    run_until(async move {
        let task = spawn(async move { running.run(&*playing, false, Duration::from_millis(1)).await });
        while seen.tried.borrow().len() < 2 { millis(1).await }
        task.cancel();
        millis(3).await;
    });
    assert!(film.tried.borrow().last().unwrap().is_none() && *film.chosen.borrow() == preset(PicturePreset::Film) && ShaderTrial::last().is_none());
}

#[test]
fn says_why_it_cant_run() {
    world(0.0);
    Surroundings { is_hot: true, ..Surroundings::now() }.tell();
    let (film, run) = (Playing::new(|_| 0.4), Rc::new(ShaderTrialRun::default()));
    let (playing, running) = (film.clone(), run.clone());
    run_until(async move { running.run(&*playing, false, Duration::from_millis(1)).await });
    assert!(matches!(run.state.peek(), TrialState::Stopped(why) if why.starts_with("This device is too warm")) && film.tried.borrow().is_empty());
}
