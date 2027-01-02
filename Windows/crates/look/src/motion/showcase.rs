//! What the pictures of the demo press, as the Swift app's `Showcase` does: cards by the id of their title.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pplay_ui::Act;
use rustc_hash::FxHashMap;

use super::CardPlace;

thread_local! { static IS_ON: Cell<bool> = const { Cell::new(false) }; }

/// Only known when the app was started to show something.
pub struct Showcase { cards: RefCell<FxHashMap<String, (Act, CardPlace, Option<Act>)>> }

pplay_base::shared!(Showcase);

impl Showcase {
    fn new() -> Showcase { Showcase { cards: RefCell::default() } }
    pub fn turn_on() { IS_ON.set(true) }
    pub fn is_on() -> bool { IS_ON.get() }
    pub(crate) fn know(&self, id: &str, open: impl Fn() + 'static, place: CardPlace, rest: Option<Act>) { self.cards.borrow_mut().insert(id.to_owned(), (Rc::new(open), place, rest)); }
    pub fn has(&self, id: &str) -> bool { self.cards.borrow().contains_key(id) }
    /// As a click on it does. Answers whether it is there.
    pub fn tap(&self, id: &str) -> bool { let card = self.cards.borrow().get(id).map(|card| card.0.clone()); card.is_some_and(|act| { act(); true }) }
    /// As a pointer that rests on it does.
    pub fn rest(&self, id: &str) -> bool { let card = self.cards.borrow().get(id).and_then(|card| card.2.clone()); card.is_some_and(|act| { act(); true }) }
    pub fn place(&self, id: &str) -> Option<CardPlace> { self.cards.borrow().get(id).map(|card| card.1.clone()) }
}
