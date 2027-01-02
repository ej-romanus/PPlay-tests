//! Pictures of the film for as long as a finger or a pointer is on the timeline, and for the list of chapters. The film is only
//! opened a second time for someone who really looks for a place, and closed again a while later.

use super::{PictureTaker, Scrub};
use pplay_base::exec::sleep;
use pplay_base::{Signal, TaskSlot};
use pplay_draw::Picture;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Where the timeline was let go, with the picture it showed, until the film is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Landing { pub scrub: Scrub, pub picture: Option<Picture> }

type Open = Box<dyn Fn() -> Option<Rc<dyn PictureTaker>>>;

pub struct Previews {
    scrub: Signal<Option<Scrub>>,
    sweep: Signal<Option<Scrub>>,
    glance: Signal<Option<Scrub>>,
    landing: Signal<Option<Landing>>,
    /// By the second they are of.
    pictures: Signal<FxHashMap<i64, Picture>>,
    /// This film has none, or its server wants no second connection.
    is_off: Signal<bool>,

    open: Open,
    times: PreviewTimes,
    taker: RefCell<Option<Rc<dyn PictureTaker>>>,
    is_working: Cell<bool>,
    working: TaskSlot,
    resting: TaskSlot,
    forgiving: TaskSlot,
    /// In the order they came.
    kept: RefCell<Vec<i64>>,
    /// What a list wants, from its top.
    listed: RefCell<Vec<i64>>,
    /// What came since this finger is down.
    fresh: RefCell<FxHashSet<i64>>,
    /// Of these there is none.
    none: RefCell<FxHashSet<i64>>,
    /// How many in a row didn't come.
    missed: Cell<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct PreviewTimes {
    /// A tap on the timeline is over before this.
    pub patience: Duration,
    /// A pointer on its way to somewhere else has left the timeline before this.
    pub glancing: Duration,
    /// How long the film stays open for the next finger.
    pub rest: Duration,
    /// How long it does without, when pictures that used to come stay away.
    pub grudge: Duration,
}

impl Default for PreviewTimes {
    fn default() -> PreviewTimes {
        PreviewTimes { patience: Duration::from_millis(120), glancing: Duration::from_millis(250), rest: Duration::from_secs(30), grudge: Duration::from_secs(20) }
    }
}

const MOST: usize = 60;
/// This close, another picture says where one is, too.
const NEAR: f64 = 30.0;

fn way(second: i64, place: &Scrub) -> f64 { (second as f64 - place.to()).abs() }

impl Previews {
    pub fn new(open: impl Fn() -> Option<Rc<dyn PictureTaker>> + 'static) -> Rc<Previews> { Previews::with(PreviewTimes::default(), open) }

    pub fn with(times: PreviewTimes, open: impl Fn() -> Option<Rc<dyn PictureTaker>> + 'static) -> Rc<Previews> {
        Rc::new(Previews {
            scrub: Signal::default(), sweep: Signal::default(), glance: Signal::default(), landing: Signal::default(), pictures: Signal::default(), is_off: Signal::default(),
            open: Box::new(open), times, taker: RefCell::default(), is_working: Cell::new(false), working: TaskSlot::new(), resting: TaskSlot::new(),
            forgiving: TaskSlot::new(), kept: RefCell::default(), listed: RefCell::default(), fresh: RefCell::default(), none: RefCell::default(), missed: Cell::new(0),
        })
    }

    pub fn scrub(&self) -> Option<Scrub> { self.scrub.get() }
    pub fn set_scrub(self: &Rc<Self>, scrub: Option<Scrub>) {
        let before = self.scrub.peek();
        if scrub == before { return }
        self.scrub.set(scrub);
        if before.is_none() { self.fresh.borrow_mut().clear() }
        self.look();
    }

    /// Where a swipe across the film would take it.
    pub fn sweep(&self) -> Option<Scrub> { self.sweep.get() }
    pub fn set_sweep(self: &Rc<Self>, sweep: Option<Scrub>) {
        let before = self.sweep.peek();
        if sweep == before { return }
        self.sweep.set(sweep);
        if before.is_none() && self.scrub.peek().is_none() { self.fresh.borrow_mut().clear() }
        self.look();
    }

    /// Where a pointer rests on the timeline, before anyone presses.
    pub fn glance(&self) -> Option<Scrub> { self.glance.get() }
    pub fn set_glance(self: &Rc<Self>, glance: Option<Scrub>) {
        let before = self.glance.peek();
        if glance == before { return }
        self.glance.set(glance);
        if before.is_none() && self.scrub.peek().is_none() && self.sweep.peek().is_none() { self.fresh.borrow_mut().clear() }
        self.look();
    }

    pub fn landing(&self) -> Option<Landing> { self.landing.get() }
    pub fn is_off(&self) -> bool { self.is_off.get() }
    pub fn picture(&self, second: i64) -> Option<Picture> { self.pictures.with(|pictures| pictures.get(&second).cloned()) }
    pub fn count(&self) -> usize { self.pictures.with(FxHashMap::len) }

    /// The finger, or else the pointer.
    fn place(&self) -> Option<Scrub> { self.scrub.peek().or_else(|| self.sweep.peek()).or_else(|| self.glance.peek()) }

    /// The picture for one finger. Until it is there, the nearest, but none from far away that an earlier finger left.
    pub fn current(&self) -> Option<Picture> {
        let place = self.scrub.get().or_else(|| self.sweep.get()).or_else(|| self.glance.get())?;
        let wanted = *place.places().first()?;
        self.pictures.with(|pictures| {
            if let Some(picture) = pictures.get(&wanted) { return Some(picture.clone()) }
            let nearer = |one: &&i64, other: &&i64| way(**one, &place).total_cmp(&way(**other, &place));
            if let Some(there) = self.kept.borrow().iter().min_by(nearer) && way(*there, &place) <= NEAR { return pictures.get(there).cloned() }
            self.fresh.borrow().iter().min_by(nearer).and_then(|there| pictures.get(there).cloned())
        })
    }

    /// The finger let go there, and the film is on its way.
    pub fn lands(self: &Rc<Self>, scrub: Scrub) {
        self.set_scrub(Some(scrub));
        let picture = pplay_base::signal::untracked(|| self.current());
        self.landing.set(Some(Landing { scrub, picture }));
    }

    pub fn has_landed(&self) { if self.landing.peek_with(Option::is_some) { self.landing.set(None) } }

    /// For the lines of a list that can be seen, or none once it is gone. Whoever is on the timeline comes first.
    pub fn want(self: &Rc<Self>, places: Vec<i64>) {
        if *self.listed.borrow() == places { return }
        *self.listed.borrow_mut() = places;
        self.look();
    }

    pub fn close(&self) {
        self.working.cancel();
        self.is_working.set(false);
        self.resting.cancel();
        self.forgiving.cancel();
        self.let_go();
        self.has_landed();
        self.is_off.set(true);
    }

    fn wanted(&self) -> Option<i64> {
        self.pictures.peek_with(|pictures| {
            let of_finger = self.place().and_then(|place| place.places().into_iter().find(|second| !pictures.contains_key(second)));
            of_finger.or_else(|| self.listed.borrow().iter().copied().find(|second| !pictures.contains_key(second) && !self.none.borrow().contains(second)))
        })
    }
    fn is_idle(&self) -> bool { self.place().is_none() && self.listed.borrow().is_empty() }
    fn is_held(&self, second: i64) -> bool { self.place().is_some_and(|place| place.places().contains(&second)) }

    fn look(self: &Rc<Self>) {
        if self.is_off.peek() { return }
        if self.is_idle() { return self.come_to_rest() }
        self.resting.cancel();
        if self.is_working.get() || self.wanted().is_none() { return }
        self.is_working.set(true);
        let only_glances = self.scrub.peek().is_none() && self.sweep.peek().is_none() && self.listed.borrow().is_empty();
        let pause = if only_glances { self.times.glancing } else { self.times.patience };
        let this = Rc::downgrade(self);
        self.working.start(async move {
            sleep(pause).await;
            loop {
                let (picture, second) = {
                    let Some(this) = this.upgrade() else { return };
                    let Some(second) = this.wanted().filter(|_| !this.is_off.peek()) else { break };
                    let known = this.taker.borrow().clone();
                    let Some(taker) = known.or_else(|| (this.open)()) else {
                        this.is_off.set(true);
                        break;
                    };
                    let picture = taker.picture(second);
                    *this.taker.borrow_mut() = Some(taker);
                    (picture, second)
                };
                let picture = picture.await;
                let Some(this) = this.upgrade() else { return };
                this.keep(picture, second);
            }
            let Some(this) = this.upgrade() else { return };
            this.is_working.set(false);
            if this.is_idle() { this.come_to_rest() }
        });
    }

    fn keep(self: &Rc<Self>, picture: Option<Picture>, second: i64) {
        let Some(picture) = picture else {
            // The start of a chapter can be a place without one. The next line may still have its own.
            if !self.is_held(second) { self.none.borrow_mut().insert(second); }
            self.missed.set(self.missed.get() + 1);
            if self.missed.get() >= 3 {
                self.is_off.set(true);
                self.let_go();
                // The film has pictures, so it was the connection.
                if !self.kept.borrow().is_empty() { self.forgive() }
            }
            return;
        };
        self.missed.set(0);
        self.kept.borrow_mut().push(second);
        if self.is_held(second) { self.fresh.borrow_mut().insert(second); }
        let gone = if self.kept.borrow().len() > MOST { Some(self.drop_one()) } else { None };
        self.pictures.update(|pictures| {
            pictures.insert(second, picture);
            if let Some(gone) = gone { pictures.remove(&gone); }
        });
    }

    /// The farthest from the finger, but nothing that is wanted now, or it would be fetched again without end. With nobody there, the oldest.
    fn drop_one(&self) -> i64 {
        let (place, mut kept) = (self.place(), self.kept.borrow_mut());
        let far = place.and_then(|place| {
            let (wanted, listed) = (place.places(), self.listed.borrow());
            let free = kept.iter().enumerate().filter(|(_, second)| !wanted.contains(second) && !listed.contains(second));
            free.max_by(|(_, one), (_, other)| way(**one, &place).total_cmp(&way(**other, &place))).map(|(at, _)| at)
        });
        let gone = kept.remove(far.unwrap_or(0));
        self.fresh.borrow_mut().remove(&gone);
        gone
    }

    fn forgive(self: &Rc<Self>) {
        let (this, grudge) = (Rc::downgrade(self), self.times.grudge);
        self.forgiving.start(async move {
            sleep(grudge).await;
            let Some(this) = this.upgrade() else { return };
            this.is_off.set(false);
            this.missed.set(0);
            this.none.borrow_mut().clear();
            this.look();
        });
    }

    fn come_to_rest(self: &Rc<Self>) {
        let (this, rest) = (Rc::downgrade(self), self.times.rest);
        self.resting.start(async move {
            sleep(rest).await;
            if let Some(this) = this.upgrade() { this.let_go() }
        });
    }

    fn let_go(&self) { if let Some(taker) = self.taker.take() { taker.stop() } }
}

impl Drop for Previews { fn drop(&mut self) { self.let_go() } }
