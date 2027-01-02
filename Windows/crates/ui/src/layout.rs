//! How large everything is and where it stands, by SwiftUI's rules: what is around proposes a size, each element answers with the size it
//! takes, and then it is put somewhere.
//!
//! [`Tree::plan`] answers both for one element: its size under a proposal, and where its own elements go with which proposal. It changes
//! nothing, so the same can be asked with several proposals; [`Tree::arrange`] then keeps one of the answers.

use pplay_draw::{Align, Axis, H, INF, Point, Size, V, point, size};
use smallvec::SmallVec;

use crate::el::{Columns, Kind, Show};
use crate::tree::{NodeId, Tree, Tx};

/// The room that is offered. `None` asks for the size something would like to have.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Prop { pub w: Option<f64>, pub h: Option<f64> }

impl Prop {
    pub const IDEAL: Prop = Prop { w: None, h: None };
    pub const fn of(size: Size) -> Prop { Prop { w: Some(size.w), h: Some(size.h) } }
    pub const fn new(w: Option<f64>, h: Option<f64>) -> Prop { Prop { w, h } }
    pub(crate) fn along(self, axis: Axis) -> Option<f64> { if axis == Axis::Down { self.h } else { self.w } }
    pub(crate) fn across(self, axis: Axis) -> Option<f64> { if axis == Axis::Down { self.w } else { self.h } }
    fn with(axis: Axis, along: Option<f64>, across: Option<f64>) -> Prop { if axis == Axis::Down { Prop { w: across, h: along } } else { Prop { w: along, h: across } } }
    fn less(self, w: f64, h: f64) -> Prop { Prop { w: self.w.map(|now| (now - w).max(0.0)), h: self.h.map(|now| (now - h).max(0.0)) } }
}

fn along(size: Size, axis: Axis) -> f64 { if axis == Axis::Down { size.h } else { size.w } }
fn across(size: Size, axis: Axis) -> f64 { if axis == Axis::Down { size.w } else { size.h } }
fn sized(axis: Axis, along: f64, across: f64) -> Size { if axis == Axis::Down { size(across, along) } else { size(along, across) } }

/// An arrangement of one's own, Swift's `Layout`.
pub trait Layout: std::any::Any {
    fn lay_out(&self, offered: Prop, kids: &mut Kids) -> Arranged;
    /// Whether the other one would put everything in the same place.
    fn same(&self, _other: &dyn std::any::Any) -> bool { false }
}

impl dyn Layout { pub(crate) fn any(&self) -> &dyn std::any::Any { self } }

/// What a [`Layout`] found: how large it is in all, and for each element where its upper left corner goes and what room it is offered.
pub struct Arranged { pub size: Size, pub places: Vec<(Point, Prop)> }

/// The elements that a [`Layout`] arranges.
pub struct Kids<'a> { tree: &'a mut Tree, kids: SmallVec<[NodeId; 8]> }

impl Kids<'_> {
    pub fn len(&self) -> usize { self.kids.len() }
    pub fn is_empty(&self) -> bool { self.kids.is_empty() }
    /// What the element would take if it were offered this.
    pub fn measure(&mut self, number: usize, offered: Prop) -> Size { let id = self.kids[number]; self.tree.measure(id, offered) }
    /// Its `.layout_priority(…)`.
    pub fn priority(&self, number: usize) -> f64 { self.tree.priority(self.kids[number]) }
}

pub(crate) struct Plan { pub size: Size, pub kids: SmallVec<[(NodeId, Point, Prop); 4]> }

impl Plan {
    fn bare(size: Size) -> Plan { Plan { size, kids: SmallVec::new() } }
    fn one(size: Size, id: NodeId, at: Point, prop: Prop) -> Plan { Plan { size, kids: smallvec::smallvec![(id, at, prop)] } }
}

fn shift(room: f64, taken: f64, to: H) -> f64 { match to { H::Leading => 0.0, H::Center => (room - taken) / 2.0, H::Trailing => room - taken } }

impl Tree {
    /// The elements that a stack has to arrange: groups, and views that are nothing but a group, are looked through.
    pub(crate) fn items(&self, id: NodeId) -> SmallVec<[NodeId; 8]> {
        let mut all = SmallVec::new();
        for kid in &self.node(id).kids { self.add_items(*kid, &mut all) }
        all
    }
    fn add_items(&self, id: NodeId, all: &mut SmallVec<[NodeId; 8]>) {
        match &self.node(id).kind {
            Kind::Empty => {}
            Kind::Group => for kid in &self.node(id).kids { self.add_items(*kid, all) },
            _ => match self.looked_through(id) {
                Some(group) => for kid in &self.node(group).kids { self.add_items(*kid, all) },
                None => if !self.is_nothing(id) { all.push(id) },
            },
        }
    }
    /// The group that a view comes down to, if it does.
    fn looked_through(&self, mut id: NodeId) -> Option<NodeId> {
        loop {
            let node = self.node(id);
            match node.kind { Kind::Group => return Some(id), Kind::View(_) | Kind::Moving { .. } => id = *node.kids.first()?, _ => return None }
        }
    }
    /// Whether there is nothing at all here, whatever is around it. SwiftUI's modifiers of nothing are nothing too.
    pub(crate) fn is_nothing(&self, id: NodeId) -> bool {
        let node = self.node(id);
        match &node.kind {
            Kind::Empty => true,
            Kind::Group => node.kids.iter().all(|kid| self.is_nothing(*kid)),
            Kind::View(_) | Kind::Moving { .. } => node.kids.first().is_none_or(|kid| self.is_nothing(*kid)),
            kind if kind.is_around() => node.kids.first().is_none_or(|kid| self.is_nothing(*kid)),
            _ => false,
        }
    }

    pub(crate) fn priority(&self, mut id: NodeId) -> f64 {
        loop {
            let node = self.node(id);
            match &node.kind {
                Kind::Priority(priority) => return *priority,
                Kind::Spacer(_) => return f64::NEG_INFINITY,
                Kind::View(_) | Kind::Moving { .. } => {}
                kind if kind.is_around() && !kind.has_size() => {}
                _ => return 0.0,
            }
            match node.kids.first() { Some(kid) => id = *kid, None => return 0.0 }
        }
    }

    /// How large something would be.
    pub(crate) fn measure(&mut self, id: NodeId, prop: Prop) -> Size {
        if let Some((_, size)) = self.node(id).sizes.iter().find(|(known, _)| *known == prop) { return *size }
        let size = self.plan(id, prop).size;
        let sizes = &mut self.node_mut(id).sizes;
        if sizes.len() >= 8 { sizes.remove(0); }
        sizes.push((prop, size));
        size
    }

    pub(crate) fn plan(&mut self, id: NodeId, prop: Prop) -> Plan {
        let first = self.node(id).kids.first().copied();
        let kind = self.node(id).kind.clone();
        match kind {
            Kind::Empty => Plan::bare(Size::ZERO),
            Kind::Text(words) => {
                if words.is_empty() { return Plan::bare(size(0.0, 0.0)) }
                let laid = self.letters(id, prop);
                Plan::bare(laid.size)
            }
            Kind::Field(field) => {
                let high = self.field_height(id, &field);
                let wide = prop.w.filter(|wide| wide.is_finite()).unwrap_or(120.0);
                Plan::bare(size(wide, if field.lines > 1 { prop.h.unwrap_or(high).max(high) } else { high }))
            }
            Kind::Picture { picture, show, .. } => {
                let own = picture.size();
                let ratio = if own.h > 0.0 { own.w / own.h } else { 1.0 };
                let fit = |w: f64, h: f64, fits: bool| match (w.is_finite(), h.is_finite()) {
                    (false, false) => own,
                    (true, false) => size(w, w / ratio),
                    (false, true) => size(h * ratio, h),
                    (true, true) => if !fits { size(w, h) } else if w / h > ratio { size(h * ratio, h) } else { size(w, w / ratio) },
                };
                Plan::bare(match show {
                    Show::Own(scale) => size(own.w / scale, own.h / scale),
                    Show::Stretch => size(finite(prop.w, own.w), finite(prop.h, own.h)),
                    Show::Fit => fit(prop.w.unwrap_or(INF), prop.h.unwrap_or(INF), true),
                    Show::Fill(_) => fit(prop.w.unwrap_or(INF), prop.h.unwrap_or(INF), false),
                })
            }
            Kind::Shape(_) | Kind::Canvas(_) | Kind::Film(_) => Plan::bare(size(finite(prop.w, 10.0), finite(prop.h, 10.0))),
            // A spacer that stands alone takes what there is.
            Kind::Spacer(least) => Plan::bare(size(finite(prop.w, least), finite(prop.h, least))),

            Kind::Stack { axis, gap, align } => self.plan_stack(id, axis, gap, align, prop),
            Kind::Depth(align) => { let items = self.items(id); self.plan_depth(&items, align, prop) }
            // Only reached where something is put around a group, or a page is one. They lie on each other.
            Kind::Group => { let items = self.items(id); self.plan_depth(&items, Align::CENTER, prop) }
            Kind::Custom(layout) => {
                let kids = self.items(id);
                let found = layout.lay_out(prop, &mut Kids { tree: self, kids: kids.clone() });
                Plan { size: found.size, kids: kids.into_iter().zip(found.places).map(|(kid, (at, prop))| (kid, at, prop)).collect() }
            }
            Kind::Fits(axis) => {
                let items = self.items(id);
                let Some(last) = items.last().copied() else { return Plan::bare(Size::ZERO) };
                let chosen = items.iter().copied().find(|item| {
                    let ideal = Prop { w: if axis == Some(Axis::Down) { prop.w } else { None }, h: if axis == Some(Axis::Across) { prop.h } else { None } };
                    let like = self.measure(*item, ideal);
                    (axis == Some(Axis::Down) || prop.w.is_none_or(|room| like.w <= room + 0.01)) && (axis == Some(Axis::Across) || prop.h.is_none_or(|room| like.h <= room + 0.01))
                }).unwrap_or(last);
                Plan::one(self.measure(chosen, prop), chosen, Point::ZERO, prop)
            }
            Kind::Lazy(_) => self.plan_lazy(id, prop),
            Kind::Scroll(spec) => {
                let Some(kid) = first else { return Plan::bare(size(finite(prop.w, 0.0), finite(prop.h, 0.0))) };
                let inner = prop.less(spec.margins.across(), spec.margins.down());
                let inner = Prop::with(spec.axis, None, inner.across(spec.axis));
                let content = self.measure(kid, inner);
                let margins = if spec.axis == Axis::Down { (spec.margins.down(), spec.margins.across()) } else { (spec.margins.across(), spec.margins.down()) };
                let whole = along(content, spec.axis) + margins.0;
                let own = sized(spec.axis, prop.along(spec.axis).filter(|room| room.is_finite()).unwrap_or(whole), across(content, spec.axis) + margins.1);
                // Where it starts without scrolling. How far it is scrolled is added when it is drawn.
                Plan::one(own, kid, point(spec.margins.leading, spec.margins.top), inner)
            }
            Kind::Geometry(_) => {
                let own = size(finite(prop.w, 10.0), finite(prop.h, 10.0));
                match first { Some(kid) => Plan::one(own, kid, Point::ZERO, Prop::of(own)), None => Plan::bare(own) }
            }
            Kind::Root => {
                let own = size(finite(prop.w, 0.0), finite(prop.h, 0.0));
                let kids = self.node(id).kids.clone();
                Plan { size: own, kids: kids.into_iter().map(|kid| { let takes = self.measure(kid, Prop::of(own)); (kid, point((own.w - takes.w) / 2.0, (own.h - takes.h) / 2.0), Prop::of(own)) }).collect() }
            }

            Kind::Pad(by) => {
                let Some(kid) = first else { return Plan::bare(size(by.across().max(0.0), by.down().max(0.0))) };
                let inner = prop.less(by.across(), by.down());
                let takes = self.measure(kid, inner);
                Plan::one(size((takes.w + by.across()).max(0.0), (takes.h + by.down()).max(0.0)), kid, point(by.leading, by.top), inner)
            }
            Kind::Frame { w, h, align } => {
                let Some(kid) = first else { return Plan::bare(size(w.unwrap_or(0.0), h.unwrap_or(0.0))) };
                let inner = Prop { w: w.or(prop.w), h: h.or(prop.h) };
                let takes = self.measure(kid, inner);
                let own = size(w.unwrap_or(takes.w), h.unwrap_or(takes.h));
                let at = self.stands(kid, inner, takes, own, align);
                Plan::one(own, kid, at, inner)
            }
            Kind::Flex(flex) => {
                let Some(kid) = first else { return Plan::bare(size(flex.min_w.unwrap_or(0.0), flex.min_h.unwrap_or(0.0))) };
                let offer = |room: Option<f64>, min: Option<f64>, ideal: Option<f64>, max: Option<f64>| {
                    let mut room = room.or(ideal)?;
                    if let Some(min) = min { room = room.max(min) }
                    if let Some(max) = max { room = room.min(max) }
                    Some(room)
                };
                let inner = Prop { w: offer(prop.w, flex.min_w, flex.ideal_w, flex.max_w), h: offer(prop.h, flex.min_h, flex.ideal_h, flex.max_h) };
                let takes = self.measure(kid, inner);
                let own = |takes: f64, offered: Option<f64>, min: Option<f64>, max: Option<f64>| {
                    let mut own = takes;
                    let offered = offered.unwrap_or(takes);
                    if let Some(min) = min { own = min.max(own.min(offered)) }
                    if let Some(max) = max { own = max.min(own.max(offered)) }
                    own
                };
                let own = size(own(takes.w, inner.w, flex.min_w, flex.max_w), own(takes.h, inner.h, flex.min_h, flex.max_h));
                let at = self.stands(kid, inner, takes, own, flex.align);
                Plan::one(own, kid, at, inner)
            }
            Kind::Fixed { w, h } => {
                let Some(kid) = first else { return Plan::bare(Size::ZERO) };
                let like = self.measure(kid, Prop { w: if w { None } else { prop.w }, h: if h { None } else { prop.h } });
                let inner = Prop { w: if w { Some(like.w) } else { prop.w }, h: if h { Some(like.h) } else { prop.h } };
                let takes = self.measure(kid, inner);
                Plan::one(takes, kid, Point::ZERO, inner)
            }
            Kind::Aspect { ratio, fits } => {
                let Some(kid) = first else { return Plan::bare(Size::ZERO) };
                let (w, h) = (prop.w.filter(|room| room.is_finite()), prop.h.filter(|room| room.is_finite()));
                let inner = match (w, h) {
                    (None, None) => { let like = self.measure(kid, Prop::IDEAL); size(like.w, like.w / ratio) }
                    (Some(w), None) => size(w, w / ratio),
                    (None, Some(h)) => size(h * ratio, h),
                    (Some(w), Some(h)) => if (w / h.max(1e-9) > ratio) == fits { size(h * ratio, h) } else { size(w, w / ratio) },
                };
                let takes = self.measure(kid, Prop::of(inner));
                Plan::one(takes, kid, Point::ZERO, Prop::of(inner))
            }
            Kind::Position(at) => {
                let Some(kid) = first else { return Plan::bare(Size::ZERO) };
                let takes = self.measure(kid, prop);
                Plan::one(size(finite(prop.w, takes.w), finite(prop.h, takes.h)), kid, point(at.x - takes.w / 2.0, at.y - takes.h / 2.0), prop)
            }
            Kind::Behind(align) | Kind::Before(align) => {
                let kids = self.node(id).kids.clone();
                let (Some(main), other) = (kids.first().copied(), kids.get(1).copied()) else { return Plan::bare(Size::ZERO) };
                let own = self.measure(main, prop);
                let mut plan = Plan::one(own, main, Point::ZERO, prop);
                if let Some(other) = other {
                    let inner = Prop::of(own);
                    let takes = self.measure(other, inner);
                    let at = self.stands(other, inner, takes, own, align);
                    plan.kids.push((other, at, inner));
                }
                plan
            }
            Kind::Mask => {
                let kids = self.node(id).kids.clone();
                let (Some(main), other) = (kids.first().copied(), kids.get(1).copied()) else { return Plan::bare(Size::ZERO) };
                let own = self.measure(main, prop);
                let mut plan = Plan::one(own, main, Point::ZERO, prop);
                if let Some(other) = other {
                    let takes = self.measure(other, Prop::of(own));
                    plan.kids.push((other, point((own.w - takes.w) / 2.0, (own.h - takes.h) / 2.0), Prop::of(own)));
                }
                plan
            }
            // Everything else takes the size of what it is around.
            _ => match first {
                Some(kid) => Plan::one(self.measure(kid, prop), kid, Point::ZERO, prop),
                None => Plan::bare(Size::ZERO),
            },
        }
    }

    /// Where something goes in more or less room than it takes.
    fn stands(&mut self, id: NodeId, prop: Prop, takes: Size, room: Size, align: Align) -> Point {
        let down = match align.v {
            V::Top => 0.0, V::Center => (room.h - takes.h) / 2.0, V::Bottom => room.h - takes.h,
            V::FirstBaseline | V::LastBaseline => room.h - self.line(id, prop, align.v).unwrap_or(takes.h),
        };
        point(shift(room.w, takes.w, align.h), down)
    }

    /// Where the line that elements stand on goes through this one, if it has one of its own.
    fn line(&mut self, id: NodeId, prop: Prop, v: V) -> Option<f64> {
        let kind = self.node(id).kind.clone();
        match &kind {
            Kind::Guide(of, at) if *of == v => { let own = self.measure(id, prop); return Some(at(own)) }
            Kind::Text(words) if !words.is_empty() => {
                let laid = self.letters(id, prop);
                return match v { V::FirstBaseline => Some(laid.first_baseline), V::LastBaseline => Some(laid.last_baseline), _ => None };
            }
            Kind::Field(field) => { let high = self.field_height(id, field); return matches!(v, V::FirstBaseline | V::LastBaseline).then_some(high * 0.78) }
            Kind::Shape(_) | Kind::Picture { .. } | Kind::Spacer(_) | Kind::Canvas(_) | Kind::Empty | Kind::Film(_) | Kind::Scroll(_) | Kind::Geometry(_) | Kind::Lazy(_) => return None,
            _ => {}
        }
        if !matches!(v, V::FirstBaseline | V::LastBaseline) && !kind.is_around() && !matches!(kind, Kind::View(_) | Kind::Moving { .. }) { return None }
        let plan = self.plan(id, prop);
        let mut kids = plan.kids;
        if matches!(kind, Kind::Behind(_) | Kind::Before(_) | Kind::Mask) { kids.truncate(1) }
        if v == V::LastBaseline { kids.reverse() }
        kids.into_iter().find_map(|(kid, at, prop)| self.line(kid, prop, v).map(|line| line + at.y))
    }

    fn plan_depth(&mut self, items: &[NodeId], align: Align, prop: Prop) -> Plan {
        let takes: SmallVec<[Size; 8]> = items.iter().map(|item| self.measure(*item, prop)).collect();
        let wide = takes.iter().map(|size| size.w).fold(0.0, f64::max);
        if matches!(align.v, V::FirstBaseline | V::LastBaseline) || items.iter().any(|item| self.has_guide(*item)) {
            return self.plan_lines(items, &takes, prop, align.v, |at| shift(wide, takes[at].w, align.h), wide, |_| prop);
        }
        let own = size(wide, takes.iter().map(|size| size.h).fold(0.0, f64::max));
        let kids = items.iter().zip(&takes).map(|(item, takes)| {
            let down = match align.v { V::Top => 0.0, V::Bottom => own.h - takes.h, _ => (own.h - takes.h) / 2.0 };
            (*item, point(shift(own.w, takes.w, align.h), down), prop)
        }).collect();
        Plan { size: own, kids }
    }

    fn has_guide(&self, mut id: NodeId) -> bool {
        loop {
            let node = self.node(id);
            match &node.kind { Kind::Guide(..) => return true, Kind::View(_) => {}, kind if kind.is_around() => {}, _ => return false }
            match node.kids.first() { Some(kid) => id = *kid, None => return false }
        }
    }

    /// Side by side on one line: as much above it as the tallest above it needs, and below it too.
    #[allow(clippy::too_many_arguments)]
    fn plan_lines(&mut self, items: &[NodeId], takes: &[Size], _prop: Prop, v: V, left: impl Fn(usize) -> f64, wide: f64, offered: impl Fn(usize) -> Prop) -> Plan {
        let lines: SmallVec<[f64; 8]> = items.iter().enumerate().map(|(at, item)| self.line(*item, offered(at), v).unwrap_or(match v { V::Top => 0.0, V::Center => takes[at].h / 2.0, _ => takes[at].h })).collect();
        let above = lines.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let below = lines.iter().zip(takes).map(|(line, takes)| takes.h - line).fold(f64::NEG_INFINITY, f64::max);
        let kids = items.iter().enumerate().map(|(at, item)| (*item, point(left(at), above - lines[at]), offered(at))).collect();
        Plan { size: if items.is_empty() { Size::ZERO } else { size(wide, above + below) }, kids }
    }

    fn plan_stack(&mut self, id: NodeId, axis: Axis, gap: f64, align: Align, prop: Prop) -> Plan {
        let items = self.items(id);
        if items.is_empty() { return Plan::bare(Size::ZERO) }
        let side = prop.across(axis);
        let gaps = gap * (items.len() - 1) as f64;
        // What each is offered along the stack, and what it takes.
        let mut offered: SmallVec<[Option<f64>; 8]> = smallvec::smallvec![None; items.len()];
        let mut takes: SmallVec<[Size; 8]> = smallvec::smallvec![Size::ZERO; items.len()];
        let spacer = |tree: &Tree, item: NodeId| match tree.bare_spacer(item) { Some(least) => Some(least), None => None };

        if let Some(room) = prop.along(axis) {
            let mut left = room - gaps;
            let mut order: SmallVec<[(usize, f64); 8]> = items.iter().enumerate().map(|(at, item)| (at, self.priority(*item))).collect();
            order.sort_by(|one, two| two.1.total_cmp(&one.1));
            let mut from = 0;
            // What those with a lower priority need at the very least is kept for them.
            let least: SmallVec<[f64; 8]> = if order.first().map(|one| one.1) == order.last().map(|one| one.1) { smallvec::smallvec![0.0; items.len()] } else {
                items.iter().map(|item| match spacer(self, *item) { Some(least) => least, None => along(self.measure(*item, Prop::with(axis, Some(0.0), side)), axis) }).collect()
            };
            while from < order.len() {
                let to = order[from..].iter().position(|one| one.1 != order[from].1).map_or(order.len(), |more| from + more);
                let kept: f64 = order[to..].iter().map(|one| least[one.0]).sum();
                left -= kept;
                let mut group: SmallVec<[(usize, f64); 8]> = order[from..to].iter().map(|one| (one.0, 0.0)).collect();
                if group.len() > 1 {
                    for one in &mut group {
                        let item = items[one.0];
                        one.1 = if spacer(self, item).is_some() { INF } else {
                            let most = along(self.measure(item, Prop::with(axis, Some(INF), side)), axis);
                            if most.is_infinite() { INF } else { most - along(self.measure(item, Prop::with(axis, Some(0.0), side)), axis) }
                        };
                    }
                    group.sort_by(|one, two| one.1.total_cmp(&two.1));
                }
                let count = group.len();
                for (done, (at, _)) in group.into_iter().enumerate() {
                    let share = (left / (count - done) as f64).max(0.0);
                    let size = match spacer(self, items[at]) {
                        Some(least) => sized(axis, if share.is_finite() { share.max(least) } else { least }, 0.0),
                        None => self.measure(items[at], Prop::with(axis, Some(share), side)),
                    };
                    (offered[at], takes[at]) = (Some(share), size);
                    let taken = along(size, axis);
                    left = if left.is_infinite() { left } else { left - taken };
                }
                left += kept;
                from = to;
            }
        } else {
            for (at, item) in items.iter().enumerate() {
                takes[at] = match spacer(self, *item) { Some(least) => sized(axis, least, 0.0), None => self.measure(*item, Prop::with(axis, None, side)) };
            }
        }

        let wide = takes.iter().map(|size| across(*size, axis)).fold(0.0, f64::max);
        let mut starts: SmallVec<[f64; 8]> = SmallVec::new();
        let mut at = 0.0;
        for takes in &takes { starts.push(at); at += along(*takes, axis) + gap }
        let whole = at - gap;
        if axis == Axis::Across && (matches!(align.v, V::FirstBaseline | V::LastBaseline) || items.iter().any(|item| self.has_guide(*item))) {
            return self.plan_lines(&items, &takes, prop, align.v, |at| starts[at], whole, |at| Prop::with(axis, offered[at], side));
        }
        let kids = items.iter().enumerate().map(|(at, item)| {
            let aside = if axis == Axis::Down { shift(wide, takes[at].w, align.h) } else { match align.v { V::Top => 0.0, V::Bottom => wide - takes[at].h, _ => (wide - takes[at].h) / 2.0 } };
            let prop = if spacer(self, *item).is_some() { Prop::of(takes[at]) } else { Prop::with(axis, offered[at], side) };
            (*item, if axis == Axis::Down { point(aside, starts[at]) } else { point(starts[at], aside) }, prop)
        }).collect();
        Plan { size: sized(axis, whole, wide), kids }
    }

    /// The least of a spacer, also of one with something around it that has no size of its own.
    fn bare_spacer(&self, mut id: NodeId) -> Option<f64> {
        loop {
            let node = self.node(id);
            match &node.kind { Kind::Spacer(least) => return Some(*least), Kind::View(_) | Kind::Moving { .. } => {}, kind if kind.is_around() && !kind.has_size() => {}, _ => return None }
            id = *node.kids.first()?;
        }
    }

    // MARK: Lazy stacks

    /// Where the elements of a lazy stack or grid go, also those that aren't there yet.
    pub(crate) fn plan_lazy(&mut self, id: NodeId, prop: Prop) -> Plan {
        let Kind::Lazy(spec) = self.node(id).kind.clone() else { unreachable!() };
        let (axis, count) = (spec.axis, self.node(id).lazy().els.len());
        let side = prop.across(axis);
        let made: SmallVec<[(usize, NodeId); 32]> = self.node(id).lazy().made.iter().map(|(at, id)| (*at, *id)).collect();
        if count == 0 { return Plan::bare(Size::ZERO) }
        let Some((columns, between)) = &spec.columns else {
            let inner = Prop::with(axis, None, side);
            let mut wide: f64 = self.node(id).lazy().wide;
            let mut sizes: SmallVec<[(usize, NodeId, Size); 32]> = SmallVec::new();
            for (at, kid) in made { if self.is_nothing(kid) { sizes.push((at, kid, size(-1.0, -1.0))) } else { let takes = self.measure(kid, inner); wide = wide.max(across(takes, axis)); sizes.push((at, kid, takes)) } }
            self.node_mut(id).lazy_mut().wide = wide;
            let extents = self.extents(id, count, 1, sizes.iter().map(|(at, _, takes)| (*at, along(*takes, axis))));
            let mut plan = Plan::bare(sized(axis, extents.1, match side { Some(side) if side.is_finite() && axis == Axis::Down => side.min(f64::MAX).max(wide), _ => wide }));
            let room = across(plan.size, axis);
            for (at, kid, takes) in sizes {
                if takes.w < 0.0 { continue }
                let start = extents.0[at];
                let aside = if axis == Axis::Down { shift(room, takes.w, spec.align.h) } else { match spec.align.v { V::Top => 0.0, V::Bottom => room - takes.h, _ => (room - takes.h) / 2.0 } };
                plan.kids.push((kid, if axis == Axis::Down { point(aside, start) } else { point(start, aside) }, inner));
            }
            return plan;
        };
        // A grid. Only grids that grow downwards are needed.
        let (widths, lefts) = columns_in(columns, *between, side.filter(|side| side.is_finite()).unwrap_or(320.0));
        let wide = lefts.last().unwrap() + widths.last().unwrap();
        let sizes: SmallVec<[(usize, NodeId, Size); 32]> = made.into_iter().map(|(at, kid)| (at, kid, self.measure(kid, Prop { w: Some(widths[at % widths.len()]), h: None }))).collect();
        let extents = self.extents(id, count, widths.len(), sizes.iter().map(|(at, _, takes)| (*at, takes.h)));
        let mut plan = Plan::bare(size(wide, extents.1));
        for (at, kid, takes) in sizes {
            let (column, row) = (at % widths.len(), at / widths.len());
            let high = self.node(id).lazy().extents.get(row).copied().flatten().unwrap_or(takes.h);
            let down = match spec.align.v { V::Top => 0.0, V::Bottom => high - takes.h, _ => (high - takes.h) / 2.0 };
            plan.kids.push((kid, point(lefts[column] + shift(widths[column], takes.w, spec.align.h), extents.0[row] + down), Prop { w: Some(widths[column]), h: None }));
        }
        plan
    }

    /// Where each row of a lazy stack begins, and how long it is in all. Rows that nobody saw yet count as the usual one.
    fn extents(&mut self, id: NodeId, count: usize, columns: usize, known: impl Iterator<Item = (usize, f64)>) -> (Vec<f64>, f64) {
        let Kind::Lazy(spec) = &self.node(id).kind else { unreachable!() };
        let (gap, guess) = (spec.gap, spec.guess);
        let rows = count.div_ceil(columns);
        let lazy = self.node_mut(id).lazy_mut();
        if lazy.columns != columns { lazy.extents.clear(); lazy.columns = columns }
        lazy.extents.resize(rows, None);
        let mut fresh: SmallVec<[(usize, f64); 32]> = SmallVec::new();
        for (at, extent) in known {
            match fresh.iter_mut().find(|one| one.0 == at / columns) { Some(one) => one.1 = one.1.max(extent), None => fresh.push((at / columns, extent)) }
        }
        for (row, extent) in fresh { lazy.extents[row] = Some(extent) }
        let (sum, seen) = lazy.extents.iter().flatten().filter(|extent| **extent >= 0.0).fold((0.0, 0), |(sum, seen), extent| (sum + extent, seen + 1));
        let usual = guess.unwrap_or(if seen > 0 { sum / seen as f64 } else { 44.0 });
        let (mut at, mut starts) = (0.0, Vec::with_capacity(rows));
        for extent in &lazy.extents {
            starts.push(at);
            let extent = extent.unwrap_or(usual);
            if extent >= 0.0 { at += extent + gap }
        }
        lazy.starts = starts.clone();
        (starts, (at - gap).max(0.0))
    }

    // MARK: Keeping it

    /// Gives something its place, and everything in it too.
    /// - `tx`: how things move there, where they were somewhere else before.
    pub(crate) fn arrange(&mut self, id: NodeId, prop: Prop, tx: Tx) {
        let node = self.node(id);
        if !node.is_stale && node.arranged == Some(prop) { return }
        let tx = self.tx_within(id, tx);
        if matches!(self.node(id).kind, Kind::Geometry(_)) { self.build_geometry(id, size(finite(prop.w, 10.0), finite(prop.h, 10.0)), tx) }
        let plan = self.plan(id, prop);
        let text = matches!(self.node(id).kind, Kind::Text(_)).then(|| self.letters(id, prop));
        let node = self.node_mut(id);
        (node.is_stale, node.arranged, node.laid) = (false, Some(prop), text);
        if let Kind::Scroll(spec) = &node.kind {
            let axis = spec.axis;
            let margins = if axis == Axis::Down { spec.margins.down() } else { spec.margins.across() };
            let content = plan.kids.first().copied();
            let long = content.map_or(0.0, |(kid, _, prop)| along(self.measure(kid, prop), axis)) + margins;
            let state = self.node_mut(id).scroll_mut();
            (state.content, state.seen) = (long, along(plan.size, axis));
            state.fit();
        }
        // Which of several is seen.
        if matches!(self.node(id).kind, Kind::Fits(_)) { self.node_mut(id).chosen = plan.kids.first().map(|kid| kid.0) }
        // Groups have no place of their own: what is in them counts from the stack's corner.
        let moves_through = matches!(self.node(id).kind, Kind::Stack { .. } | Kind::Depth(_) | Kind::Custom(_) | Kind::Group | Kind::Fits(_));
        for (kid, at, prop) in plan.kids {
            let takes = self.measure(kid, prop);
            self.put(kid, at, takes, tx);
            self.arrange(kid, prop, tx);
            if moves_through { self.settle_between(kid, id) }
        }
    }

    /// Gives the groups and views between a stack and one of its elements a place that changes nothing.
    fn settle_between(&mut self, kid: NodeId, stack: NodeId) {
        let size = self.node(stack).size;
        let mut at = self.node(kid).parent;
        while let Some(id) = at && id != stack {
            let node = self.node_mut(id);
            (node.at, node.size, node.is_stale, node.has_place) = (Point::ZERO, size, false, true);
            at = node.parent;
        }
    }
}

fn finite(room: Option<f64>, usual: f64) -> f64 { match room { Some(room) if room.is_finite() => room.max(0.0), Some(_) => INF, None => usual } }

/// How wide the columns of a grid are, and where each begins.
pub(crate) fn columns_in(columns: &Columns, gap: f64, room: f64) -> (SmallVec<[f64; 16]>, SmallVec<[f64; 16]>) {
    let widths: SmallVec<[f64; 16]> = match columns {
        Columns::Adaptive { least, most } => {
            let count = (((room + gap) / (least + gap) + 1e-6).floor() as usize).max(1);
            smallvec::smallvec![((room - gap * (count - 1) as f64) / count as f64).min(*most).max(0.0); count]
        }
        Columns::Count(count) => smallvec::smallvec![((room - gap * (*count as f64 - 1.0)) / (*count).max(1) as f64).max(0.0); (*count).max(1)],
        Columns::Fixed(widths) => widths.iter().copied().collect(),
    };
    let (mut at, mut lefts) = (0.0, SmallVec::new());
    for width in &widths { lefts.push(at); at += width + gap }
    (widths, lefts)
}
