//! What the app's player wants of a screen besides showing pictures: how the film shall look, and what became of that.

use std::rc::Rc;

use pplay_draw::Picture;
use pplay_engine::{Player, Shows};
use pplay_painter::{Bars, Look};
use pplay_show::screen::{Counting, Fit};
use pplay_show::{Screen, Show};

/// How the painting goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Painted {
    /// Which of [`Look::sets`] is used. `None` while none is.
    pub set: Option<usize>,
    pub is_preparing: bool,
    /// Colour gets light's finest detail.
    pub is_finer: bool,
    /// A network is at work.
    pub has_network: bool,
    /// What the card needs for a picture, and how much of the picture's own time that is.
    pub millis: f64, pub usage: f64,
    pub memory: u64,
    /// There was no time for a better set.
    pub is_eased: bool,
    /// Why something that was asked for isn't done.
    pub problem: Option<String>,
    pub is_lifted: bool, pub has_layer: bool,
    pub bars: Bars,
}

pub type Tells<T> = Box<dyn FnOnce(T) + Send>;

/// A kind of screen that the app's player can use. Answers come on another thread, or never if there is nothing to answer with.
pub trait Paints: Screen + Sized + 'static where Show<Self>: Shows {
    fn fit(show: &Show<Self>, fit: Fit);
    fn look(show: &Show<Self>, look: Look);
    fn ask(show: &Show<Self>, tell: Tells<Painted>);
    /// The picture that shows, in the film's own size.
    fn take(show: &Show<Self>, tell: Tells<Option<Picture>>);
}

/// For tests, and for playing where nobody looks.
impl Paints for Counting {
    fn fit(_: &Show<Self>, _: Fit) {}
    fn look(_: &Show<Self>, _: Look) {}
    fn ask(_: &Show<Self>, tell: Tells<Painted>) { tell(Painted { set: Some(0), ..Painted::default() }) }
    fn take(_: &Show<Self>, tell: Tells<Option<Picture>>) { tell(None) }
}

/// The same without saying what kind of screen it is.
pub(crate) trait Easel {
    fn fit(&self, fit: Fit);
    fn look(&self, look: Look);
    fn ask(&self, tell: Tells<Painted>);
    fn take(&self, tell: Tells<Option<Picture>>);
}
pub(crate) struct Of<S: Paints>(pub Rc<Player<S>>) where Show<S>: Shows;
impl<S: Paints> Easel for Of<S> where Show<S>: Shows {
    fn fit(&self, fit: Fit) { S::fit(self.0.show(), fit) }
    fn look(&self, look: Look) { S::look(self.0.show(), look) }
    fn ask(&self, tell: Tells<Painted>) { S::ask(self.0.show(), tell) }
    fn take(&self, tell: Tells<Option<Picture>>) { S::take(self.0.show(), tell) }
}

#[cfg(windows)]
mod on_windows {
    use super::*;
    use pplay_painter::Painter;
    use pplay_show::windows::{Canvas, Change};

    impl Paints for Canvas<Painter> {
        fn fit(show: &Show<Self>, fit: Fit) { show.change(Change::Fit(fit)) }
        fn look(show: &Show<Self>, look: Look) { show.change(Change::Look(look)) }
        fn ask(show: &Show<Self>, tell: Tells<Painted>) {
            show.change(Change::Ask(Box::new(move |painter, _| {
                let state = painter.state();
                tell(Painted {
                    set: state.set, is_preparing: state.is_preparing, is_finer: state.is_finer, has_network: state.network.is_some(), millis: state.millis, usage: state.usage, memory: state.memory,
                    is_eased: state.is_eased, problem: state.problem, is_lifted: state.is_lifted, has_layer: state.has_layer, bars: state.bars,
                });
            })));
        }
        fn take(show: &Show<Self>, tell: Tells<Option<Picture>>) {
            show.change(Change::Ask(Box::new(move |painter, frame| {
                tell(frame.and_then(|frame| painter.take(frame).inspect_err(|error| log::warn!("no picture to keep: {error}")).ok()));
            })));
        }
    }
}
