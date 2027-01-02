//! A film's place in a window: what [`FilmView`] has in it here.

use std::cell::RefCell;
use std::rc::Rc;

use pplay_logic::player::FilmView;

type Sits = Rc<dyn Fn(bool)>;

/// Whoever shows the film's view says so here, as a window has room for one film. Where nobody has given the player a window, nothing happens.
#[derive(Default)]
pub struct FilmSeat(RefCell<Option<Sits>>);

impl FilmSeat {
    /// `None` for a stand-in's view.
    pub fn of(view: &FilmView) -> Option<&FilmSeat> { view.0.downcast_ref() }
    /// Its pictures are the ones that the window shows in `film()` from now on, or no longer.
    pub fn sit(&self, is_in: bool) { let sits = self.0.borrow().clone(); if let Some(sits) = sits { sits(is_in) } }
    pub(crate) fn set(&self, sits: Sits) { self.0.replace(Some(sits)); }
}
