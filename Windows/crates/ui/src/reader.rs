//! The page in words, for those who hear the screen: a tree of what `Says` tells, for the screen readers of Windows.
//!
//! What can be pressed is one thing with all of its words. Something with words of its own (`.accessibility_label`) is called by those. Everything
//! else is there as plain text, in the order in which it is laid out.

use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use pplay_window::accesskit::{self, Action, ActionData, ActionRequest, CustomAction, Live, Node, NodeId as Id, Role as Part, Toggled, TreeId, TreeInfo, TreeUpdate};

use crate::el::Kind;
use crate::says::{Role, Says};
use crate::tree::{NodeId, Tree, TreeCell};

const ROOT: Id = Id(1);
const NEWS: Id = Id(2);

thread_local! { static SAID: RefCell<String> = const { RefCell::new(String::new()) }; }

/// Says it at once, whatever has the focus. Swift's `AccessibilityNotification.Announcement`.
pub fn announce(words: &str) { SAID.with(|said| *said.borrow_mut() = words.into()) }

/// What an element is called, gathered from everything around it.
fn merged(outer: Option<Rc<Says>>, inner: &Rc<Says>) -> Rc<Says> {
    let Some(outer) = outer else { return inner.clone() };
    Rc::new(Says {
        label: outer.label.clone().or_else(|| inner.label.clone()), value: outer.value.clone().or_else(|| inner.value.clone()), hint: outer.hint.clone().or_else(|| inner.hint.clone()),
        role: outer.role.or(inner.role), is_selected: outer.is_selected.or(inner.is_selected), is_hidden: outer.is_hidden || inner.is_hidden, is_whole: outer.is_whole || inner.is_whole,
        actions: if outer.actions.is_empty() { inner.actions.clone() } else { outer.actions.clone() }, adjusts: outer.adjusts.clone().or_else(|| inner.adjusts.clone()),
        priority: outer.priority + inner.priority,
    })
}

struct Walk<'a> { tree: &'a Tree, all: Vec<(Id, Node)> }

impl Walk<'_> {
    fn id(&self, id: NodeId) -> Id { Id((self.tree.age(id) as u64 + 1) << 32 | id as u64) }

    fn kids(&self, id: NodeId) -> Vec<NodeId> { let node = self.tree.node(id); match node.chosen { Some(chosen) => vec![chosen], None => node.kids.to_vec() } }

    fn is_unseen(&self, id: NodeId) -> bool {
        let node = self.tree.node(id);
        !node.has_place || match &node.kind { Kind::Opacity(opacity) => *opacity < 0.01, Kind::Says(says) => says.is_hidden, _ => false }
    }

    /// What can be pressed, typed in or tapped inside of an element, at most two of them.
    fn handles(&self, id: NodeId, found: &mut Vec<NodeId>) {
        if found.len() > 1 || self.is_unseen(id) { return }
        if matches!(self.tree.node(id).kind, Kind::Press(..) | Kind::Field(_)) { found.push(id); return }
        for kid in self.kids(id) { self.handles(kid, found) }
    }

    /// All the words in an element, one after the other.
    fn words(&self, id: NodeId, to: &mut Vec<String>) {
        if self.is_unseen(id) { return }
        match &self.tree.node(id).kind {
            Kind::Text(words) => { let words = words.string(); if !words.trim().is_empty() { to.push(words.trim().into()) } return }
            Kind::Says(says) if says.label.is_some() || says.value.is_some() => { to.extend([&says.label, &says.value].into_iter().flatten().map(|words| words.to_string())); return }
            _ => {}
        }
        for kid in self.kids(id) { self.words(kid, to) }
    }

    fn add(&mut self, id: NodeId, says: Option<&Says>, kids: Vec<Id>, is_pressed: bool) -> Id {
        let (me, node) = (self.id(id), self.tree.node(id));
        let plain = Says::default();
        let says = says.unwrap_or(&plain);
        let mut out = Node::new(match says.role {
            Some(Role::Button) => Part::Button, Some(Role::Link) => Part::Link, Some(Role::Heading) => Part::Heading, Some(Role::Image) => Part::Image, Some(Role::Toggle) => Part::Switch,
            Some(Role::Slider) => Part::Slider, Some(Role::Field) => Part::TextInput, Some(Role::Tab) => Part::Tab, Some(Role::List) => Part::List, Some(Role::Menu) => Part::Menu,
            Some(Role::Dialog) => Part::Dialog, Some(Role::Progress) => Part::ProgressIndicator,
            None if is_pressed => Part::Button, None if kids.is_empty() => Part::Label, None => Part::Group,
        });
        let words = match (&says.label, kids.is_empty()) {
            (Some(label), _) => Some(label.to_string()),
            (None, true) => { let mut words = vec![]; self.words(id, &mut words); Some(words.join(", ")) }
            (None, false) => None,
        };
        if let Kind::Field(field) = &node.kind {
            out.set_role(if field.is_secret { Part::PasswordInput } else if field.lines > 1 { Part::MultilineTextInput } else { Part::TextInput });
            if !field.is_secret { out.set_value(field.text.get()) }
            out.set_placeholder(&*field.prompt);
            out.add_action(Action::SetValue);
            out.set_label(says.label.as_deref().unwrap_or(&field.prompt));
        } else if let Some(words) = words {
            // Plain text is a value, and everything else has it as its name.
            if out.role() == Part::Label { out.set_value(words) } else { out.set_label(words) }
        }
        if let Some(value) = &says.value { if says.role == Some(Role::Toggle) { out.set_state_description(&**value) } else { out.set_value(&**value) } }
        if let Some(hint) = &says.hint { out.set_description(&**hint) }
        match (says.role, says.is_selected) {
            (Some(Role::Toggle), Some(is_on)) => out.set_toggled(if is_on { Toggled::True } else { Toggled::False }),
            (_, Some(is_selected)) => out.set_selected(is_selected),
            _ => {}
        }
        if is_pressed { out.add_action(Action::Click); out.add_action(Action::Focus) }
        if matches!(node.kind, Kind::Field(_)) { out.add_action(Action::Focus) }
        if says.adjusts.is_some() { out.add_action(Action::Increment); out.add_action(Action::Decrement) }
        if !says.actions.is_empty() {
            out.add_action(Action::CustomAction);
            out.set_custom_actions(says.actions.iter().enumerate().map(|(at, (name, _))| CustomAction { id: at as i32, description: name.to_string() }).collect::<Vec<_>>());
        }
        out.add_action(Action::ScrollIntoView);
        if !node.env.is_enabled() { out.set_disabled() }
        let (area, scale) = (self.tree.global(id), self.tree.scale);
        out.set_bounds(accesskit::Rect { x0: area.x * scale, y0: area.y * scale, x1: area.max_x() * scale, y1: area.max_y() * scale });
        out.set_children(kids);
        self.all.push((me, out));
        me
    }

    /// Everything in an element that is heard.
    fn look(&mut self, id: NodeId, around: Option<Rc<Says>>, to: &mut Vec<(f64, Id)>) {
        if self.is_unseen(id) { return }
        let tree = self.tree;
        match &tree.node(id).kind {
            Kind::Says(says) => {
                let says = merged(around, says);
                // Around others like it, the innermost one has the words of all.
                if let [kid] = self.kids(id)[..] && matches!(tree.node(kid).kind, Kind::Says(_)) { return self.look(kid, Some(says), to) }
                let mut handles = vec![];
                self.handles(id, &mut handles);
                match handles[..] {
                    [] if says.is_whole || says.label.is_some() || says.role.is_some() || says.adjusts.is_some() || !says.actions.is_empty() => { let me = self.add(id, Some(&says), vec![], false); to.push((says.priority, me)) }
                    [one] if says.is_whole || says.role.is_some() || says.label.is_some() => {
                        let is_pressed = matches!(tree.node(one).kind, Kind::Press(..));
                        // The words are those of the whole, not only of the part that can be pressed.
                        let says = if says.label.is_none() && is_pressed { let mut words = vec![]; self.words(id, &mut words); Says { label: Some(words.join(", ").into()), ..(*says).clone() } } else { (*says).clone() };
                        let me = self.add(one, Some(&says), vec![], is_pressed);
                        to.push((says.priority, me));
                    }
                    [_, _, ..] if says.is_whole => { let me = self.add(id, Some(&says), vec![], false); to.push((says.priority, me)) }
                    [_, _, ..] if says.label.is_some() || says.role.is_some() => {
                        let mut inside = vec![];
                        for kid in self.kids(id) { self.look(kid, None, &mut inside) }
                        let me = self.add(id, Some(&says), in_order(inside), false);
                        to.push((says.priority, me));
                    }
                    _ => for kid in self.kids(id) { self.look(kid, Some(says.clone()), to) },
                }
            }
            Kind::Press(..) | Kind::Field(_) => {
                let is_pressed = matches!(tree.node(id).kind, Kind::Press(..));
                let mut says = around.unwrap_or_default();
                // What is inside of a button can say what it is.
                if is_pressed { says = self.inner(id, says) }
                let me = self.add(id, Some(&says), vec![], is_pressed);
                to.push((says.priority, me));
            }
            Kind::Text(words) => if !words.string().trim().is_empty() { let me = self.add(id, around.as_deref(), vec![], false); to.push((around.map_or(0.0, |says| says.priority), me)) },
            _ => for kid in self.kids(id) { self.look(kid, around.clone(), to) },
        }
    }

    /// The label and the role that stand on what a button looks like.
    fn inner(&self, id: NodeId, says: Rc<Says>) -> Rc<Says> {
        let mut at = id;
        while let [kid] = self.kids(at)[..] {
            if let Kind::Says(inner) = &self.tree.node(kid).kind && (inner.is_whole || inner.role.is_some()) { return merged(Some(says), inner) }
            at = kid;
        }
        says
    }
}

fn in_order(mut all: Vec<(f64, Id)>) -> Vec<Id> { all.sort_by(|one, two| two.0.total_cmp(&one.0)); all.into_iter().map(|one| one.1).collect() }

/// The whole page.
pub fn tell(cell: &TreeCell) -> TreeUpdate {
    let tree = cell.borrow();
    let mut walk = Walk { tree: &tree, all: vec![] };
    let mut kids = vec![];
    walk.look(tree.front(), None, &mut kids);
    let mut root = Node::new(Part::Window);
    root.set_label("PPlay");
    let mut news = Node::new(Part::Label);
    news.set_live(Live::Assertive);
    news.set_value(SAID.with(|said| said.borrow().clone()));
    let kids = in_order(kids);
    let focus = tree.focused().map(|id| walk.id(id)).filter(|id| walk.all.iter().any(|one| one.0 == *id)).unwrap_or(ROOT);
    root.set_children(kids.into_iter().chain([NEWS]).collect::<Vec<_>>());
    let mut nodes = walk.all;
    nodes.extend([(NEWS, news), (ROOT, root)]);
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}

/// What a page was like when it was told last, so that it isn't told again for nothing.
pub fn mark(update: &TreeUpdate) -> u64 {
    let mut state = rustc_hash::FxHasher::default();
    format!("{:?}", update.nodes).hash(&mut state);
    update.focus.hash(&mut state);
    state.finish()
}

/// Does what a screen reader asks for.
pub fn act(cell: &Rc<TreeCell>, request: &ActionRequest) -> bool {
    let (id, age) = (request.target_node.0 as u32, ((request.target_node.0 >> 32) as u32).wrapping_sub(1));
    let act: Option<Rc<dyn Fn()>> = {
        let mut tree = cell.borrow_mut();
        if !tree.is_there(id, age) { return false }
        if request.action == Action::ScrollIntoView { tree.reveal(id); None } else {
            // Who says what it does stands around it.
            let says = std::iter::successors(Some(id), |id| tree.node(*id).parent).take_while(|id| *id == request.target_node.0 as u32 || tree.node(*id).kind.is_around())
                .find_map(|id| match &tree.node(id).kind { Kind::Says(says) if says.adjusts.is_some() || !says.actions.is_empty() => Some(says.clone()), _ => None });
            match (&request.action, &tree.node(id).kind) {
                (Action::Click, Kind::Press(_, act, _)) if tree.node(id).env.is_enabled() => Some(act.clone()),
                (Action::Increment | Action::Decrement, _) => says.and_then(|says| says.adjusts.clone()).map(|adjust| { let up = request.action == Action::Increment; Rc::new(move || adjust(up)) as Rc<dyn Fn()> }),
                (Action::CustomAction, _) => match request.data { Some(ActionData::CustomAction(at)) => says.and_then(|says| says.actions.get(at as usize).map(|one| one.1.clone())), _ => None },
                (Action::SetValue, Kind::Field(field)) => match &request.data { Some(ActionData::Value(words)) => { let (text, words) = (field.text.clone(), words.to_string()); Some(Rc::new(move || text.set(words.clone()))) } _ => None },
                (Action::Focus, _) => { tree.ask_focus(id); None }
                _ => return false,
            }
        }
    };
    if let Some(act) = act { act() }
    crate::tree::settle(cell, None);
    true
}
