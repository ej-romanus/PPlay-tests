//! What is handed down from a view to everything in it, Swift's `Environment`.

use std::any::Any;
use std::rc::Rc;

use pplay_draw::text::Setting;
use smallvec::SmallVec;

/// A value that is handed down, with what it is where nobody set it:
///
/// ```ignore
/// pub static THEME: EnvKey<Theme> = EnvKey::new(Theme::default);
/// vstack(8.0, els![…]).env(&THEME, theme)          // .environment(\.theme, theme)
/// let theme = cx.env(&THEME);                      // @Environment(\.theme) var theme
/// ```
pub struct EnvKey<T: 'static> { usual: fn() -> T }

impl<T: PartialEq + 'static> EnvKey<T> {
    pub const fn new(usual: fn() -> T) -> EnvKey<T> { EnvKey { usual } }
    pub(crate) fn id(&'static self) -> usize { self as *const EnvKey<T> as usize }
}

type Same = fn(&dyn Any, &dyn Any) -> bool;

/// One value to hand down.
#[derive(Clone)]
pub struct EnvSet { pub(crate) key: usize, pub(crate) value: Rc<dyn Any>, pub(crate) same: Same }

impl EnvSet {
    pub(crate) fn new<T: PartialEq + 'static>(key: &'static EnvKey<T>, value: T) -> EnvSet {
        EnvSet { key: key.id(), value: Rc::new(value), same: same::<T> }
    }
    pub(crate) fn is(&self, other: &EnvSet) -> bool { self.key == other.key && (Rc::ptr_eq(&self.value, &other.value) || (self.same)(&*self.value, &*other.value)) }
}

fn same<T: PartialEq + 'static>(one: &dyn Any, two: &dyn Any) -> bool {
    matches!((one.downcast_ref::<T>(), two.downcast_ref::<T>()), (Some(one), Some(two)) if one == two)
}

#[derive(Clone, Default)]
struct Inner {
    text: Rc<Setting>,
    is_enabled: bool,
    more: SmallVec<[EnvSet; 8]>,
}

/// Everything that was handed down to one place. Copies share it.
#[derive(Clone)]
pub struct Env(Rc<Inner>);

impl Default for Env { fn default() -> Self { Env(Rc::new(Inner { text: Rc::default(), is_enabled: true, more: SmallVec::new() })) } }

impl Env {
    pub fn get<T: PartialEq + 'static>(&self, key: &'static EnvKey<T>) -> Rc<T> {
        let id = key.id();
        match self.0.more.iter().find(|set| set.key == id) {
            Some(set) => set.value.clone().downcast::<T>().expect("a key has one type"),
            None => usual(key),
        }
    }
    /// How text is set here.
    pub fn text(&self) -> &Rc<Setting> { &self.0.text }
    pub fn is_enabled(&self) -> bool { self.0.is_enabled }

    pub(crate) fn raw(&self, id: usize) -> Option<&EnvSet> { self.0.more.iter().find(|set| set.key == id) }
    pub(crate) fn is(&self, other: &Env) -> bool { Rc::ptr_eq(&self.0, &other.0) }
    pub(crate) fn says_the_same(&self, other: &Env) -> bool {
        self.is(other) || (self.0.is_enabled == other.0.is_enabled && self.0.text == other.0.text && self.0.more.len() == other.0.more.len()
            && self.0.more.iter().all(|one| other.raw(one.key).is_some_and(|two| one.is(two))))
    }

    pub fn with<T: PartialEq + 'static>(&self, key: &'static EnvKey<T>, value: T) -> Env { self.with_set(&EnvSet::new(key, value)) }

    pub(crate) fn with_set(&self, set: &EnvSet) -> Env {
        if self.raw(set.key).is_some_and(|now| now.is(set)) { return self.clone() }
        let mut inner = (*self.0).clone();
        match inner.more.iter_mut().find(|now| now.key == set.key) { Some(now) => *now = set.clone(), None => inner.more.push(set.clone()) }
        Env(Rc::new(inner))
    }
    pub(crate) fn with_text(&self, text: Setting) -> Env {
        if *self.0.text == text { return self.clone() }
        Env(Rc::new(Inner { text: Rc::new(text), ..(*self.0).clone() }))
    }
    pub(crate) fn disabled(&self) -> Env { if !self.0.is_enabled { return self.clone() } Env(Rc::new(Inner { is_enabled: false, ..(*self.0).clone() })) }
}

/// What a key is where nobody set it. Made once, so that two who ask get the same.
fn usual<T: PartialEq + 'static>(key: &'static EnvKey<T>) -> Rc<T> {
    use std::cell::RefCell;
    thread_local! { static USUAL: RefCell<rustc_hash::FxHashMap<usize, Rc<dyn Any>>> = RefCell::default(); }
    if let Some(known) = USUAL.with(|all| all.borrow().get(&key.id()).cloned()) { return known.downcast::<T>().expect("a key has one type") }
    let made = Rc::new((key.usual)());
    USUAL.with(|all| all.borrow_mut().insert(key.id(), made.clone()));
    made
}
