//! Shows each picture of a film at its time. See `docs/engine.md`.
//!
//! - [`pace`]: which picture comes at which refresh. Only numbers.
//! - [`run`]: what happens from one picture to the next.
//! - [`screen`]: where the film goes in its window, and a screen that only counts.
//! - [`matching`]: which rate of the display fits a film.
//! - `windows`: the film's plane, the display, and what the thread sleeps with.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use pplay_reel::{Fault, Frame, Lane, Serial, held};
use smallvec::SmallVec;

pub mod bell;
pub mod matching;
pub mod pace;
pub mod run;
pub mod screen;
pub mod seen;
#[cfg(windows)]
pub mod windows;

pub use run::{Film, HOLDS, News, Report, Screen, Shown};
#[cfg(windows)]
pub use windows::{Fresh, Home, Paint, Target, Way};
pub use screen::Fit;

/// What goes to the showing thread. Nobody waits for it: it takes all at once.
pub(crate) struct Orders<C> { list: Mutex<SmallVec<[run::Order<C>; 8]>>, refreshes: Mutex<SmallVec<[Instant; 8]>>, is_over: AtomicBool, pub bell: Arc<bell::Bell> }
impl<C> Orders<C> {
    fn new(bell: Arc<bell::Bell>) -> Orders<C> { Orders { list: Default::default(), refreshes: Default::default(), is_over: AtomicBool::new(false), bell } }
    fn give(&self, order: run::Order<C>) { held(&self.list).push(order); self.bell.ring() }
    /// Returns whether it is over.
    pub fn take(&self, to: &mut SmallVec<[run::Order<C>; 8]>) -> bool { std::mem::swap(to, &mut held(&self.list)); self.is_over.load(Ordering::Acquire) }
    pub fn refreshes(&self) -> SmallVec<[Instant; 8]> { std::mem::take(&mut held(&self.refreshes)) }
    #[cfg(windows)]
    pub fn watched(&self, at: Instant) { held(&self.refreshes).push(at); self.bell.ring() }
}

/// Gives pictures to a lane and wakes the showing thread when it waits for one. For the thread that decodes.
#[derive(Clone)]
pub struct Feed { lane: Lane<Arc<Frame>>, bell: Arc<bell::Bell> }
impl Feed {
    pub fn give(&self, frame: Arc<Frame>) -> Result<(), Fault> { self.lane.give(frame.serial, frame)?; self.bell.feed(); Ok(()) }
    pub fn end(&self, serial: Serial) { self.lane.end(serial); self.bell.feed() }
}

/// The showing thread. It goes, and everything that it changed on the computer is put back, when this is dropped.
pub struct Show<S: Screen> { orders: Arc<Orders<S::Change>>, board: Arc<Mutex<Report>>, thread: Option<std::thread::JoinHandle<()>> }
impl<S: Screen + 'static> Show<S> {
    /// - `make`: makes the screen, on the showing thread.
    /// - `tell`: is called on that thread, so it must not wait for anything.
    fn start(make: impl FnOnce(&Arc<Orders<S::Change>>, pace::Epoch) -> S + Send + 'static, tell: impl FnMut(News) + Send + 'static,
             sleep: impl FnMut(&mut S, &bell::Bell, run::Wait) + Send + 'static) -> std::io::Result<Show<S>> {
        let bell = Arc::new(bell::Bell::new());
        let (orders, board) = (Arc::new(Orders::new(bell.clone())), Arc::new(Mutex::new(Report::default())));
        let thread = std::thread::Builder::new().name("PPlay shows".into()).spawn({
            let (orders, board) = (orders.clone(), board.clone());
            move || {
                let epoch = pace::Epoch(Instant::now());
                let screen = make(&orders, epoch);
                run::stand(run::Stand::new(screen, epoch, bell, board, Box::new(tell)), &orders, sleep);
            }
        })?;
        Ok(Show { orders, board, thread: Some(thread) })
    }

    /// The film that is to be shown from now on, or none.
    pub fn set_film(&self, film: Option<Film>) { self.orders.give(run::Order::Film(film)) }
    /// For whoever decodes, into the same lane as [`Film::pictures`].
    pub fn feed(&self, lane: &Lane<Arc<Frame>>) -> Feed { Feed { lane: lane.clone(), bell: self.orders.bell.clone() } }
    /// Look again: the clock goes on, stands, or is another one. Costs next to nothing, from any thread. Whoever hears that the sound begins or flows again
    /// rings, and the first picture comes on time.
    pub fn ring(&self) { self.orders.bell.ring() }
    /// The same for keeping.
    pub fn bell(&self) -> Arc<bell::Bell> { self.orders.bell.clone() }
    pub fn play(&self, plays: bool) { self.orders.give(run::Order::Play(plays)) }
    /// Nobody can see the window.
    pub fn hide(&self, hides: bool) { self.orders.give(run::Order::Hide(hides)) }
    /// So many pictures on while the film is paused, at once and without a jump. [`News::Stepped`] tells where that is. The sound has to go there before the film
    /// plays on. Back, and for more than what is decoded already, it is a jump to [`pace::step_to`].
    pub fn step(&self, pictures: u32) { self.orders.give(run::Order::Step(pictures)) }
    /// Something about the picture is different that the painter knows of, such as a look that is compiled now.
    pub fn again(&self) { self.orders.give(run::Order::Again) }
    /// There are other words, also for a picture that stands still.
    pub fn words_changed(&self) { self.orders.give(run::Order::Words) }
    /// Is told of each picture once it came to the display, on the showing thread. For measuring: [`Show::report`] has what the app needs.
    pub fn watch(&self, watches: impl FnMut(Shown) + Send + 'static) { self.orders.give(run::Order::Watch(Some(Box::new(watches)))) }
    pub fn change(&self, change: S::Change) { self.orders.give(run::Order::Change(change)) }
    /// How it goes. From any thread.
    pub fn report(&self) -> Report { *held(&self.board) }
}
impl<S: Screen> Drop for Show<S> {
    fn drop(&mut self) {
        self.orders.is_over.store(true, Ordering::Release);
        self.orders.bell.ring();
        let Some(thread) = self.thread.take() else { return };
        #[cfg(windows)]
        if windows::sleep::was_killed(&thread) { return std::mem::forget(thread) }
        if thread.join().is_err() { log::error!("the showing thread broke") }
    }
}
