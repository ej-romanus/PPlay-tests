//! Stops the film for someone who falls asleep.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use pplay_base::exec::millis;
use pplay_base::{Signal, TaskSlot, clock, sleep, tr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SleepChoice {
    Minutes(i64),
    /// When the film or episode is over. Nothing starts after it.
    AtEnd,
}

/// What the timer does with the player's model.
pub trait FilmToStop {
    fn is_paused(&self) -> bool;
    fn pause(&self);
    /// How much of the sound is left, from 1 to 0.
    fn fade(&self, part: f64);
}

/// Stops the film for someone who falls asleep. It goes on through every episode, and counts while a film is paused too.
pub struct SleepTimer {
    pub choice: Signal<Option<SleepChoice>>,
    /// Whole minutes until the film stops.
    pub left: Signal<Option<i64>>,
    /// The sound goes away. A touch gives ten more minutes.
    pub is_fading: Signal<bool>,
    /// It has stopped the film, so nothing lights up the room until someone touches the screen.
    pub is_asleep: Signal<bool>,
    model: RefCell<Option<Weak<dyn FilmToStop>>>,
    counting: TaskSlot,
    minute: Duration,
    fade: Duration,
}

impl SleepTimer {
    pub const CHOICES: [SleepChoice; 6] = [
        SleepChoice::Minutes(10), SleepChoice::Minutes(20), SleepChoice::Minutes(30), SleepChoice::Minutes(45), SleepChoice::Minutes(60), SleepChoice::AtEnd,
    ];

    pub fn new() -> Rc<SleepTimer> { SleepTimer::with(Duration::from_secs(60), Duration::from_secs(10)) }

    pub fn with(minute: Duration, fade: Duration) -> Rc<SleepTimer> {
        Rc::new(SleepTimer {
            choice: Signal::default(), left: Signal::default(), is_fading: Signal::default(), is_asleep: Signal::default(), model: RefCell::new(None),
            counting: TaskSlot::new(), minute, fade,
        })
    }

    /// What plays now, and nothing between two episodes.
    pub fn set_model(&self, model: Option<Weak<dyn FilmToStop>>) { *self.model.borrow_mut() = model }

    fn model(&self) -> Option<Rc<dyn FilmToStop>> { self.model.borrow().as_ref()?.upgrade() }

    /// `None` turns it off.
    pub fn set(self: &Rc<Self>, choice: Option<SleepChoice>) {
        self.counting.cancel();
        if self.is_fading.peek() && let Some(model) = self.model() { model.fade(1.0) }
        self.choice.set(choice);
        self.is_fading.set(false);
        if choice.is_some() { self.is_asleep.set(false) }
        let Some(SleepChoice::Minutes(minutes)) = choice else { return self.left.set(None) };
        self.left.set(Some(minutes));
        let (this, end) = (Rc::downgrade(self), clock::now() + self.minute * minutes.max(0) as u32);
        self.counting.start(async move { let _ = count(this, end).await; });
    }

    /// Someone is awake.
    pub fn touched(self: &Rc<Self>) {
        if self.is_fading.peek() { self.set(Some(SleepChoice::Minutes(10))) }
        self.is_asleep.set(false);
    }

    /// The film was the last one for tonight.
    pub fn falls_asleep(self: &Rc<Self>) {
        self.set(None);
        self.is_asleep.set(true);
    }

    /// What the menu says about it.
    pub fn words(&self) -> String {
        match self.choice.get() {
            None => tr!("Off"),
            Some(SleepChoice::AtEnd) => tr!("At the end"),
            Some(SleepChoice::Minutes(_)) => tr!("%@ min", self.left.get().unwrap_or(0)),
        }
    }
}

/// Between two episodes there is nothing to stop yet. `None` if the timer is gone.
async fn film(this: &Weak<SleepTimer>) -> Option<Rc<dyn FilmToStop>> {
    loop {
        if let Some(model) = this.upgrade()?.model() { return Some(model) }
        millis(200).await;
    }
}

/// It ends where it waits when the timer is set anew. `None` if the timer is gone.
async fn count(this: Weak<SleepTimer>, end: Instant) -> Option<()> {
    let (minute, fade) = { let this = this.upgrade()?; (this.minute, this.fade) };
    loop {
        let until = end.saturating_duration_since(clock::now());
        let rest = until.saturating_sub(fade);
        if rest.is_zero() { break }
        let minutes = (until.as_secs_f64() / minute.as_secs_f64()).ceil() as i64;
        this.upgrade()?.left.set(Some(minutes));
        // Until the next whole minute.
        sleep(rest.min(until.saturating_sub(minute * (minutes - 1).max(0) as u32) + Duration::from_millis(5))).await;
    }
    if !film(&this).await?.is_paused() {
        this.upgrade()?.is_fading.set(true);
        for step in 1..=50 {
            if let Some(model) = this.upgrade()?.model() { model.fade(1.0 - f64::from(step) / 50.0) }
            sleep(fade / 50).await;
        }
    }
    // The next one can have taken over meanwhile, or another source, and would play on for the whole night.
    film(&this).await?.pause();
    // The sound that was on its way is still quiet.
    millis(300).await;
    this.upgrade()?.falls_asleep();
    Some(())
}
