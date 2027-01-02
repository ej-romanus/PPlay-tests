//! Values that know who read them.
//!
//! A [`Signal`] owns a value, and goes with whatever holds it: it is for the properties of stores and models, where Swift has
//! `@Observable`. A [`State`] is a small handle to one, which can be copied into as many closures as one likes: a view gets its own
//! from `cx.state(…)`, where Swift has `@State`, and every signal gives one.
//!
//! Whoever reads a value while something watches, such as a view that is being built, is told when it changes. All of this lives on
//! the window's thread.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

use rustc_hash::FxHashMap;

/// Someone who wants to know when what it read has changed.
pub trait Watcher {
    /// Something it read has changed. Called for each change, so it should only make a note.
    fn changed(&self);
}

struct Slot {
    age: u32,
    value: Option<Rc<dyn Any>>,
    /// Who read it, and in which of their rounds. A note from an earlier round counts no more.
    readers: FxHashMap<u32, u32>,
}

struct Seat {
    watcher: Option<Rc<dyn Watcher>>,
    round: u32,
}

#[derive(Default)]
struct Board {
    slots: RefCell<Vec<Slot>>,
    free: RefCell<Vec<u32>>,
    seats: RefCell<Vec<Seat>>,
    free_seats: RefCell<Vec<u32>>,
    /// Who reads at the moment.
    reading: Cell<Option<(u32, u32)>>,
}

thread_local! { static BOARD: Board = Board::default(); }

/// A watcher's place. It is taken away with [`Watch::drop`].
pub struct Watch { seat: u32 }

impl Watch {
    pub fn new(watcher: Rc<dyn Watcher>) -> Watch {
        BOARD.with(|board| {
            let mut seats = board.seats.borrow_mut();
            let seat = board.free_seats.borrow_mut().pop();
            let seat = match seat {
                Some(seat) => { seats[seat as usize].watcher = Some(watcher); seat }
                None => { seats.push(Seat { watcher: Some(watcher), round: 0 }); seats.len() as u32 - 1 }
            };
            Watch { seat }
        })
    }

    /// Runs something, and notes every value it reads. What was read in the round before is forgotten.
    pub fn read<R>(&self, work: impl FnOnce() -> R) -> R {
        let round = BOARD.with(|board| {
            let mut seats = board.seats.borrow_mut();
            let seat = &mut seats[self.seat as usize];
            seat.round = seat.round.wrapping_add(1);
            seat.round
        });
        let _before = Reading::start(Some((self.seat, round)));
        work()
    }

    /// As [`Watch::read`], and what was read before still counts.
    pub fn read_more<R>(&self, work: impl FnOnce() -> R) -> R {
        let round = BOARD.with(|board| board.seats.borrow()[self.seat as usize].round);
        let _before = Reading::start(Some((self.seat, round)));
        work()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = BOARD.try_with(|board| {
            let watcher = {
                let mut seats = board.seats.borrow_mut();
                let seat = &mut seats[self.seat as usize];
                seat.round = seat.round.wrapping_add(1);
                seat.watcher.take()
            };
            board.free_seats.borrow_mut().push(self.seat);
            drop(watcher);
        });
    }
}

struct Reading(Option<(u32, u32)>);

impl Reading {
    fn start(now: Option<(u32, u32)>) -> Reading { Reading(BOARD.with(|board| board.reading.replace(now))) }
}

impl Drop for Reading {
    fn drop(&mut self) { let _ = BOARD.try_with(|board| board.reading.set(self.0)); }
}

/// Runs something whose reading nobody notes.
pub fn untracked<R>(work: impl FnOnce() -> R) -> R {
    let _before = Reading::start(None);
    work()
}

/// Whether someone notes what is read at the moment.
pub fn is_noted() -> bool { BOARD.with(|board| board.reading.get().is_some()) }

/// A handle to a value that someone else owns. It costs nothing to copy.
pub struct State<T: 'static> { slot: u32, age: u32, of: PhantomData<*const T> }

impl<T> Clone for State<T> { fn clone(&self) -> Self { *self } }
impl<T> Copy for State<T> {}
impl<T> PartialEq for State<T> { fn eq(&self, other: &Self) -> bool { self.slot == other.slot && self.age == other.age } }

impl<T: 'static> State<T> {
    /// A value that stays until [`State::free`].
    pub fn make(value: T) -> State<T> {
        BOARD.with(|board| {
            let value: Option<Rc<dyn Any>> = Some(Rc::new(RefCell::new(value)));
            let mut slots = board.slots.borrow_mut();
            let (slot, age) = match board.free.borrow_mut().pop() {
                Some(at) => { let slot = &mut slots[at as usize]; slot.value = value; (at, slot.age) }
                None => { slots.push(Slot { age: 0, value, readers: FxHashMap::default() }); (slots.len() as u32 - 1, 0) }
            };
            State { slot, age, of: PhantomData }
        })
    }

    /// Lets go of the value. Whoever still has a handle finds nothing.
    pub fn free(self) {
        let value = BOARD.try_with(|board| {
            let mut slots = board.slots.borrow_mut();
            let slot = &mut slots[self.slot as usize];
            if slot.age != self.age { return None; }
            slot.age = slot.age.wrapping_add(1);
            slot.readers.clear();
            let value = slot.value.take();
            drop(slots);
            board.free.borrow_mut().push(self.slot);
            value
        });
        drop(value);
    }

    /// Whether the value is still there.
    pub fn is_alive(self) -> bool { BOARD.with(|board| board.slots.borrow()[self.slot as usize].age == self.age) }

    fn cell(self, notes: bool) -> Option<Rc<RefCell<T>>> {
        BOARD.with(|board| {
            let mut slots = board.slots.borrow_mut();
            let slot = &mut slots[self.slot as usize];
            if slot.age != self.age { return None; }
            if notes && let Some((seat, round)) = board.reading.get() { slot.readers.insert(seat, round); }
            slot.value.clone().map(|value| value.downcast::<RefCell<T>>().expect("a state has the type it was made with"))
        })
    }

    #[track_caller]
    fn there(self, notes: bool) -> Rc<RefCell<T>> {
        match self.cell(notes) {
            Some(cell) => cell,
            // Caught where the window's thread hands out its work, so only this piece of work ends.
            None => panic!("a value of type {} was asked for after its view had gone", std::any::type_name::<T>()),
        }
    }

    /// Looks at the value where it is.
    #[track_caller]
    pub fn with<R>(self, look: impl FnOnce(&T) -> R) -> R { look(&self.there(true).borrow()) }

    /// The same, without being told when it changes.
    #[track_caller]
    pub fn peek_with<R>(self, look: impl FnOnce(&T) -> R) -> R { look(&self.there(false).borrow()) }

    /// Changes the value where it is. Everyone who read it is told.
    #[track_caller]
    pub fn update<R>(self, change: impl FnOnce(&mut T) -> R) -> R {
        let result = change(&mut self.there(false).borrow_mut());
        self.tell();
        result
    }

    /// Another value, whatever the one before was. For types that can't be compared.
    pub fn put(self, value: T) {
        // After its view has gone there is nobody to care.
        let Some(cell) = self.cell(false) else { return };
        let before = cell.replace(value);
        self.tell();
        drop(before);
    }

    /// Takes note that someone reads it, without looking.
    pub fn note(self) { self.cell(true); }

    /// Tells everyone who read it.
    pub fn tell(self) {
        let watchers: smallvec::SmallVec<[Rc<dyn Watcher>; 8]> = BOARD.with(|board| {
            let mut slots = board.slots.borrow_mut();
            let slot = &mut slots[self.slot as usize];
            if slot.age != self.age || slot.readers.is_empty() { return Default::default(); }
            let seats = board.seats.borrow();
            slot.readers.retain(|seat, round| seats[*seat as usize].round == *round);
            slot.readers.keys().filter_map(|seat| seats[*seat as usize].watcher.clone()).collect()
        });
        for watcher in watchers { watcher.changed() }
    }
}

impl<T: Clone + 'static> State<T> {
    #[track_caller]
    pub fn get(self) -> T { self.with(T::clone) }

    /// The value, without being told when it changes.
    #[track_caller]
    pub fn peek(self) -> T { self.peek_with(T::clone) }

    /// The value, or nothing once its view has gone.
    pub fn try_get(self) -> Option<T> { self.cell(true).map(|cell| cell.borrow().clone()) }
}

impl<T: PartialEq + 'static> State<T> {
    /// Another value. Nobody is told when it is the same.
    pub fn set(self, value: T) {
        let Some(cell) = self.cell(false) else { return };
        if *cell.borrow() == value { return }
        let before = cell.replace(value);
        self.tell();
        drop(before);
    }
}

impl State<bool> {
    pub fn toggle(self) { self.update(|value| *value = !*value) }
}

/// A value that goes when its owner goes. Reading and changing it is as with a [`State`].
pub struct Signal<T: 'static>(State<T>);

impl<T: 'static> Signal<T> {
    pub fn new(value: T) -> Signal<T> { Signal(State::make(value)) }

    /// A handle for closures and bindings.
    pub fn state(&self) -> State<T> { self.0 }
}

impl<T: Default + 'static> Default for Signal<T> { fn default() -> Self { Signal::new(T::default()) } }

impl<T: 'static> std::ops::Deref for Signal<T> {
    type Target = State<T>;
    fn deref(&self) -> &State<T> { &self.0 }
}

impl<T: 'static> Drop for Signal<T> {
    fn drop(&mut self) { self.0.free() }
}

/// Both ways to a value that someone else keeps, as Swift's `Binding`.
pub struct Bind<T: 'static> { get: Rc<dyn Fn() -> T>, set: Rc<dyn Fn(T)> }

impl<T> Clone for Bind<T> { fn clone(&self) -> Self { Bind { get: self.get.clone(), set: self.set.clone() } } }

impl<T: 'static> Bind<T> {
    pub fn new(get: impl Fn() -> T + 'static, set: impl Fn(T) + 'static) -> Bind<T> { Bind { get: Rc::new(get), set: Rc::new(set) } }
    pub fn get(&self) -> T { (self.get)() }
    pub fn set(&self, value: T) { (self.set)(value) }
}

impl<T: Clone + PartialEq + 'static> From<State<T>> for Bind<T> {
    fn from(state: State<T>) -> Self { Bind::new(move || state.get(), move |value| state.set(value)) }
}

impl<T: Clone + PartialEq + 'static> From<&Signal<T>> for Bind<T> {
    fn from(signal: &Signal<T>) -> Self { signal.state().into() }
}

impl<T: Clone + PartialEq + 'static> State<T> {
    pub fn bind(self) -> Bind<T> { self.into() }
}

/// Runs something now and again after each change of what it read, for as long as this is kept.
pub struct Effect { _watch: Rc<EffectInner> }

struct EffectInner { watch: RefCell<Option<Watch>>, work: Box<dyn Fn()>, is_due: Cell<bool>, me: RefCell<std::rc::Weak<EffectInner>> }

impl Watcher for EffectInner {
    fn changed(&self) {
        if self.is_due.replace(true) { return }
        let me = self.me.borrow().clone();
        crate::exec::soon(move || if let Some(me) = me.upgrade() { me.run() });
    }
}

impl EffectInner {
    fn run(&self) {
        self.is_due.set(false);
        if let Some(watch) = self.watch.borrow().as_ref() { watch.read(|| (self.work)()) }
    }
}

impl Effect {
    pub fn new(work: impl Fn() + 'static) -> Effect {
        let inner = Rc::new(EffectInner { watch: RefCell::new(None), work: Box::new(work), is_due: Cell::new(false), me: Default::default() });
        *inner.me.borrow_mut() = Rc::downgrade(&inner);
        // The seat holds the watcher only weakly through a small go-between, or neither would ever go.
        struct Weakly(std::rc::Weak<EffectInner>);
        impl Watcher for Weakly { fn changed(&self) { if let Some(inner) = self.0.upgrade() { inner.changed() } } }
        *inner.watch.borrow_mut() = Some(Watch::new(Rc::new(Weakly(Rc::downgrade(&inner)))));
        inner.run();
        Effect { _watch: inner }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Count(Cell<u32>);
    impl Watcher for Count { fn changed(&self) { self.0.set(self.0.get() + 1) } }

    #[test]
    fn tells_only_who_read_it_last() {
        let (one, two) = (Signal::new(1), Signal::new(2));
        let count = Rc::new(Count(Cell::new(0)));
        let watch = Watch::new(count.clone());
        watch.read(|| one.get());
        two.set(5);
        assert_eq!(count.0.get(), 0);
        one.set(1);
        assert_eq!(count.0.get(), 0, "the same value is no change");
        one.set(3);
        assert_eq!(count.0.get(), 1);
        watch.read(|| two.get());
        one.set(4);
        assert_eq!(count.0.get(), 1, "what was read in an earlier round is forgotten");
        untracked(|| one.get());
        two.set(6);
        assert_eq!(count.0.get(), 2);
        drop(watch);
        two.set(7);
        assert_eq!(count.0.get(), 2);
    }

    #[test]
    fn a_state_goes_with_its_signal() {
        let signal = Signal::new(String::from("a"));
        let state = signal.state();
        assert_eq!(state.get(), "a");
        drop(signal);
        assert!(!state.is_alive());
        assert_eq!(state.try_get(), None);
        state.put("b".into());
        let again = Signal::new(String::from("c"));
        assert!(!state.is_alive());
        assert_eq!(again.get(), "c");
    }

    #[test]
    fn an_effect_runs_again_after_a_change() {
        let signal = Signal::new(1);
        let (state, seen) = (signal.state(), Rc::new(RefCell::new(vec![])));
        let notes = seen.clone();
        let effect = Effect::new(move || notes.borrow_mut().push(state.get()));
        signal.set(2);
        signal.set(3);
        crate::exec::run_due();
        assert_eq!(*seen.borrow(), [1, 3]);
        drop(effect);
        signal.set(4);
        crate::exec::run_due();
        assert_eq!(*seen.borrow(), [1, 3]);
    }
}
