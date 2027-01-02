//! What is there. A page says with [`El`] what it wants; the tree keeps a node for each element, and changes only what is different.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use pplay_base::signal::{Watch, Watcher};
use pplay_base::{Task, clock, spawn};
use pplay_draw::text::Laid;
use pplay_draw::{Color, Fill, Insets, Point, Rect, Scene, Size, Xf, point, rect};
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

use crate::anim::{Animation, Values, Way};
use crate::cx::{Cx, Hooks};
use crate::el::{El, Key, Kind, Shape, ShapeLine, Transition};
use crate::env::Env;
use crate::geo::Geo;
use crate::input::{Editor, Hands};
use crate::layout::Prop;
use crate::scroll::{ScrollState, Wish};

pub type NodeId = u32;
pub type TreeCell = RefCell<Tree>;

/// How changes move: this one, and what it would be outside of an `.animation_of(…)`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tx { pub now: Option<Animation>, pub outer: Option<Animation> }

impl Tx { fn of(now: Option<Animation>) -> Tx { Tx { now, outer: now } } const NONE: Tx = Tx { now: None, outer: None }; }

/// What a view keeps while it is there.
struct Comp { hooks: Hooks, watch: Watch, keys: Vec<usize>, has_text: bool, is_due: bool }

/// On its way in or out.
pub(crate) struct Trans { pub how: Transition, pub way: Way, pub leaves: bool }

/// The elements of a lazy stack, and those of them that are there.
#[derive(Default)]
pub(crate) struct Lazy { pub els: Vec<El>, pub made: Vec<(usize, NodeId)>, pub extents: Vec<Option<f64>>, pub starts: Vec<f64>, pub columns: usize, pub wide: f64, fresh: FxHashSet<Key> }

pub(crate) struct Node {
    pub age: u32,
    pub key: Key,
    pub kind: Kind,
    pub parent: Option<NodeId>,
    pub kids: SmallVec<[NodeId; 2]>,
    /// Those that are on their way out, and in front of which one they stood.
    pub ghosts: Vec<(usize, NodeId)>,
    pub env: Env,
    inner_env: Option<Env>,
    depth: u16,

    /// What it would take, for what it was asked last.
    pub sizes: SmallVec<[(Prop, Size); 3]>,
    pub arranged: Option<Prop>,
    /// It, or something in it, has to be laid out again.
    pub is_stale: bool,
    marked: u32,
    /// In what is around it.
    pub at: Point,
    pub size: Size,
    pub has_place: bool,
    /// From where it was to where it is.
    pub moves: Option<Box<Way>>,
    /// The numbers of its kind, such as an opacity, on their way.
    pub numbers: Option<Box<Way>>,
    pub trans: Option<Box<Trans>>,
    /// In which round its `.animation(…, value)` had another value.
    fired: u32,
    pub laid: Option<Rc<Laid>>,
    pub chosen: Option<NodeId>,
    pub path: RefCell<Option<(Rect, Rc<pplay_draw::Path>)>>,

    comp: Option<Box<Comp>>,
    lazy: Option<Box<Lazy>>,
    scroll: Option<Box<ScrollState>>,
    pub editor: Option<Box<Editor>>,
    task: Option<Task>,
    found: Option<Box<dyn Any>>,
}

impl Node {
    pub fn lazy(&self) -> &Lazy { self.lazy.as_ref().expect("a lazy stack") }
    pub fn lazy_mut(&mut self) -> &mut Lazy { self.lazy.get_or_insert_default() }
    pub fn scroll_mut(&mut self) -> &mut ScrollState { self.scroll.get_or_insert_default() }
    /// Where it is seen now, in what is around it.
    pub fn shown(&self, now: Instant) -> Rect {
        match &self.moves { Some(way) => { let at = way.at(now).0; rect(at[0], at[1], at[2].max(0.0), at[3].max(0.0)) } None => rect(self.at.x, self.at.y, self.size.w, self.size.h) }
    }
    fn is_moving(&self) -> bool { self.moves.is_some() || self.numbers.is_some() || self.trans.is_some() }
}

/// Views whose values changed.
#[derive(Default)]
pub(crate) struct Inbox { due: RefCell<Vec<(NodeId, u32)>>, pub asks: Cell<bool>, pub knock: RefCell<Option<Rc<dyn Fn()>>> }

impl Inbox {
    pub fn ask(&self) { if !self.asks.replace(true) { let knock = self.knock.borrow().clone(); if let Some(knock) = knock { knock() } } }
}

struct Bell { inbox: Rc<Inbox>, id: NodeId, age: u32 }
impl Watcher for Bell { fn changed(&self) { self.inbox.due.borrow_mut().push((self.id, self.age)); self.inbox.ask() } }

pub struct Tree {
    nodes: Vec<Node>,
    free: Vec<NodeId>,
    root: NodeId,
    pub(crate) inbox: Rc<Inbox>,
    /// Runs when nothing of the tree is in use any more.
    acts: Vec<Box<dyn FnOnce()>>,
    pub(crate) now: Instant,
    pub(crate) window: Size,
    pub(crate) scale: f64,
    pub(crate) safe: Insets,
    /// Of the base for everything that says nothing of its own.
    pub(crate) fg: Color,
    env: Env,
    mark: u32,
    round: u32,
    /// What is being built in the middle of a layout. What is around it needn't hear of it.
    barrier: Option<NodeId>,
    moving: Vec<NodeId>,
    lazies: Vec<NodeId>,
    places: Vec<NodeId>,
    probes: Vec<NodeId>,
    pub(crate) scrolls: Vec<NodeId>,
    pub(crate) shortcuts: Vec<NodeId>,
    pub(crate) barriers: Vec<NodeId>,
    /// Those with something over the window, the last one in front.
    pub(crate) portals: Vec<NodeId>,
    names: FxHashMap<u64, Vec<NodeId>>,
    /// Where things with a name were before this round.
    left: FxHashMap<u64, Rect>,
    pub(crate) hands: Hands,
    me: Weak<TreeCell>,
    /// Something looks different.
    pub(crate) is_dirty: bool,
}

thread_local! { static TREES: RefCell<Vec<Weak<TreeCell>>> = const { RefCell::new(Vec::new()) }; static NOW: Cell<Option<Animation>> = const { Cell::new(None) }; }

/// Changes values, and what follows from them moves. Swift's `withAnimation`.
pub fn with_animation<R>(animation: impl Into<Option<Animation>>, change: impl FnOnce() -> R) -> R {
    let animation = animation.into();
    let before = NOW.get();
    settle_all(before);
    NOW.set(animation);
    let result = change();
    settle_all(animation);
    NOW.set(before);
    result
}

/// Whether what changes now moves, for something that has to do something else then.
pub fn is_animating() -> bool { NOW.get().is_some() }

fn settle_all(animation: Option<Animation>) {
    let trees: Vec<_> = TREES.with(|trees| { trees.borrow_mut().retain(|tree| tree.strong_count() > 0); trees.borrow().iter().filter_map(Weak::upgrade).collect() });
    for tree in trees { settle(&tree, animation) }
}

/// Brings a tree up to what the values are now, and runs what has to run because of it.
pub fn settle(cell: &Rc<TreeCell>, animation: Option<Animation>) {
    let mut animation = animation;
    for round in 0.. {
        let acts = {
            let Ok(mut tree) = cell.try_borrow_mut() else { log::error!("A view changed a value while it was built"); return };
            tree.now = clock::now();
            if round > 0 && tree.inbox.due.borrow().is_empty() && !tree.node(tree.root).is_stale && tree.acts.is_empty() { return }
            tree.flush(Tx::of(animation));
            tree.lay_out(Tx::of(animation));
            tree.look_around();
            std::mem::take(&mut tree.acts)
        };
        if acts.is_empty() { return }
        for act in acts { act() }
        animation = None;
        if round == 20 { log::error!("Views keep changing each other"); return }
    }
}

pub(crate) fn ask_for_frame(cell: &Rc<TreeCell>) { if let Ok(tree) = cell.try_borrow() { tree.inbox.ask() } }

/// A window closed: what its views had begun ends with them.
impl Drop for Tree {
    fn drop(&mut self) { for node in &mut self.nodes { if let Some(task) = node.task.take() { task.cancel() } } }
}

impl Tree {
    /// - `page`: everything that is in the window.
    pub fn new(window: Size, scale: f64, page: impl Fn(&mut Cx) -> El + 'static) -> Rc<TreeCell> {
        let root = Node {
            age: 0, key: Key::id("root"), kind: Kind::Root, parent: None, kids: SmallVec::new(), ghosts: vec![], env: Env::default(), inner_env: None, depth: 0, sizes: SmallVec::new(), arranged: None,
            is_stale: true, marked: 0, at: Point::ZERO, size: window, has_place: true, moves: None, numbers: None, trans: None, fired: u32::MAX, laid: None, chosen: None, path: RefCell::default(),
            comp: None, lazy: None, scroll: None, editor: None, task: None, found: None,
        };
        let cell = Rc::new_cyclic(|me| RefCell::new(Tree {
            nodes: vec![root], free: vec![], root: 0, inbox: Rc::default(), acts: vec![], now: clock::now(), window, scale, safe: Insets::ZERO, fg: Color::WHITE, env: Env::default(), mark: 1, round: 1, barrier: None,
            moving: vec![], lazies: vec![], places: vec![], probes: vec![], scrolls: vec![], shortcuts: vec![], barriers: vec![], portals: vec![], names: FxHashMap::default(), left: FxHashMap::default(), hands: Hands::default(), me: me.clone(), is_dirty: true,
        }));
        TREES.with(|trees| trees.borrow_mut().push(Rc::downgrade(&cell)));
        {
            let mut tree = cell.borrow_mut();
            let page = crate::cx::part(page);
            let env = tree.env.clone();
            tree.sync_kids(0, vec![page], &env, Tx::NONE);
        }
        settle(&cell, None);
        cell
    }

    /// The window has another size, or is on another screen.
    pub fn resize(&mut self, window: Size, scale: f64) {
        if self.window == window && self.scale == scale { return }
        if self.scale != scale { for node in &mut self.nodes { node.sizes.clear(); node.is_stale = true; node.arranged = None } }
        (self.window, self.scale, self.is_dirty) = (window, scale, true);
        self.stale(self.root);
        self.inbox.ask();
    }
    pub fn size(&self) -> Size { self.window }

    pub(crate) fn root(&self) -> NodeId { self.root }
    pub(crate) fn node(&self, id: NodeId) -> &Node { &self.nodes[id as usize] }
    pub(crate) fn node_mut(&mut self, id: NodeId) -> &mut Node { &mut self.nodes[id as usize] }
    pub(crate) fn is_there(&self, id: NodeId, age: u32) -> bool { self.nodes.get(id as usize).is_some_and(|node| node.age == age) }
    pub(crate) fn age(&self, id: NodeId) -> u32 { self.node(id).age }
    pub(crate) fn scroll_state(&self, id: NodeId) -> Option<&ScrollState> { self.node(id).scroll.as_deref() }
    pub(crate) fn act(&mut self, act: impl FnOnce() + 'static) { self.acts.push(Box::new(act)) }
    /// How many elements there are, for tests and for the curious.
    pub fn count(&self) -> usize { self.nodes.len() - self.free.len() }

    // MARK: Building

    /// What stands below something gets another size. Everything around it has to ask again.
    pub(crate) fn stale(&mut self, id: NodeId) {
        let mut at = Some(id);
        while let Some(id) = at {
            let mark = self.mark;
            let node = self.node_mut(id);
            if node.marked == mark && node.is_stale { break }
            node.sizes.clear();
            (node.is_stale, node.marked) = (true, mark);
            if self.barrier == Some(id) { break }
            at = self.node(id).parent;
        }
        self.is_dirty = true;
    }

    fn new_node(&mut self, key: Key, kind: Kind, parent: NodeId, env: &Env) -> NodeId {
        let depth = self.node(parent).depth + 1;
        let (env, parent) = (env.clone(), Some(parent));
        match self.free.pop() {
            Some(id) => {
                let node = self.node_mut(id);
                // Its `age` is already another one.
                (node.key, node.kind, node.parent, node.env, node.depth) = (key, kind, parent, env, depth);
                (node.is_stale, node.marked, node.has_place, node.arranged, node.fired) = (true, 0, false, None, u32::MAX);
                id
            }
            None => {
                self.nodes.push(Node {
                    age: 0, key, kind, parent, kids: SmallVec::new(), ghosts: vec![], env, inner_env: None, depth, sizes: SmallVec::new(), arranged: None, is_stale: true, marked: 0, at: Point::ZERO, size: Size::ZERO,
                    has_place: false, moves: None, numbers: None, trans: None, fired: u32::MAX, laid: None, chosen: None, path: RefCell::default(), comp: None, lazy: None, scroll: None, editor: None, task: None, found: None,
                });
                (self.nodes.len() - 1) as NodeId
            }
        }
    }

    fn build(&mut self, el: El, parent: NodeId, env: &Env) -> NodeId {
        let El { key, kind, kids } = el;
        let id = self.new_node(key, kind, parent, env);
        let age = self.age(id);
        self.attach(id);
        match self.node(id).kind.clone() {
            Kind::View(_) => { self.build_view(id, Tx::NONE); return id }
            Kind::Moving { values, .. } => { self.build_moving(id, &values, Tx::NONE); return id }
            Kind::Geometry(_) => return id,
            Kind::Lazy(_) => { self.lazies.push(id); self.sync_lazy(id, kids, env, Tx::NONE); return id }
            Kind::Field(field) => self.node_mut(id).editor = Some(Box::new(Editor::new(&field))),
            _ => {}
        }
        let inner = self.env_within(id, env, true);
        let kids = kids.into_iter().map(|kid| self.build(kid, id, &inner)).collect();
        self.node_mut(id).kids = kids;
        match self.node(id).kind.clone() {
            Kind::Appear(act) => self.acts.push(Box::new(move || act())),
            Kind::Change { act, initially: true, .. } => if let Some(act) = act(None) { self.acts.push(act) },
            Kind::Task { make, .. } => self.start(id, age, make),
            _ => {}
        }
        id
    }

    fn start(&mut self, id: NodeId, age: u32, make: Rc<dyn Fn() -> crate::el::Work>) {
        let me = self.me.clone();
        self.acts.push(Box::new(move || {
            let Some(cell) = me.upgrade() else { return };
            if !cell.borrow().is_there(id, age) { return }
            let task = spawn(make());
            cell.borrow_mut().node_mut(id).task = Some(task);
        }));
    }

    /// Tells those outside of the tree where their element is, and keeps lists of those that are looked for.
    fn attach(&mut self, id: NodeId) {
        let age = self.age(id);
        match self.node(id).kind.clone() {
            Kind::Placed(place) => { place.0.set(Some((id, age))); *place.1.borrow_mut() = self.me.clone(); self.places.push(id) }
            Kind::Scroll(spec) => {
                self.node_mut(id).scroll_mut();
                self.scrolls.push(id);
                if let Some(reader) = &spec.reader { reader.0.node.set(Some((id, age))); *reader.0.tree.borrow_mut() = self.me.clone() }
            }
            Kind::Probe(_) => self.probes.push(id),
            Kind::Shortcut(..) => self.shortcuts.push(id),
            Kind::Barrier => self.barriers.push(id),
            Kind::Portal => self.portals.push(id),
            Kind::Matched(name) => {
                if let Some(other) = self.names.get(&name).and_then(|all| all.last()).copied() { let was = self.global(other); self.left.insert(name, was); }
                self.names.entry(name).or_default().push(id);
            }
            Kind::Focus { wants: Some(true), .. } => self.hands.wants_focus = Some((id, age)),
            _ => {}
        }
    }

    /// What is handed down to what is in it.
    fn env_within(&mut self, id: NodeId, env: &Env, is_new: bool) -> Env {
        let node = self.node(id);
        if !is_new && let Some(inner) = &node.inner_env { return inner.clone() }
        let inner = match &node.kind {
            Kind::Text_(change) => { let mut text = (**env.text()).clone(); change.change(env, &mut text); env.with_text(text) }
            Kind::Env(set) => env.with_set(set),
            Kind::EnvFrom(make) => env.with_set(&make(env)),
            Kind::Disabled(true) => env.disabled(),
            _ => return env.clone(),
        };
        // The same one as before where nothing is different, so that nobody below has to compare.
        let inner = match &node.inner_env { Some(before) if before.says_the_same(&inner) => before.clone(), _ => inner };
        self.node_mut(id).inner_env = Some(inner.clone());
        inner
    }

    fn build_view(&mut self, id: NodeId, tx: Tx) {
        let (age, scale) = (self.age(id), self.scale);
        let node = &mut self.nodes[id as usize];
        let Kind::View(view) = node.kind.clone() else { return };
        let env = node.env.clone();
        let inbox = &self.inbox;
        let mut comp = node.comp.take().unwrap_or_else(|| Box::new(Comp { hooks: Hooks::default(), watch: Watch::new(Rc::new(Bell { inbox: inbox.clone(), id, age })), keys: vec![], has_text: false, is_due: false }));
        comp.hooks.begin();
        comp.keys.clear();
        comp.is_due = false;
        let has_text = Cell::new(false);
        let Comp { hooks, watch, keys, .. } = &mut *comp;
        let el = watch.read(|| view.body(&mut Cx { env: &env, hooks, keys, has_text: &has_text, scale }));
        comp.has_text = has_text.get();
        self.node_mut(id).comp = Some(comp);
        self.sync_kids(id, vec![el], &env, tx);
    }

    fn build_moving(&mut self, id: NodeId, values: &[f64], tx: Tx) {
        let Kind::Moving { make, .. } = self.node(id).kind.clone() else { return };
        let env = self.node(id).env.clone();
        self.sync_kids(id, vec![make(values)], &env, tx);
    }

    /// Swift's `GeometryReader`: what is in it is built once its size is known.
    pub(crate) fn build_geometry(&mut self, id: NodeId, size: Size, tx: Tx) {
        let (age, scale) = (self.age(id), self.scale);
        let node = self.node(id);
        let is_due = node.comp.as_ref().is_none_or(|comp| comp.is_due);
        if !is_due && node.size == size && node.arranged.is_some() && !node.kids.is_empty() { return }
        let Kind::Geometry(make) = node.kind.clone() else { return };
        let env = node.env.clone();
        self.node_mut(id).size = size;
        let geo = self.geo(id);
        let inbox = self.inbox.clone();
        let mut comp = self.node_mut(id).comp.take().unwrap_or_else(|| Box::new(Comp { hooks: Hooks::default(), watch: Watch::new(Rc::new(Bell { inbox, id, age })), keys: vec![], has_text: false, is_due: false }));
        comp.hooks.begin();
        comp.keys.clear();
        comp.is_due = false;
        let has_text = Cell::new(false);
        let Comp { hooks, watch, keys, .. } = &mut *comp;
        let el = watch.read(|| make(&geo, &mut Cx { env: &env, hooks, keys, has_text: &has_text, scale }));
        comp.has_text = has_text.get();
        self.node_mut(id).comp = Some(comp);
        let before = self.barrier.replace(id);
        self.sync_kids(id, vec![el], &env, tx);
        self.barrier = before;
    }

    // MARK: Changing

    pub(crate) fn tx_within(&self, id: NodeId, tx: Tx) -> Tx {
        let node = self.node(id);
        match &node.kind {
            Kind::Anim { animation, .. } if node.fired == self.round => Tx { now: *animation, outer: tx.outer },
            Kind::AnimAround(animation) => Tx { now: *animation, outer: tx.now },
            Kind::Within => Tx { now: tx.outer, outer: tx.outer },
            _ => tx,
        }
    }

    /// How things move at a place that is changed by itself, from everything around it.
    fn tx_at(&self, id: NodeId, tx: Tx) -> Tx {
        let mut around: SmallVec<[NodeId; 8]> = SmallVec::new();
        let mut at = self.node(id).parent;
        while let Some(id) = at { if matches!(self.node(id).kind, Kind::Anim { .. } | Kind::AnimAround(_) | Kind::Within) { around.push(id) } at = self.node(id).parent }
        around.into_iter().rev().fold(tx, |tx, id| self.tx_within(id, tx))
    }

    /// Builds the views again whose values changed.
    fn flush(&mut self, tx: Tx) {
        self.inbox.asks.set(false);
        for _ in 0..40 {
            let due = std::mem::take(&mut *self.inbox.due.borrow_mut());
            if due.is_empty() { return }
            let mut ready: Vec<(u16, NodeId, u32)> = Vec::with_capacity(due.len());
            for (id, age) in due {
                if !self.is_there(id, age) || self.is_leaving(id) { continue }
                let depth = self.node(id).depth;
                if let Some(comp) = &mut self.node_mut(id).comp { comp.is_due = true }
                ready.push((depth, id, age));
            }
            ready.sort_unstable();
            ready.dedup();
            for (_, id, age) in ready {
                // One further out may have built it already, or let go of it.
                if !self.is_there(id, age) || !self.node(id).comp.as_ref().is_some_and(|comp| comp.is_due) { continue }
                let tx = self.tx_at(id, tx);
                match self.node(id).kind { Kind::View(_) => self.build_view(id, tx), _ => self.stale(id) }
            }
        }
    }

    fn is_leaving(&self, id: NodeId) -> bool {
        let mut at = Some(id);
        while let Some(id) = at { let node = self.node(id); if node.trans.as_ref().is_some_and(|trans| trans.leaves) { return true } at = node.parent }
        false
    }

    fn fits(&self, id: NodeId, el: &El) -> bool {
        let node = self.node(id);
        if node.key != el.key || std::mem::discriminant(&node.kind) != std::mem::discriminant(&el.kind) { return false }
        match (&node.kind, &el.kind) { (Kind::View(one), Kind::View(two)) => one.kind() == two.kind(), (Kind::Matched(one), Kind::Matched(two)) => one == two, _ => true }
    }

    fn sync_kids(&mut self, parent: NodeId, els: Vec<El>, env: &Env, tx: Tx) {
        let old = std::mem::take(&mut self.node_mut(parent).kids);
        let mut is_used: SmallVec<[bool; 16]> = smallvec::smallvec![false; old.len()];
        let mut new: SmallVec<[NodeId; 2]> = SmallVec::with_capacity(els.len());
        let (mut next, mut is_other) = (0, old.len() != els.len());
        // Only needed where many change their places.
        let mut places: Option<FxHashMap<Key, SmallVec<[usize; 1]>>> = None;
        for el in els {
            let found = if next < old.len() && !is_used[next] && self.fits(old[next], &el) { Some(next) } else if old.len() > 16 {
                let places = places.get_or_insert_with(|| { let mut all: FxHashMap<Key, SmallVec<[usize; 1]>> = FxHashMap::default(); for (at, id) in old.iter().enumerate() { all.entry(self.nodes[*id as usize].key).or_default().push(at) } all });
                places.get(&el.key).and_then(|all| all.iter().copied().find(|at| !is_used[*at] && self.fits(old[*at], &el)))
            } else { (0..old.len()).find(|at| !is_used[*at] && self.fits(old[*at], &el)) };
            match found {
                Some(at) => {
                    is_other |= at != new.len();
                    is_used[at] = true;
                    next = at + 1;
                    self.update(old[at], el, env, tx);
                    new.push(old[at]);
                }
                None => {
                    is_other = true;
                    let ghost = self.node(parent).ghosts.iter().position(|(_, ghost)| self.fits(*ghost, &el));
                    new.push(match ghost {
                        Some(at) => { let (_, id) = self.node_mut(parent).ghosts.remove(at); self.come_back(id, el, env, tx); id }
                        None => { let id = self.build(el, parent, env); self.enter(id, tx); id }
                    });
                }
            }
        }
        for (at, id) in old.iter().enumerate() { if !is_used[at] { let place = new.iter().position(|kept| old[at..].contains(kept)).unwrap_or(new.len()); self.leave(parent, *id, place, tx) } }
        self.node_mut(parent).kids = new;
        if is_other { self.stale(parent) }
    }

    fn update(&mut self, id: NodeId, el: El, env: &Env, tx: Tx) {
        let El { key, kind, kids } = el;
        let has_other_env = !self.node(id).env.is(env);
        self.node_mut(id).key = key;
        if let (Kind::View(old), Kind::View(new)) = (&self.node(id).kind, &kind) {
            if Rc::ptr_eq(old, new) || new.same(&**old) { if has_other_env { self.hand_down(id, env, tx) } return }
            let node = self.node_mut(id);
            (node.kind, node.env) = (kind, env.clone());
            return self.build_view(id, tx);
        }
        self.is_dirty = true;
        self.node_mut(id).env = env.clone();
        let (now, age) = (self.now, self.age(id));
        let old = std::mem::replace(&mut self.node_mut(id).kind, kind);
        let text_changed = has_other_env && matches!(old, Kind::Text(_) | Kind::Field(_));
        if text_changed || !old.lays_out_like(&self.node(id).kind) { self.stale(id) }
        let mut is_other_env = has_other_env;
        match (&old, self.node(id).kind.clone()) {
            (Kind::Anim { value, .. }, Kind::Anim { value: new, .. }) => if !new.same(&**value) { let round = self.round; self.node_mut(id).fired = round },
            (Kind::Change { value, .. }, Kind::Change { value: new, act, .. }) => if !new.same(&**value) && let Some(act) = act(Some(&**value)) { self.acts.push(act) },
            (Kind::Task { value, .. }, Kind::Task { value: new, make }) => if !new.same(&**value) { if let Some(task) = self.node_mut(id).task.take() { self.acts.push(Box::new(move || task.cancel())) } self.start(id, age, make) },
            (Kind::Env(one), Kind::Env(two)) => is_other_env |= !one.is(&two),
            (Kind::Text_(_), Kind::Text_(_)) | (Kind::EnvFrom(_), Kind::EnvFrom(_)) => is_other_env = true,
            (Kind::Disabled(one), Kind::Disabled(two)) => is_other_env |= *one != two,
            (Kind::Placed(one), Kind::Placed(two)) => if !one.same(&two) { one.0.set(None); self.places.retain(|one| *one != id); self.attach(id) },
            (Kind::Scroll(one), Kind::Scroll(two)) => if let Some(reader) = &two.reader && !one.reader.as_ref().is_some_and(|one| Rc::ptr_eq(&one.0, &reader.0)) {
                reader.0.node.set(Some((id, age)));
                *reader.0.tree.borrow_mut() = self.me.clone();
            },
            (Kind::Focus { wants: one, .. }, Kind::Focus { wants: Some(two), .. }) => if *one != Some(two) { if two { self.hands.wants_focus = Some((id, age)) } else if self.hands.focus == Some((id, age)) { self.hands.drops_focus = true } },
            (Kind::Field(_), Kind::Field(field)) => { let mut editor = self.node_mut(id).editor.take(); if let Some(editor) = &mut editor { editor.follow(&field) } self.node_mut(id).editor = editor },
            (Kind::Picture { .. } | Kind::Shape(_), _) => *self.node(id).path.borrow_mut() = None,
            _ => {}
        }
        // Numbers that can be anything in between go there step by step.
        if let Some(to) = numbers(&self.node(id).kind) {
            let from = numbers(&old).filter(|from| from.len() == to.len());
            let node = self.node_mut(id);
            match from {
                Some(from) if from != to => {
                    let shown = node.numbers.as_ref().filter(|way| way.end().len() == to.len()).map(|way| way.at(now).0).unwrap_or(from);
                    node.numbers = tx.now.map(|animation| Box::new(Way::new(&shown, &to, animation, now, node.numbers.as_deref())));
                    if node.numbers.is_some() { self.moving.push(id) }
                }
                Some(_) => {}
                None => node.numbers = None,
            }
        }
        if let Kind::Moving { values, .. } = self.node(id).kind.clone() {
            let shown = self.node(id).numbers.as_ref().map(|way| way.at(now).0);
            let tx = self.tx_within(id, tx);
            return self.build_moving(id, shown.as_deref().unwrap_or(&values), tx);
        }
        if let Kind::Geometry(_) = self.node(id).kind { if let Some(comp) = &mut self.node_mut(id).comp { comp.is_due = true } return self.stale(id) }
        let inner = self.env_within(id, env, is_other_env);
        let tx = self.tx_within(id, tx);
        match self.node(id).kind { Kind::Lazy(_) => self.sync_lazy(id, kids, &inner, tx), _ => self.sync_kids(id, kids, &inner, tx) }
    }

    /// Something around it hands down other values, while the element itself is the same.
    fn hand_down(&mut self, id: NodeId, env: &Env, tx: Tx) {
        let node = self.node_mut(id);
        if node.env.is(env) { return }
        let old = std::mem::replace(&mut node.env, env.clone());
        match &self.node(id).kind {
            Kind::View(_) => {
                let is_due = self.node(id).comp.as_ref().is_none_or(|comp| comp.is_due || comp.reads_other(&old, env));
                if is_due { return self.build_view(id, tx) }
            }
            Kind::Geometry(_) => { if let Some(comp) = &mut self.node_mut(id).comp { comp.is_due |= comp.reads_other(&old, env) } if self.node(id).comp.as_ref().is_some_and(|comp| comp.is_due) { return self.stale(id) } }
            Kind::Text(_) | Kind::Field(_) => if old.text() != env.text() { self.stale(id) },
            _ => {}
        }
        let inner = self.env_within(id, env, true);
        let tx = self.tx_within(id, tx);
        for kid in self.node(id).kids.clone() { self.hand_down(kid, &inner, tx) }
    }

    // MARK: Coming and going

    /// What something says about how it comes and goes, or what is in it, as far as it is one thing.
    fn transition(&self, mut id: NodeId) -> Option<Transition> {
        loop {
            let node = self.node(id);
            match &node.kind { Kind::Transition(how) => return Some(how.clone()), Kind::Matched(_) => return Some(Transition::Identity), Kind::View(_) | Kind::Moving { .. } | Kind::Barrier => {}, kind if kind.is_around() => {}, _ => return None }
            id = *node.kids.first()?;
        }
    }

    fn enter(&mut self, id: NodeId, tx: Tx) { self.pass(id, tx, false); }

    /// Starts to come or to go. Returns whether there is anything to see of it.
    fn pass(&mut self, id: NodeId, tx: Tx, leaves: bool) -> bool {
        // Most of what is built comes with what is around it.
        if !self.node(self.node(id).parent.unwrap_or(0)).has_place && !self.is_over_window(id) { return false }
        let how = self.transition(id);
        let (how, animation) = resolve(how.unwrap_or(Transition::Opacity), leaves, tx.now);
        let Some(animation) = animation.filter(|_| how != Transition::Identity && !self.is_nothing(id)) else { return false };
        let now = self.now;
        let node = self.node_mut(id);
        let from = match &node.trans { Some(trans) => trans.way.at(now).0[0], None => if leaves { 1.0 } else { 0.0 } };
        let way = Way::new(&[from], &[if leaves { 0.0 } else { 1.0 }], animation, now, node.trans.as_ref().map(|trans| &trans.way));
        node.trans = Some(Box::new(Trans { how, way, leaves }));
        self.moving.push(id);
        self.is_dirty = true;
        true
    }

    fn leave(&mut self, parent: NodeId, id: NodeId, place: usize, tx: Tx) {
        let place = if matches!(self.node(parent).kind, Kind::Portal) { place.max(1) } else { place };
        self.is_dirty = true;
        self.keep_places(id);
        if self.node(id).has_place && self.pass(id, tx, true) { self.node_mut(parent).ghosts.push((place, id)) } else { self.remove(id) }
    }

    /// For the one that comes in its place: where it was.
    fn keep_places(&mut self, id: NodeId) {
        if let Kind::Matched(name) = self.node(id).kind { let was = self.global(id); self.left.insert(name, was); }
        for kid in self.node(id).kids.clone() { self.keep_places(kid) }
    }

    fn come_back(&mut self, id: NodeId, el: El, env: &Env, tx: Tx) {
        let now = self.now;
        let part = self.node_mut(id).trans.take();
        if let Some(mut trans) = part {
            let (how, animation) = resolve(self.transition(id).unwrap_or(Transition::Opacity), false, tx.now);
            if let Some(animation) = animation {
                let way = Way::new(&trans.way.at(now).0, &[1.0], animation, now, Some(&trans.way));
                (trans.how, trans.way, trans.leaves) = (how, way, false);
                self.node_mut(id).trans = Some(trans);
                self.moving.push(id);
            }
        }
        // While it went, nothing in it was built.
        self.wake(id);
        self.update(id, el, env, tx);
    }
    fn wake(&mut self, id: NodeId) {
        let age = self.age(id);
        if let Some(comp) = &mut self.node_mut(id).comp && !comp.is_due { comp.is_due = true; self.inbox.due.borrow_mut().push((id, age)) }
        for kid in self.node(id).kids.clone() { self.wake(kid) }
    }

    /// Lets go of something and of everything in it.
    pub(crate) fn remove(&mut self, id: NodeId) {
        let node = self.node_mut(id);
        let (kids, ghosts) = (std::mem::take(&mut node.kids), std::mem::take(&mut node.ghosts));
        for kid in kids { self.remove(kid) }
        for (_, ghost) in ghosts { self.remove(ghost) }
        let node = self.node_mut(id);
        let age = node.age;
        node.age = node.age.wrapping_add(1);
        let kind = std::mem::replace(&mut node.kind, Kind::Empty);
        let (comp, task, found) = (node.comp.take(), node.task.take(), node.found.take());
        (node.lazy, node.scroll, node.editor, node.laid, node.moves, node.numbers, node.trans, node.chosen, node.inner_env) = (None, None, None, None, None, None, None, None, None);
        *node.path.borrow_mut() = None;
        node.sizes.clear();
        node.env = Env::default();
        self.free.push(id);
        match &kind {
            Kind::Gone(act) => { let act = act.clone(); self.acts.push(Box::new(move || act())) }
            Kind::Placed(place) => { self.places.retain(|one| *one != id); if place.0.get() == Some((id, age)) { place.0.set(None) } }
            Kind::Scroll(_) => self.scrolls.retain(|one| *one != id),
            Kind::Probe(_) => self.probes.retain(|one| *one != id),
            Kind::Shortcut(..) => self.shortcuts.retain(|one| *one != id),
            Kind::Barrier => self.barriers.retain(|one| *one != id),
            Kind::Portal => self.portals.retain(|one| *one != id),
            Kind::Lazy(_) => self.lazies.retain(|one| *one != id),
            Kind::Matched(name) => if let Some(all) = self.names.get_mut(name) { all.retain(|one| *one != id); if all.is_empty() { self.names.remove(name); } },
            _ => {}
        }
        // What they hold may reach back to here when it goes, so it goes later.
        if comp.is_some() || task.is_some() || found.is_some() || matches!(kind, Kind::View(_)) { self.acts.push(Box::new(move || { if let Some(task) = task { task.cancel() } drop((kind, comp, found)) })) }
    }

    // MARK: Lazy stacks

    fn sync_lazy(&mut self, id: NodeId, els: Vec<El>, env: &Env, tx: Tx) {
        let mut flat = Vec::with_capacity(els.len());
        fn add(el: El, all: &mut Vec<El>) { match el.kind { Kind::Empty => {} Kind::Group => for kid in el.kids { add(kid, all) }, _ => all.push(el) } }
        for el in els { add(el, &mut flat) }
        self.env_within(id, env, true);
        let lazy = self.node_mut(id).lazy_mut();
        let (old, made) = (std::mem::take(&mut lazy.els), std::mem::take(&mut lazy.made));
        let is_same = old.len() == flat.len() && old.iter().zip(&flat).all(|(one, two)| one.key == two.key);
        let mut kept = Vec::with_capacity(made.len());
        if is_same { for (at, kid) in made { if self.fits(kid, &flat[at]) { self.update(kid, flat[at].clone(), env, tx); kept.push((at, kid)) } else { self.leave(id, kid, usize::MAX, tx) } } } else {
            let places: FxHashMap<Key, usize> = flat.iter().enumerate().rev().map(|(at, el)| (el.key, at)).collect();
            for (at, kid) in made {
                match places.get(&old[at].key) {
                    Some(now) if self.fits(kid, &flat[*now]) && !kept.iter().any(|(at, _)| at == now) => { self.update(kid, flat[*now].clone(), env, tx); kept.push((*now, kid)) }
                    _ => self.leave(id, kid, usize::MAX, tx),
                }
            }
            kept.sort_unstable();
            let known: FxHashSet<Key> = old.iter().map(|el| el.key).collect();
            let lazy = self.node_mut(id).lazy_mut();
            if lazy.columns == 1 {
                let extents = std::mem::take(&mut lazy.extents);
                lazy.extents = vec![None; flat.len()];
                for (at, el) in old.iter().enumerate() { if let (Some(now), Some(extent)) = (places.get(&el.key), extents.get(at)) { lazy.extents[*now] = *extent } }
            }
            if tx.now.is_some() && !old.is_empty() { lazy.fresh = flat.iter().map(|el| el.key).filter(|key| !known.contains(key)).collect() }
            self.stale(id);
        }
        let node = self.node_mut(id);
        node.kids = kept.iter().map(|(_, kid)| *kid).collect();
        let lazy = node.lazy_mut();
        (lazy.els, lazy.made) = (flat, kept);
    }

    /// Makes what comes near to where it can be seen, and lets go of what is far away. Returns whether anything is different.
    fn fill_lazies(&mut self, tx: Tx) -> bool {
        let mut is_other = false;
        for id in self.lazies.clone() {
            let Kind::Lazy(spec) = &self.node(id).kind else { continue };
            let (axis, count) = (spec.axis, self.node(id).lazy().els.len());
            if count == 0 || self.is_leaving(id) { continue }
            let down = axis == pplay_draw::Axis::Down;
            let along = |at: Point| if down { at.y } else { at.x };
            // Where it begins in the page that scrolls, and what is seen of that.
            let (mut start, mut around, mut seen) = (0.0, Some(id), None);
            while let Some(at) = around {
                let node = self.node(at);
                if let Kind::Scroll(spec) = &node.kind && spec.axis == axis { let state = node.scroll.as_ref().unwrap(); seen = Some((at, state.offset, state.seen)); break }
                start += along(node.at);
                around = node.parent;
            }
            let lazy = self.node(id).lazy();
            let columns = lazy.columns.max(1);
            if lazy.starts.is_empty() { continue }
            let rows = lazy.starts.len();
            let row_at = |to: f64| lazy.starts.partition_point(|start| *start <= to).saturating_sub(1);
            let (first, last, keep_first, keep_last) = match seen {
                None => (0, rows - 1, 0, rows - 1),
                Some((_, offset, seen)) => {
                    let (from, more) = (offset - start, (seen * 0.5).max(100.0));
                    (row_at(from - more), row_at(from + seen + more), row_at(from - seen * 2.0 - 400.0), row_at(from + seen * 3.0 + 400.0))
                }
            };
            let (first, last) = (first * columns, ((last + 1) * columns).min(count));
            let far: Vec<NodeId> = lazy.made.iter().filter(|(at, _)| *at < keep_first * columns || *at >= (keep_last + 1) * columns).map(|(_, kid)| *kid).collect();
            let missing: Vec<usize> = { let mut made = lazy.made.iter().map(|(at, _)| *at).peekable(); (first..last).filter(|at| { while made.peek().is_some_and(|one| one < at) { made.next(); } made.peek() != Some(at) }).collect() };
            if far.is_empty() && missing.is_empty() { self.node_mut(id).lazy_mut().fresh.clear(); continue }
            // The first one that can be seen stays where it is, whatever those before it turn out to take.
            let anchor = seen.and_then(|(scroll, offset, _)| lazy.made.iter().find(|(at, kid)| lazy.starts[at / columns] + start >= offset - 0.5 && self.node(*kid).has_place && !far.contains(kid)).map(|(_, kid)| (scroll, *kid, along(self.node(*kid).at))));
            let env = self.node(id).inner_env.clone().unwrap_or_else(|| self.node(id).env.clone());
            let (mut made, els) = (lazy.made.clone(), missing.iter().map(|at| (*at, lazy.els[*at].clone())).collect::<Vec<_>>());
            let fresh = std::mem::take(&mut self.node_mut(id).lazy_mut().fresh);
            for kid in &far { self.remove(*kid) }
            made.retain(|(_, kid)| !far.contains(kid));
            for (at, el) in els {
                let key = el.key;
                let ghost = self.node(id).ghosts.iter().position(|(_, ghost)| self.fits(*ghost, &el));
                let kid = match ghost {
                    Some(at) => { let (_, kid) = self.node_mut(id).ghosts.remove(at); self.come_back(kid, el, &env, tx); kid }
                    None => self.build(el, id, &env),
                };
                if fresh.contains(&key) { self.enter(kid, tx) }
                made.push((at, kid));
            }
            made.sort_unstable();
            let node = self.node_mut(id);
            node.kids = made.iter().map(|(_, kid)| *kid).collect();
            node.lazy_mut().made = made;
            self.stale(id);
            is_other = true;
            if let Some((scroll, kid, was)) = anchor {
                // Only this stack is laid out now, to see whether what is before it takes more or less than it was thought to.
                if let Some(prop) = self.node(id).arranged {
                    let plan = self.plan_lazy(id, prop);
                    if let Some((_, at, _)) = plan.kids.iter().find(|one| one.0 == kid) {
                        let by = along(*at) - was;
                        if by.abs() > 0.01 && tx.now.is_none() { let state = self.node_mut(scroll).scroll_mut(); state.offset += by; if let Some(way) = &mut state.way { way.shift(&[by]) } if let Some(wanted) = &mut state.wanted { *wanted += by } }
                    }
                }
            }
        }
        is_other
    }

    // MARK: Every picture

    fn lay_out(&mut self, tx: Tx) {
        let mut tx = tx;
        for _ in 0..8 {
            if self.node(self.root).is_stale {
                let window = self.window;
                self.node_mut(self.root).size = window;
                self.arrange(self.root, Prop::of(window), tx);
                self.is_dirty = true;
            }
            for id in self.portals.clone() { self.arrange_over(id, tx) }
            self.mark += 1;
            let is_other = self.fill_lazies(tx);
            self.grant_wishes();
            if !is_other && !self.node(self.root).is_stale { break }
            tx = Tx::NONE;
        }
        if !self.left.is_empty() { self.fly(Tx::of(tx.outer)) }
        self.round = self.round.wrapping_add(1);
    }

    /// What lies over the window has all of it, whatever the one that it belongs to has.
    fn arrange_over(&mut self, id: NodeId, tx: Tx) {
        let window = self.window;
        let tx = self.tx_at(id, tx);
        for kid in self.node(id).kids.iter().skip(1).copied().collect::<SmallVec<[NodeId; 2]>>() {
            let node = self.node(kid);
            if !node.is_stale && node.arranged == Some(Prop::of(window)) { continue }
            self.put(kid, Point::ZERO, window, tx);
            self.arrange(kid, Prop::of(window), tx);
            self.is_dirty = true;
        }
    }

    /// Whether this one lies over the window rather than in what is around it.
    pub(crate) fn is_over_window(&self, id: NodeId) -> bool {
        self.node(id).parent.is_some_and(|parent| { let parent = self.node(parent); matches!(parent.kind, Kind::Portal) && parent.kids.first() != Some(&id) })
    }

    /// Lets those with a name begin where the one before them was.
    fn fly(&mut self, tx: Tx) {
        let now = self.now;
        for (name, was) in std::mem::take(&mut self.left) {
            let Some(id) = self.names.get(&name).and_then(|all| all.iter().rev().find(|id| !self.is_leaving(**id))).copied() else { continue };
            let tx = self.tx_at(id, tx);
            let Some(animation) = tx.now else { continue };
            let node = self.node(id);
            if node.moves.is_some() { continue }
            let Some(back) = self.to_window(node.parent.unwrap_or(0), true).inverse() else { continue };
            let from = back.rect(was);
            let node = self.node_mut(id);
            let to = [node.at.x, node.at.y, node.size.w, node.size.h];
            if (from.x - to[0]).abs() + (from.y - to[1]).abs() + (from.w - to[2]).abs() + (from.h - to[3]).abs() < 0.5 { continue }
            node.moves = Some(Box::new(Way::new(&[from.x, from.y, from.w, from.h], &to, animation, now, None)));
            self.moving.push(id);
        }
    }

    /// Gives something its place, and lets it go there from where it was.
    pub(crate) fn put(&mut self, id: NodeId, at: Point, size: Size, tx: Tx) {
        let now = self.now;
        let node = self.node_mut(id);
        if node.has_place && (node.at != at || node.size != size) {
            let to = [at.x, at.y, size.w, size.h];
            let is_seen = !matches!(node.kind, Kind::Spacer(_) | Kind::Empty);
            match tx.now {
                Some(animation) if is_seen && to.iter().all(|one| one.is_finite()) => {
                    let from = node.shown(now);
                    node.moves = Some(Box::new(Way::new(&[from.x, from.y, from.w, from.h], &to, animation, now, node.moves.as_deref())));
                    self.moving.push(id);
                }
                // It goes on as it did, to the other place.
                _ => if let Some(way) = &mut node.moves { let by: Values = to.iter().zip(way.end()).map(|(to, end)| to - end).collect(); way.shift(&by) },
            }
        }
        let node = self.node_mut(id);
        (node.at, node.size, node.has_place) = (at, size, true);
    }

    fn grant_wishes(&mut self) {
        for id in self.scrolls.clone() {
            let Kind::Scroll(spec) = self.node(id).kind.clone() else { continue };
            let Some(reader) = &spec.reader else { continue };
            if reader.0.wish.borrow().is_none() || !self.node(id).has_place { continue }
            let Some(wish) = reader.0.wish.borrow_mut().take() else { continue };
            let now = self.now;
            let down = spec.axis == pplay_draw::Axis::Down;
            match wish {
                Wish::To(to, animation) => self.node_mut(id).scroll_mut().go(to, animation, now),
                Wish::Edge(is_end, animation) => { let state = self.node_mut(id).scroll_mut(); let to = if is_end { state.most() } else { 0.0 }; state.go(to, animation, now) }
                Wish::Element(key, anchor, animation) => if let Some(area) = self.find_in(id, key) {
                    let part = if down { anchor.y } else { anchor.x };
                    let (start, long) = if down { (area.y, area.h) } else { (area.x, area.w) };
                    let state = self.node_mut(id).scroll_mut();
                    let to = start + long * part - state.seen * part;
                    state.go(to, animation, now);
                },
            }
            self.is_dirty = true;
        }
    }

    /// Where the element with this number is in a page that scrolls, from its upper left corner, also when it isn't there yet.
    fn find_in(&self, scroll: NodeId, key: u64) -> Option<Rect> {
        fn look(tree: &Tree, id: NodeId, at: Point, key: u64) -> Option<Rect> {
            let node = tree.node(id);
            let here = point(at.x + node.at.x, at.y + node.at.y);
            let is_it = node.key.number() == key || matches!(&node.kind, Kind::Name(name) if Key::id(&**name).number() == key);
            if is_it { return Some(rect(here.x, here.y, node.size.w, node.size.h)) }
            if let Some(found) = node.kids.iter().find_map(|kid| look(tree, *kid, here, key)) { return Some(found) }
            if let Kind::Lazy(spec) = &node.kind {
                let lazy = node.lazy();
                let number = lazy.els.iter().position(|el| el.key.number() == key)? / lazy.columns.max(1);
                let (start, end) = (*lazy.starts.get(number)?, lazy.starts.get(number + 1).map(|next| next - spec.gap));
                return Some(if spec.axis == pplay_draw::Axis::Down { rect(here.x, here.y + start, node.size.w, end.unwrap_or(node.size.h) - start) } else { rect(here.x + start, here.y, end.unwrap_or(node.size.w) - start, node.size.h) });
            }
            None
        }
        self.node(scroll).kids.iter().find_map(|kid| look(self, *kid, Point::ZERO, key))
    }

    /// Asks everything that wants to know where it is.
    fn look_around(&mut self) {
        for id in self.places.clone() { if let Kind::Placed(place) = &self.node(id).kind { place.2.set(self.node(id).has_place.then(|| self.global(id))) } }
        for id in self.probes.clone() {
            let Kind::Probe(probe) = self.node(id).kind.clone() else { continue };
            if !self.node(id).has_place { continue }
            let geo = self.geo(id);
            let mut found = self.node_mut(id).found.take();
            let act = probe(&geo, &mut found);
            self.node_mut(id).found = found;
            if let Some(act) = act { self.acts.push(act) }
        }
    }

    /// Moves everything that moves on to this moment. Returns whether something still does.
    fn step(&mut self, now: Instant) -> bool {
        self.now = now;
        let mut moving = std::mem::take(&mut self.moving);
        moving.sort_unstable();
        moving.dedup();
        if !moving.is_empty() { self.is_dirty = true }
        let mut is_moving = false;
        for id in moving {
            if id as usize >= self.nodes.len() || !self.node(id).is_moving() { continue }
            let node = self.node_mut(id);
            if node.moves.as_ref().is_some_and(|way| way.at(now).1) { node.moves = None }
            let at = node.numbers.as_ref().map(|way| way.at(now));
            if at.as_ref().is_some_and(|at| at.1) { node.numbers = None }
            let is_over = node.trans.as_ref().is_some_and(|trans| trans.way.at(now).1);
            if is_over {
                let trans = self.node_mut(id).trans.take().unwrap();
                if trans.leaves {
                    if let Some(parent) = self.node(id).parent { self.node_mut(parent).ghosts.retain(|(_, ghost)| *ghost != id) }
                    self.remove(id);
                    continue;
                }
            }
            if let (Some((at, _)), Kind::Moving { .. }) = (&at, &self.node(id).kind) { self.build_moving(id, at, Tx::NONE) }
            if self.node(id).is_moving() { self.moving.push(id); is_moving = true }
        }
        for id in self.scrolls.clone() { if self.node_mut(id).scroll_mut().step(now) { self.is_dirty = true; is_moving = true } }
        is_moving
    }

    // MARK: Where things are

    /// From what is in a node to the node itself.
    pub(crate) fn inner(&self, id: NodeId) -> Xf {
        let node = self.node(id);
        let size = node.shown(self.now).size();
        let shown = |usual: &[f64]| node.numbers.as_ref().map(|way| way.at(self.now).0).unwrap_or_else(|| usual.into());
        match &node.kind {
            Kind::Offset(x, y) => { let at = shown(&[*x, *y]); Xf::moved(at[0], at[1]) }
            Kind::Scale { x, y, at } => { let by = shown(&[*x, *y]); Xf::scaled(by[0], by[1]).around(size.rect().at(*at)) }
            Kind::Turn { degrees, at } => { let by = shown(&[*degrees]); Xf::turned(by[0]).around(size.rect().at(*at)) }
            Kind::Scroll(spec) => { let offset = node.scroll.as_ref().map_or(0.0, |state| state.offset); if spec.axis == pplay_draw::Axis::Down { Xf::moved(0.0, -offset) } else { Xf::moved(-offset, 0.0) } }
            _ => Xf::ID,
        }
    }

    /// From a node to the window, or from what is in it.
    pub(crate) fn to_window(&self, id: NodeId, from_inside: bool) -> Xf {
        let mut xf = if from_inside { self.inner(id) } else { Xf::ID };
        let mut at = Some(id);
        while let Some(id) = at {
            let node = self.node(id);
            let shown = node.shown(self.now);
            xf = Xf::moved(shown.x, shown.y).then_in(xf);
            if self.is_over_window(id) { break }
            at = node.parent;
            if let Some(parent) = at { let inner = self.inner(parent); if inner != Xf::ID { xf = inner.then_in(xf) } }
        }
        xf
    }

    pub(crate) fn global(&self, id: NodeId) -> Rect { let size = self.node(id).shown(self.now).size(); self.to_window(id, false).rect(size.rect()) }

    pub(crate) fn geo(&self, id: NodeId) -> Geo {
        let size = self.node(id).size;
        let global = self.to_window(id, false).rect(size.rect());
        let (mut xf, mut at, mut scroll_size, mut in_scroll) = (Xf::ID, id, self.window, None);
        loop {
            let node = self.node(at);
            xf = Xf::moved(node.at.x, node.at.y).then_in(xf);
            if self.is_over_window(at) { break }
            let Some(parent) = node.parent else { break };
            xf = self.inner(parent).then_in(xf);
            if matches!(self.node(parent).kind, Kind::Scroll(_)) { (in_scroll, scroll_size) = (Some(xf.rect(size.rect())), self.node(parent).size); break }
            at = parent;
        }
        Geo { size, global, in_scroll: in_scroll.unwrap_or(global), scroll_size, window: self.window, safe: self.safe }
    }

    /// The letters of a text in so much room.
    pub(crate) fn letters(&self, id: NodeId, prop: Prop) -> Rc<Laid> {
        let node = self.node(id);
        let Kind::Text(words) = &node.kind else { unreachable!() };
        // A hair more, because the sum of a few widths isn't always exactly what it was.
        let room = |room: Option<f64>| room.filter(|room| room.is_finite()).map(|room| room + 0.01);
        pplay_text::lay_out(words, node.env.text(), room(prop.w), room(prop.h), self.scale)
    }

    /// An element with this name, or a button or text with these words, for tests and tools.
    pub fn find(&self, name: &str) -> Option<Rect> { self.find_node(name).map(|id| self.global(id)) }
    pub(crate) fn find_node(&self, name: &str) -> Option<NodeId> {
        fn look(tree: &Tree, id: NodeId, fits: &dyn Fn(&Kind) -> bool) -> Option<NodeId> {
            let node = tree.node(id);
            if fits(&node.kind) { return Some(id) }
            if let Some(chosen) = node.chosen { return look(tree, chosen, fits) }
            node.kids.iter().rev().find_map(|kid| look(tree, *kid, fits))
        }
        look(self, self.root, &|kind| matches!(kind, Kind::Name(known) if &**known == name))
            .or_else(|| look(self, self.root, &|kind| matches!(kind, Kind::Says(says) if says.label.as_deref() == Some(name))))
            .or_else(|| look(self, self.root, &|kind| matches!(kind, Kind::Text(words) if words.string() == name)))
    }
}

impl Comp {
    fn reads_other(&self, old: &Env, new: &Env) -> bool {
        (self.has_text && (old.text() != new.text() || old.is_enabled() != new.is_enabled())) || self.keys.iter().any(|key| match (old.raw(*key), new.raw(*key)) { (Some(one), Some(two)) => !one.is(two), (None, None) => false, _ => true })
    }
}

/// Brings everything to this moment and draws it. Returns whether another picture should follow at once.
pub fn frame(cell: &Rc<TreeCell>, scene: &mut Scene) -> bool {
    let is_moving = { let mut tree = cell.borrow_mut(); let now = clock::now(); tree.step(now) };
    settle(cell, None);
    let was_hovering = crate::input::look_again(cell);
    if was_hovering { settle(cell, None) }
    let mut tree = cell.borrow_mut();
    tree.is_dirty = false;
    tree.paint(scene);
    is_moving || tree.inbox.asks.get()
}

/// Whether a new picture would look different.
pub fn needs_frame(cell: &Rc<TreeCell>) -> bool { let tree = cell.borrow(); tree.is_dirty || !tree.moving.is_empty() || tree.inbox.asks.get() || tree.scrolls.iter().any(|id| tree.node(*id).scroll.as_ref().is_some_and(|state| state.way.is_some())) }

/// Which half of a transition counts, and how it moves.
fn resolve(how: Transition, leaves: bool, animation: Option<Animation>) -> (Transition, Option<Animation>) {
    match how {
        Transition::Apart { coming, going } => resolve(if leaves { (*going).clone() } else { (*coming).clone() }, leaves, animation),
        Transition::Timed(how, own) => { let (how, _) = resolve((*how).clone(), leaves, Some(own)); (how, Some(own)) }
        Transition::Both(one, two) => {
            let ((one, first), (two, second)) = (resolve((*one).clone(), leaves, animation), resolve((*two).clone(), leaves, animation));
            (match (one, two) { (Transition::Identity, other) | (other, Transition::Identity) => other, (one, two) => one.and(two) }, first.or(second))
        }
        how => (how, animation),
    }
}

/// The numbers of an element that can be on their way from one to another.
pub(crate) fn numbers(kind: &Kind) -> Option<Values> {
    fn color(color: Color, to: &mut Values) { let [r, g, b, a] = color.parts(); to.extend([r * a, g * a, b * a, a]) }
    fn corners(shape: &Shape, to: &mut Values) {
        match shape { Shape::Rect(by) => to.extend([by.top_leading, by.top_trailing, by.bottom_trailing, by.bottom_leading]), Shape::Inset(shape, by) => { to.push(*by); corners(shape, to) } _ => {} }
    }
    let mut all = Values::new();
    match kind {
        Kind::Opacity(opacity) => all.push(*opacity),
        Kind::Offset(x, y) => all.extend([*x, *y]),
        Kind::Scale { x, y, .. } => all.extend([*x, *y]),
        Kind::Turn { degrees, .. } => all.push(*degrees),
        Kind::Blur(radius) => all.push(*radius),
        Kind::Saturation(by) => all.push(*by),
        Kind::Shadow { color: of, radius, x, y } => { color(*of, &mut all); all.extend([*radius, *x, *y]) }
        Kind::Foreground(Fill::Solid(of)) => color(*of, &mut all),
        Kind::Clip(shape) => corners(shape, &mut all),
        Kind::Shape(spec) => {
            corners(&spec.shape, &mut all);
            if let Some(Fill::Solid(of)) = &spec.fill { color(*of, &mut all) }
            match &spec.line { Some(ShapeLine::Inside(width)) => all.push(*width), Some(ShapeLine::On(line)) => all.push(line.width), None => {} }
            if let Some((from, to)) = spec.trim { all.extend([from, to]) }
        }
        Kind::Moving { values, .. } => all.extend(values.iter().copied()),
        _ => return None,
    }
    (!all.is_empty()).then_some(all)
}

/// The same element with other numbers, in the order of [`numbers`].
pub(crate) fn with_numbers(kind: &Kind, by: &[f64]) -> Kind {
    let mut by = by.iter().copied();
    let mut next = move || by.next().unwrap_or(0.0);
    fn color(next: &mut dyn FnMut() -> f64) -> Color { let (r, g, b, a) = (next(), next(), next(), next().clamp(0.0, 1.0)); if a <= 0.0 { Color::CLEAR } else { Color::from_parts(&[r / a, g / a, b / a, a]) } }
    fn corners(shape: &Shape, next: &mut dyn FnMut() -> f64) -> Shape {
        match shape {
            Shape::Rect(by) => Shape::Rect(pplay_draw::Corners { top_leading: next().max(0.0), top_trailing: next().max(0.0), bottom_trailing: next().max(0.0), bottom_leading: next().max(0.0), round: by.round }),
            Shape::Inset(shape, _) => { let by = next(); Shape::Inset(Rc::new(corners(shape, next)), by) }
            other => other.clone(),
        }
    }
    match kind {
        Kind::Opacity(_) => Kind::Opacity(next()),
        Kind::Blur(_) => Kind::Blur(next().max(0.0)),
        Kind::Saturation(_) => Kind::Saturation(next().max(0.0)),
        Kind::Shadow { .. } => { let of = color(&mut next); Kind::Shadow { color: of, radius: next().max(0.0), x: next(), y: next() } }
        Kind::Foreground(_) => Kind::Foreground(Fill::Solid(color(&mut next))),
        Kind::Clip(shape) => Kind::Clip(corners(shape, &mut next)),
        Kind::Shape(spec) => {
            let mut spec = spec.clone();
            spec.shape = corners(&spec.shape, &mut next);
            if let Some(Fill::Solid(_)) = &spec.fill { spec.fill = Some(Fill::Solid(color(&mut next))) }
            match &mut spec.line { Some(ShapeLine::Inside(width)) => *width = next().max(0.0), Some(ShapeLine::On(line)) => line.width = next().max(0.0), None => {} }
            if spec.trim.is_some() { spec.trim = Some((next(), next())) }
            Kind::Shape(spec)
        }
        other => other.clone(),
    }
}
