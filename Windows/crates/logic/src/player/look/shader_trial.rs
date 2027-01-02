//! Finds the most work of Anime4K's sizes that this device keeps up with, by showing the film with each for a few seconds.

use super::{PictureLoad, PictureLook, PicturePreset, PictureState, ShaderSet, Surroundings};
use pplay_base::{Settings, Signal, exec, tr};
use std::cell::Cell;
use std::time::Duration;

/// One second of the film.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrialSecond {
    /// How much of the time between two pictures it takes to draw one. `None` where that isn't known.
    pub share: Option<f64>,
    pub skipped: i64,
    /// The player went to lighter shaders by itself, or took them away.
    pub gave_up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrialStep {
    GoOn,
    /// The size to show next.
    Next(usize),
    /// The best one, or `None` if none runs well.
    Done(Option<usize>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShaderTrial { size: usize, best: Option<usize>, seconds: u32, bad: u32 }

/// Fast, Fine, Detail and Max.
const SIZES: usize = 4;
const KEY: &str = "Anime4KTrial";

impl ShaderTrial {
    pub const LENGTH: u32 = 8;

    pub fn size(&self) -> usize { self.size }
    pub fn best(&self) -> Option<usize> { self.best }

    /// How far the whole test is, from 0 to 1.
    pub fn part(&self) -> f64 { ((self.size as f64 + self.seconds as f64 / ShaderTrial::LENGTH as f64) / SIZES as f64).min(1.0) }

    pub fn count(&mut self, second: TrialSecond) -> TrialStep {
        self.seconds += 1;
        // The first pictures of any shader are slow.
        if second.gave_up { self.bad = 2 } else if self.seconds > 2 && (second.skipped > 0 || second.share.unwrap_or(0.0) > 0.85) { self.bad += 1 }
        if self.seconds < ShaderTrial::LENGTH && self.bad <= 1 { return TrialStep::GoOn }
        if self.bad > 1 { return TrialStep::Done(self.best) }
        self.best = Some(self.size);
        if self.size >= SIZES - 1 { return TrialStep::Done(self.best) }
        (self.size, self.seconds, self.bad) = (self.size + 1, 0, 0);
        TrialStep::Next(self.size)
    }

    /// What came of the last one. It is the device that counts, so it is worth knowing for other films too.
    pub fn last() -> Option<usize> { Settings::int(KEY).and_then(|size| usize::try_from(size).ok()).filter(|size| *size < SIZES) }
    pub fn set_last(size: Option<usize>) { match size { Some(size) => Settings::set(KEY, size as i64), None => Settings::remove(KEY) } }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TrialState {
    Testing { size: usize, part: f64 },
    Found(Option<usize>),
    /// Nothing was found out, and why.
    Stopped(String),
}

/// What the test needs of the player.
pub trait TrialFilm {
    /// What the viewer chose for this film.
    fn picture(&self) -> PictureLook;
    fn set_picture(&self, look: PictureLook);
    /// Shows it so without keeping it, or as it was chosen with `None`.
    fn try_picture(&self, look: Option<PictureLook>);
    fn picture_state(&self) -> PictureState;
    fn picture_load(&self) -> Option<PictureLoad>;
    fn refresh_info(&self);
    /// It is open and can play.
    fn is_ready(&self) -> bool;
    fn is_paused(&self) -> bool;
    fn resume(&self);
    fn is_buffering(&self) -> bool;
    fn is_in_4k(&self) -> bool;
    fn is_anime(&self) -> bool;
    /// PPlay's network for anime draws it.
    fn upscales_anime(&self) -> bool;
}

/// Runs the test with the film that plays.
pub struct ShaderTrialRun { pub state: Signal<TrialState>, is_running: Cell<bool> }

impl Default for ShaderTrialRun {
    fn default() -> ShaderTrialRun { ShaderTrialRun { state: Signal::new(TrialState::Testing { size: 0, part: 0.0 }), is_running: Cell::new(false) } }
}

/// Shows the film as before when the test ends in any way but its own.
struct Trying<'a> { run: &'a ShaderTrialRun, film: Option<&'a dyn TrialFilm> }

impl Drop for Trying<'_> {
    fn drop(&mut self) {
        self.run.is_running.set(false);
        if let Some(film) = self.film { film.try_picture(None) }
    }
}

impl ShaderTrialRun {
    /// Until it is done, or until its task is dropped. Then the film is shown as before.
    /// - `every`: a second, but for tests.
    pub async fn run(&self, film: &dyn TrialFilm, soft: bool, every: Duration) {
        if self.is_running.replace(true) { return }
        let mut trying = Trying { run: self, film: None };
        if let Some(why) = obstacle(film) {
            self.state.set(TrialState::Stopped(why));
            return;
        }
        let before = film.picture();
        let (mut trial, mut skipped, mut waited) = (ShaderTrial::default(), film.picture_load().map_or(0, |load| load.skipped), 0);
        self.state.set(TrialState::Testing { size: 0, part: 0.0 });
        trying.film = Some(film);
        film.try_picture(Some(with(&before, 0, soft)));
        if film.is_paused() { film.resume() }
        let result = loop {
            exec::sleep(every).await;
            // The viewer chose something else meanwhile.
            if film.picture() != before {
                trying.film = None;
                return;
            }
            film.refresh_info();
            if let Some(why) = obstacle(film) { break TrialState::Stopped(why) }
            // While the film waits or the shaders are made ready, nothing can be said about them.
            let now = if film.is_paused() || film.is_buffering() { None } else { second(film, skipped) };
            let Some(now) = now else {
                waited += 1;
                if waited > 30 { break TrialState::Stopped(tr!("The film didn’t play long enough to tell.")) }
                continue;
            };
            waited = 0;
            skipped = film.picture_load().map_or(skipped, |load| load.skipped);
            match trial.count(now) {
                TrialStep::GoOn => {}
                TrialStep::Next(size) => film.try_picture(Some(with(&before, size, soft))),
                TrialStep::Done(best) => break TrialState::Found(best),
            }
            self.state.set(TrialState::Testing { size: trial.size, part: trial.part() });
        };
        if let TrialState::Found(best) = result {
            ShaderTrial::set_last(best);
            if let Some(best) = best {
                trying.film = None;
                film.set_picture(with(&before, best, soft));
            }
        }
        drop(trying);
        self.state.set(result);
    }
}

fn with(before: &PictureLook, size: usize, soft: bool) -> PictureLook {
    PictureLook { preset: Some(PicturePreset::Own), shaders: Some(ShaderSet::anime_4k(size, soft)), ..before.clone() }
}

fn second(film: &dyn TrialFilm, skipped: i64) -> Option<TrialSecond> {
    match film.picture_state() {
        PictureState::Lighter(_) | PictureState::WithoutBetweens(_) | PictureState::TooMuch | PictureState::Stopped(_) =>
            Some(TrialSecond { gave_up: true, ..TrialSecond::default() }),
        PictureState::Preparing(_) | PictureState::Plain | PictureState::LeftAlone { .. } | PictureState::Elsewhere(_) => None,
        // It begins to count again when it begins to draw again.
        PictureState::Working(_) =>
            film.picture_load().map(|load| TrialSecond { share: Some(load.milliseconds / load.limit.max(1.0)), skipped: (load.skipped - skipped).max(0), gave_up: false }),
    }
}

/// Why it can't run now.
fn obstacle(film: &dyn TrialFilm) -> Option<String> {
    if !film.is_ready() { return Some(tr!("Start a film or an episode first.")) }
    if Surroundings::now().is_hot { return Some(tr!("This device is too warm to tell. Try again when it has cooled down.")) }
    if let PictureState::Elsewhere(why) = film.picture_state() { return Some(if why.is_empty() { tr!("The film has to be on this screen.") } else { why }) }
    if film.is_in_4k() { return Some(tr!("Films in 4K need no Anime4K. Play something smaller first.")) }
    if !film.upscales_anime() { return None }
    Some(if film.is_anime() { tr!("“Upscale anime” is on, so this film gets no Anime4K. Turn it off under Picture first.") }
         else { tr!("“Upscale cartoon” is on, so this film gets no Anime4K. Turn it off under Picture first.") })
}
