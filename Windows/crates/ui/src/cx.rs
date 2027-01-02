//! What a view has to do with: the trait it fulfils, and what it gets while it is built.

use std::any::Any;
use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;

use pplay_base::{Signal, State, TaskSlot};

use crate::el::{El, Kind, leaf};
use crate::env::{Env, EnvKey};
use crate::geo::Placed;

/// A part of a page, with the values it was given as its fields and its look as its `body`.
///
/// ```ignore
/// struct Remark { text: String }
/// impl View for Remark {
///     fn body(&self, cx: &mut Cx) -> El {
///         let (theme, measures) = (cx.env(&THEME), cx.env(&MEASURES));
///         text(&self.text).lettering(14.0, Regular).line_spacing(2.0).fg(theme.muted).fixed(false, true).pad_x(measures.margin())
///     }
/// }
/// ```
///
/// The body runs again when a value it read has changed, or when the view around it is built again and [`View::same`] doesn't say that
/// nothing is new. It must not change any value itself.
pub trait View: 'static {
    fn body(&self, cx: &mut Cx) -> El;

    /// Whether the other one would look and act the same, so that the body needn't run. Closures can't be compared, so leave this alone for a
    /// view that has some, unless they always do the same.
    fn same(&self, _other: &Self) -> bool where Self: Sized { false }

    #[track_caller]
    fn el(self) -> El where Self: Sized { leaf(Kind::View(Rc::new(self))) }
}

/// What a view keeps from one time to the next.
#[derive(Default)]
pub(crate) struct Hooks { slots: Vec<Slot>, at: usize }

struct Slot { place: (u32, u32, u32), value: Rc<dyn Any> }

impl Hooks {
    pub fn begin(&mut self) { self.at = 0 }

    /// Found by where in the code it was asked for, so that an `if` around one doesn't mix up the others. In a loop the order counts.
    fn slot<T: 'static>(&mut self, place: &Location, make: impl FnOnce() -> T) -> Rc<T> {
        let place = (place.line(), place.column(), place.file().len() as u32);
        let found = (self.at..self.slots.len()).chain(0..self.at.min(self.slots.len())).find(|at| self.slots[*at].place == place && *at >= self.at);
        if let Some(at) = found && let Ok(value) = self.slots[at].value.clone().downcast::<T>() {
            self.slots.swap(at, self.at);
            self.at += 1;
            return value;
        }
        let value = Rc::new(make());
        self.slots.insert(self.at, Slot { place, value: value.clone() });
        self.at += 1;
        value
    }
}

/// What a view gets while it is built.
pub struct Cx<'a> { pub(crate) env: &'a Env, pub(crate) hooks: &'a mut Hooks, pub(crate) keys: &'a mut Vec<usize>, pub(crate) has_text: &'a Cell<bool>, pub(crate) scale: f64 }

impl Cx<'_> {
    /// A value of the view's own, which stays as long as the view does: Swift's `@State`. `make` runs once.
    #[track_caller]
    pub fn state<T: 'static>(&mut self, make: impl FnOnce() -> T) -> State<T> {
        let place = Location::caller();
        self.hooks.slot(place, || Signal::new(make())).state()
    }

    /// Something that stays as long as the view does and tells nobody when it changes: Swift's `@State` for an object.
    #[track_caller]
    pub fn keep<T: 'static>(&mut self, make: impl FnOnce() -> T) -> Rc<T> {
        let place = Location::caller();
        self.hooks.slot(place, make)
    }

    /// A place for one piece of work, which ends with the view.
    #[track_caller]
    pub fn task_slot(&mut self) -> Rc<TaskSlot> { self.keep(TaskSlot::new) }

    /// A handle for `.placed(&…)`.
    #[track_caller]
    pub fn place(&mut self) -> Placed { (*self.keep(Placed::default)).clone() }

    /// What was handed down under this key: Swift's `@Environment`. The view is built again when it changes.
    pub fn env<T: PartialEq + 'static>(&mut self, key: &'static EnvKey<T>) -> Rc<T> {
        if !self.keys.contains(&key.id()) { self.keys.push(key.id()) }
        self.env.get(key)
    }

    /// Swift's `\.isEnabled`.
    pub fn is_enabled(&self) -> bool { self.has_text.set(true); self.env.is_enabled() }
    /// How text is set here.
    pub fn text(&self) -> Rc<pplay_draw::text::Setting> { self.has_text.set(true); self.env.text().clone() }
    /// Pixels for each point, Swift's `\.displayScale`.
    pub fn display_scale(&self) -> f64 { self.scale }
}

/// A view that is only a closure, for a part of a page that should be built again by itself.
pub struct Part<F: Fn(&mut Cx) -> El + 'static>(pub F);
impl<F: Fn(&mut Cx) -> El + 'static> View for Part<F> { fn body(&self, cx: &mut Cx) -> El { (self.0)(cx) } }

/// A part of a page with values and a life of its own, without a type for it: `part(|cx| { let is_open = cx.state(|| false); … })`.
#[track_caller]
pub fn part(body: impl Fn(&mut Cx) -> El + 'static) -> El { leaf(Kind::View(Rc::new(Part(body)))) }

/// A view that isn't built again with what is around it as long as this value stays the same.
pub struct Memo<K: PartialEq + 'static, F: Fn(&mut Cx) -> El + 'static> { key: K, body: F }
impl<K: PartialEq + 'static, F: Fn(&mut Cx) -> El + 'static> View for Memo<K, F> {
    fn body(&self, cx: &mut Cx) -> El { (self.body)(cx) }
    fn same(&self, other: &Self) -> bool { self.key == other.key }
}
/// For heavy parts: the closure may only use what is in `key`, values (`State`, `Signal`) and things that never change.
#[track_caller]
pub fn memo<K: PartialEq + 'static>(key: K, body: impl Fn(&mut Cx) -> El + 'static) -> El { leaf(Kind::View(Rc::new(Memo { key, body }))) }
