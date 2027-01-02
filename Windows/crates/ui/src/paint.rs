//! From what is there to one picture of it.

use std::rc::Rc;

use pplay_draw::scene::{Clip, Corners, Group, Item, Line, Path, Picture, Scene, Step, What};
use pplay_draw::text::{Setting, Words};
use pplay_draw::{Color, Fill, INF, Point, Rect, Size, Unit, V, Xf, point, rect};

use crate::el::{Kind, Shape, ShapeLine, ShapeSpec, Show, Transition};
use crate::tree::{NodeId, Tree, numbers, with_numbers};

/// How the finished picture of an element is put on the screen, for [`crate::El::visual_effect`]. Make one from `Look::default()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look { pub x: f64, pub y: f64, pub scale_x: f64, pub scale_y: f64, pub anchor: Unit, pub degrees: f64, pub opacity: f64, pub blur: f64, pub saturation: f64 }

impl Default for Look { fn default() -> Self { Look { x: 0.0, y: 0.0, scale_x: 1.0, scale_y: 1.0, anchor: Unit::CENTER, degrees: 0.0, opacity: 1.0, blur: 0.0, saturation: 1.0 } } }

impl Look {
    pub fn scale(self, by: f64) -> Look { Look { scale_x: by, scale_y: by, ..self } }
    pub fn offset(self, x: f64, y: f64) -> Look { Look { x, y, ..self } }
    pub fn opacity(self, opacity: f64) -> Look { Look { opacity, ..self } }
    fn xf(&self, size: Size) -> Xf {
        let at = size.rect().at(self.anchor);
        let turned = if self.degrees == 0.0 { Xf::ID } else { Xf::turned(self.degrees) };
        Xf::moved(self.x, self.y).then_in(Xf::scaled(self.scale_x, self.scale_y).then_in(turned).around(at))
    }
}

/// What is handed from an element to those in it while they are drawn.
#[derive(Clone)]
pub(crate) struct Pen {
    /// From `at`'s space to the window's.
    xf: Xf,
    at: Point,
    clip: u32,
    opacity: f32,
    fill: Fill,
    /// What can be seen at all, in the window.
    seen: Rect,
}

impl Pen {
    /// Goes into something that is moved, scaled or turned.
    fn go_in(&mut self, inner: Xf) {
        if inner == Xf::ID { return }
        if inner == Xf::moved(inner.e, inner.f) { self.at = point(self.at.x + inner.e, self.at.y + inner.f); return }
        self.xf = self.xf.then_in(Xf::moved(self.at.x, self.at.y)).then_in(inner);
        self.at = Point::ZERO;
    }
    fn area(&self, size: Size) -> Rect { rect(self.at.x, self.at.y, size.w, size.h) }
    fn global(&self, area: Rect) -> Rect { if self.xf == Xf::ID { area } else { self.xf.rect(area) } }
    fn sees(&self, area: Rect) -> bool { self.global(area).touches(self.seen) }
}

/// A shape, as the renderer draws it.
enum Form { Box(Rect, Corners), Path(Rc<Path>) }

/// The box of a shape, where it is one.
fn form(shape: &Shape, area: Rect) -> Form {
    match shape {
        Shape::Rect(corners) => Form::Box(area, *corners),
        Shape::Circle => { let side = area.w.min(area.h).max(0.0); Form::Box(rect(area.mid_x() - side / 2.0, area.mid_y() - side / 2.0, side, side), Corners::circular(side / 2.0)) }
        Shape::Capsule => Form::Box(area, Corners::circular(area.w.min(area.h).max(0.0) / 2.0)),
        Shape::Ellipse => if (area.w - area.h).abs() < 0.01 { Form::Box(area, Corners::circular(area.w / 2.0)) } else { let mut path = Path::new(); path.ellipse(area); Form::Path(Rc::new(path)) },
        Shape::Path(make) => Form::Path(Rc::new(make(area))),
        Shape::Inset(shape, by) => match form(shape, area) { Form::Box(area, corners) => Form::Box(area.inset(*by, *by), corners.inset(*by)), Form::Path(_) => form(shape, area.inset(*by, *by)) },
    }
}

/// Whether a place is in a shape.
pub(crate) fn is_within(shape: &Shape, area: Rect, at: Point) -> bool {
    if !area.contains(at) { return false }
    match form(shape, area) {
        Form::Box(area, corners) => {
            if !area.contains(at) { return false }
            let corners = corners.within(area.size());
            let (left, top) = (at.x < area.mid_x(), at.y < area.mid_y());
            let radius = match (left, top) { (true, true) => corners.top_leading, (false, true) => corners.top_trailing, (false, false) => corners.bottom_trailing, (true, false) => corners.bottom_leading };
            let (dx, dy) = (radius - if left { at.x - area.x } else { area.max_x() - at.x }, radius - if top { at.y - area.y } else { area.max_y() - at.y });
            dx <= 0.0 || dy <= 0.0 || dx.hypot(dy) <= radius
        }
        Form::Path(path) => path.bounds().contains(at),
    }
}

/// Draws by itself, in a [`crate::el::canvas`]. All places count from its upper left corner.
pub struct Painter<'a> { scene: &'a mut Scene, pen: Pen, scale: f64 }

impl Painter<'_> {
    fn add(&mut self, what: What) { self.scene.items.push(Item { what, xf: self.pen.xf, clip: self.pen.clip, opacity: self.pen.opacity }) }
    fn place(&self, area: Rect) -> Rect { area.offset(self.pen.at.x, self.pen.at.y) }
    /// Pixels for each point.
    pub fn scale(&self) -> f64 { self.scale }
    /// The colour around it.
    pub fn fg(&self) -> Color { solid(&self.pen.fill) }

    pub fn fill(&mut self, shape: &Shape, area: Rect, fill: impl Into<Fill>) {
        let what = match form(shape, self.place(area)) { Form::Box(area, corners) => What::Shape { area, corners, fill: fill.into(), line: None }, Form::Path(path) => What::Path { path, fill: fill.into(), line: None } };
        self.add(what);
    }
    /// A line inside of the edge.
    pub fn border(&mut self, shape: &Shape, area: Rect, fill: impl Into<Fill>, width: f64) {
        let what = match form(shape, self.place(area)) { Form::Box(area, corners) => What::Shape { area, corners, fill: fill.into(), line: Some(width) }, Form::Path(path) => What::Path { path, fill: fill.into(), line: Some(Line::new(width)) } };
        self.add(what);
    }
    pub fn path(&mut self, path: &Path, fill: impl Into<Fill>) { let path = Rc::new(path.moved(self.pen.at.x, self.pen.at.y)); self.add(What::Path { path, fill: fill.into(), line: None }) }
    pub fn stroke(&mut self, path: &Path, fill: impl Into<Fill>, line: Line) { let path = Rc::new(path.moved(self.pen.at.x, self.pen.at.y)); self.add(What::Path { path, fill: fill.into(), line: Some(line) }) }
    /// - `part`: of the picture, from 0 to 1.
    pub fn picture(&mut self, picture: &Picture, area: Rect, part: Rect, corners: Corners, tint: Option<Color>) { let area = self.place(area); self.add(What::Picture { picture: picture.clone(), area, part, corners, tint }) }
    /// - `anchor`: which part of the text is put at the place.
    pub fn text(&mut self, words: impl Into<Words>, setting: &Setting, color: Color, at: Point, anchor: Unit) -> Rect {
        let laid = pplay_text::lay_out(&words.into(), setting, None, None, self.scale);
        let area = rect(at.x - laid.size.w * anchor.x, at.y - laid.size.h * anchor.y, laid.size.w, laid.size.h);
        let to = self.place(area).origin();
        for run in &laid.runs { self.add(What::Glyphs { run: run.clone(), at: to, color: run.color.unwrap_or(color) }) }
        area
    }
    pub fn measure(&self, words: impl Into<Words>, setting: &Setting) -> Size { pplay_text::lay_out(&words.into(), setting, None, None, self.scale).size }
    /// Everything in `draw` only inside of this shape.
    pub fn clipped(&mut self, shape: &Shape, area: Rect, draw: impl FnOnce(&mut Painter)) {
        let before = self.pen.clone();
        clip(self.scene, &mut self.pen, shape, before.at, area);
        draw(self);
        self.pen = before;
    }
    /// Everything in `draw` is that pale, on top of its own colours.
    pub fn pale(&mut self, opacity: f64, draw: impl FnOnce(&mut Painter)) { let before = self.pen.opacity; self.pen.opacity *= opacity as f32; draw(self); self.pen.opacity = before }
    /// Everything in `draw` is moved, scaled or turned.
    pub fn changed(&mut self, xf: Xf, draw: impl FnOnce(&mut Painter)) { let before = self.pen.clone(); self.pen.go_in(xf); draw(self); self.pen = before }
}

fn clip(scene: &mut Scene, pen: &mut Pen, shape: &Shape, at: Point, area: Rect) {
    let area = area.offset(at.x, at.y);
    let (area, corners, path) = match form(shape, area) { Form::Box(area, corners) => (area, corners, None), Form::Path(path) => (path.bounds(), Corners::NONE, Some(path)) };
    scene.clips.push(Clip { area, corners, xf: pen.xf, parent: pen.clip, path });
    pen.clip = (scene.clips.len() - 1) as u32;
    pen.seen = pen.seen.intersection(pen.global(area));
}

fn solid(fill: &Fill) -> Color { match fill { Fill::Solid(color) => *color, Fill::Linear { stops, .. } | Fill::Radial { stops, .. } | Fill::Angular { stops, .. } => stops.first().map_or(Color::WHITE, |stop| stop.color) } }

/// A part of an outline, by how long it is.
fn trimmed(path: &Path, from: f64, to: f64) -> Path {
    let mut parts: Vec<Vec<Point>> = Vec::new();
    let (mut at, mut start) = (Point::ZERO, Point::ZERO);
    for step in &path.steps {
        match *step {
            Step::Move(to) => { parts.push(vec![to]); (at, start) = (to, to) }
            Step::Line(to) => { if let Some(part) = parts.last_mut() { part.push(to) } at = to }
            Step::Close => { if let Some(part) = parts.last_mut() { part.push(start) } at = start }
            Step::Quad(bend, to) => { if let Some(part) = parts.last_mut() { for step in 1..=24 { let (t, u) = (step as f64 / 24.0, 1.0 - step as f64 / 24.0); part.push(point(u * u * at.x + 2.0 * u * t * bend.x + t * t * to.x, u * u * at.y + 2.0 * u * t * bend.y + t * t * to.y)) } } at = to }
            Step::Cubic(one, two, to) => {
                if let Some(part) = parts.last_mut() { for step in 1..=32 {
                    let (t, u) = (step as f64 / 32.0, 1.0 - step as f64 / 32.0);
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    part.push(point(a * at.x + b * one.x + c * two.x + d * to.x, a * at.y + b * one.y + c * two.y + d * to.y));
                } }
                at = to;
            }
        }
    }
    let whole: f64 = parts.iter().map(|part| part.windows(2).map(|two| two[0].distance(two[1])).sum::<f64>()).sum();
    let (from, to) = (from.clamp(0.0, 1.0) * whole, to.clamp(0.0, 1.0) * whole);
    let (mut out, mut gone) = (Path::new(), 0.0);
    for part in parts {
        let mut is_drawing = false;
        for two in part.windows(2) {
            let long = two[0].distance(two[1]);
            let (first, last) = ((from - gone).max(0.0), (to - gone).min(long));
            if long > 0.0 && first < last {
                let on = |far: f64| point(two[0].x + (two[1].x - two[0].x) * far / long, two[0].y + (two[1].y - two[0].y) * far / long);
                if !is_drawing { let begin = on(first); out.move_to(begin.x, begin.y); is_drawing = true }
                let end = on(last);
                out.line_to(end.x, end.y);
            } else { is_drawing = false }
            gone += long;
        }
    }
    out
}

impl Tree {
    pub(crate) fn paint(&self, scene: &mut Scene) {
        scene.clear(self.window, self.scale);
        let mut pen = Pen { xf: Xf::ID, at: Point::ZERO, clip: 0, opacity: 1.0, fill: Fill::Solid(self.fg), seen: self.window.rect() };
        self.paint_node(self.root(), &mut pen, scene);
        for id in &self.portals {
            if !self.is_in_sight(*id) { continue }
            let node = self.node(*id);
            for (_, ghost) in &node.ghosts { self.paint_node(*ghost, &mut pen.clone(), scene) }
            for kid in node.kids.iter().skip(1) { self.paint_node(*kid, &mut pen.clone(), scene) }
        }
        self.paint_hands(&mut pen, scene);
    }

    /// Those in it from back to front, with those on their way out at the places they had.
    pub(crate) fn in_order(&self, id: NodeId) -> smallvec::SmallVec<[NodeId; 8]> {
        let node = self.node(id);
        if let Some(chosen) = node.chosen { return smallvec::smallvec![chosen] }
        let mut all: smallvec::SmallVec<[NodeId; 8]> = smallvec::SmallVec::new();
        if node.ghosts.is_empty() { all.extend(node.kids.iter().copied()) } else {
            for at in 0..=node.kids.len() {
                all.extend(node.ghosts.iter().filter(|(place, _)| *place == at || (at == node.kids.len() && *place > at)).map(|(_, ghost)| *ghost));
                if let Some(kid) = node.kids.get(at) { all.push(*kid) }
            }
        }
        if matches!(node.kind, Kind::Stack { .. } | Kind::Depth(_) | Kind::Custom(_) | Kind::Group | Kind::Lazy(_)) {
            let heights: smallvec::SmallVec<[f64; 8]> = all.iter().map(|id| self.height(*id)).collect();
            if heights.iter().any(|height| *height != 0.0) {
                let mut order: Vec<usize> = (0..all.len()).collect();
                order.sort_by(|one, two| heights[*one].total_cmp(&heights[*two]));
                all = order.into_iter().map(|at| all[at]).collect();
            }
        }
        all
    }

    /// Whether the one it belongs to is one of those that are shown.
    fn is_in_sight(&self, id: NodeId) -> bool {
        let mut at = id;
        while let Some(parent) = self.node(at).parent { if self.node(parent).chosen.is_some_and(|chosen| chosen != at) { return false } at = parent }
        true
    }

    /// Its `.z_index(…)`.
    fn height(&self, mut id: NodeId) -> f64 {
        loop {
            let node = self.node(id);
            match &node.kind { Kind::Depthwise(height) => return *height, Kind::View(_) | Kind::Moving { .. } => {}, kind if kind.is_around() => {}, _ => return 0.0 }
            match node.kids.first() { Some(kid) => id = *kid, None => return 0.0 }
        }
    }

    fn paint_kids(&self, id: NodeId, pen: &mut Pen, scene: &mut Scene) {
        // What is far outside of what can be seen needn't be looked at.
        let is_long = matches!(self.node(id).kind, Kind::Stack { .. } | Kind::Lazy(_) | Kind::Custom(_)) && self.node(id).kids.len() > 1;
        for kid in self.in_order(id) {
            if is_long {
                let area = self.node(kid).shown(self.now).offset(pen.at.x, pen.at.y);
                if !pen.sees(area.inset(-160.0, -160.0)) { continue }
            }
            self.paint_node(kid, pen, scene);
        }
    }

    fn paint_node(&self, id: NodeId, around: &mut Pen, scene: &mut Scene) {
        let node = self.node(id);
        if matches!(node.kind, Kind::Empty | Kind::Spacer(_)) || !node.has_place { return }
        let shown = node.shown(self.now);
        let size = shown.size();
        let mut pen = around.clone();
        pen.at = point(around.at.x + shown.x, around.at.y + shown.y);
        if let Some(trans) = &node.trans { let part = trans.way.at(self.now).0[0]; pass(&trans.how, part, size, &mut pen); if pen.opacity <= 0.001 { return } }

        let own;
        let kind = match &node.numbers { Some(way) if !matches!(node.kind, Kind::Offset(..) | Kind::Scale { .. } | Kind::Turn { .. } | Kind::Moving { .. }) => { own = with_numbers(&node.kind, &way.at(self.now).0); &own } _ => &node.kind };
        let pen = &mut pen;
        let put = |what: What, pen: &Pen, scene: &mut Scene| scene.items.push(Item { what, xf: pen.xf, clip: pen.clip, opacity: pen.opacity });
        match kind {
            Kind::Text(_) => {
                let Some(laid) = &node.laid else { return };
                let at = pen.at;
                if !pen.sees(rect(at.x, at.y, laid.size.w, laid.size.h).inset(-4.0, -4.0)) { return }
                if let Fill::Solid(color) = pen.fill {
                    for run in &laid.runs { put(What::Glyphs { run: run.clone(), at, color: run.color.unwrap_or(color) }, pen, scene) }
                    for line in &laid.strokes { put(What::Shape { area: rect(at.x + line.x as f64, at.y + line.y as f64, line.width as f64, line.thickness as f64), corners: Corners::NONE, fill: line.color.unwrap_or(color).into(), line: None }, pen, scene) }
                } else {
                    // Letters with a gradient: it is seen only where they are.
                    let area = pen.area(size);
                    put(What::Begin(Group::pale(pen.opacity, pen.global(area))), pen, scene);
                    let inner = Pen { opacity: 1.0, ..pen.clone() };
                    put(What::Shape { area, corners: Corners::NONE, fill: pen.fill.clone(), line: None }, &inner, scene);
                    put(What::Mask, &inner, scene);
                    for run in &laid.runs { put(What::Glyphs { run: run.clone(), at, color: Color::WHITE }, &inner, scene) }
                    put(What::End, pen, scene);
                }
            }
            Kind::Field(field) => self.paint_field(id, field, pen.at, size, solid(&pen.fill), &mut Painter { scene, pen: Pen { at: pen.at, ..pen.clone() }, scale: self.scale }),
            Kind::Picture { picture, show, tint, corners } => {
                let area = pen.area(size);
                if area.is_empty() || !pen.sees(area) { return }
                let whole = rect(0.0, 0.0, 1.0, 1.0);
                let part = match show {
                    Show::Fill(stays) => {
                        let (own, ratio) = (picture.size(), area.w / area.h);
                        if own.w <= 0.0 || own.h <= 0.0 { return }
                        let picture = own.w / own.h;
                        if picture > ratio { let part = ratio / picture; rect((1.0 - part) * stays.x, 0.0, part, 1.0) } else { let part = picture / ratio; rect(0.0, (1.0 - part) * stays.y, 1.0, part) }
                    }
                    _ => whole,
                };
                put(What::Picture { picture: picture.clone(), area, part, corners: *corners, tint: tint.then(|| solid(&pen.fill)) }, pen, scene);
            }
            Kind::Shape(spec) => self.paint_shape(id, spec, pen, size, scene),
            Kind::Canvas(draw) => {
                if !pen.sees(pen.area(size)) { return }
                draw(&mut Painter { scene, pen: pen.clone(), scale: self.scale }, size);
            }
            Kind::Film(corners) => { let area = pen.area(size); put(What::Film { area, corners: *corners }, pen, scene) }

            Kind::Opacity(opacity) => {
                if *opacity <= 0.0005 { return }
                pen.opacity *= opacity.min(1.0) as f32;
                self.paint_kids(id, pen, scene);
            }
            Kind::Offset(..) | Kind::Scale { .. } | Kind::Turn { .. } => {
                let inner = self.inner(id);
                if inner.a == 0.0 && inner.b == 0.0 { return }
                pen.go_in(inner);
                self.paint_kids(id, pen, scene);
            }
            Kind::Scroll(spec) => {
                if !spec.spills { clip(scene, pen, &Shape::RECT, pen.at, size.rect()) }
                let bar = pen.clone();
                pen.go_in(self.inner(id));
                self.paint_kids(id, pen, scene);
                if spec.shows_bar { self.paint_bar(id, spec, &bar, size, scene) }
            }
            Kind::Clip(shape) => {
                if shape == &Shape::RECT && !pen.sees(pen.area(size)) { return }
                clip(scene, pen, shape, pen.at, size.rect());
                if pen.seen.is_empty() { return }
                self.paint_kids(id, pen, scene);
            }
            Kind::Foreground(fill) => { pen.fill = fill.clone(); self.paint_kids(id, pen, scene) }
            Kind::Shadow { color, radius, x, y } => {
                if color.a > 0.0 {
                    let mut under = pen.clone();
                    under.at = point(pen.at.x + x, pen.at.y + y);
                    match self.outline(id, size) {
                        Some(shape) => if let Form::Box(area, corners) = form(&shape, under.area(size)) { put(What::Shadow { area, corners, color: *color, radius: *radius }, &under, scene) },
                        None => {
                            let area = under.area(size).inset(-radius * 2.0 - 40.0, -radius * 2.0 - 40.0);
                            if under.sees(area) {
                                put(What::Begin(Group { opacity: under.opacity, blur: *radius, area: under.global(area), colorfulness: 1.0, tint: Some(*color) }), &under, scene);
                                under.opacity = 1.0;
                                self.paint_kids(id, &mut under, scene);
                                put(What::End, pen, scene);
                            }
                        }
                    }
                }
                self.paint_kids(id, pen, scene);
            }
            Kind::Blur(radius) if *radius > 0.01 => self.paint_group(id, Group { opacity: pen.opacity, blur: *radius, area: pen.global(pen.area(size).inset(-radius * 3.0, -radius * 3.0)), colorfulness: 1.0, tint: None }, pen, scene),
            Kind::Saturation(by) if (*by - 1.0).abs() > 0.001 => self.paint_group(id, Group { opacity: pen.opacity, blur: 0.0, area: pen.global(pen.area(size).inset(-40.0, -40.0)), colorfulness: *by as f32, tint: None }, pen, scene),
            Kind::Grouped if pen.opacity < 0.999 => self.paint_group(id, Group::pale(pen.opacity, pen.global(pen.area(size).inset(-40.0, -40.0))), pen, scene),
            Kind::Mask => {
                let (main, mask) = (node.kids.first().copied(), node.kids.get(1).copied());
                let (Some(main), Some(mask)) = (main, mask) else { return };
                let area = pen.area(size);
                if !pen.sees(area) { return }
                put(What::Begin(Group::pale(pen.opacity, pen.global(area))), pen, scene);
                let inner = &mut Pen { opacity: 1.0, ..pen.clone() };
                self.paint_node(main, inner, scene);
                put(What::Mask, inner, scene);
                self.paint_node(mask, inner, scene);
                put(What::End, pen, scene);
            }
            Kind::Portal => if let Some(main) = node.kids.first() { self.paint_node(*main, pen, scene) },
            Kind::Behind(_) => for kid in node.kids.iter().rev() { self.paint_node(*kid, pen, scene) },
            Kind::Effect(make) => {
                let look = make(&self.geo(id));
                if look.opacity <= 0.0005 || look.scale_x == 0.0 || look.scale_y == 0.0 { return }
                pen.go_in(look.xf(size));
                let opacity = (look.opacity.min(1.0)) as f32;
                if look.blur > 0.01 || (look.saturation - 1.0).abs() > 0.001 {
                    let area = pen.global(pen.area(size).inset(-look.blur * 3.0 - 20.0, -look.blur * 3.0 - 20.0));
                    self.paint_group(id, Group { opacity: pen.opacity * opacity, blur: look.blur, area, colorfulness: look.saturation as f32, tint: None }, pen, scene);
                } else {
                    pen.opacity *= opacity;
                    self.paint_kids(id, pen, scene);
                }
            }
            _ => self.paint_kids(id, pen, scene),
        }
    }

    fn paint_group(&self, id: NodeId, group: Group, pen: &Pen, scene: &mut Scene) {
        if !group.area.touches(pen.seen) { return }
        scene.items.push(Item { what: What::Begin(group), xf: pen.xf, clip: pen.clip, opacity: 1.0 });
        self.paint_kids(id, &mut Pen { opacity: 1.0, ..pen.clone() }, scene);
        scene.items.push(Item { what: What::End, xf: pen.xf, clip: pen.clip, opacity: 1.0 });
    }

    fn paint_shape(&self, id: NodeId, spec: &ShapeSpec, pen: &Pen, size: Size, scene: &mut Scene) {
        let area = pen.area(size);
        if !pen.sees(area.inset(-20.0, -20.0)) { return }
        let fill = spec.fill.clone().unwrap_or_else(|| pen.fill.clone());
        if matches!(fill, Fill::Solid(color) if color.a <= 0.0) { return }
        let mut put = |what: What| scene.items.push(Item { what, xf: pen.xf, clip: pen.clip, opacity: pen.opacity });
        // An outline that was made is kept, so that a renderer finds what it drew of it.
        let kept = |make: &dyn Fn() -> Path| {
            let mut known = self.node(id).path.borrow_mut();
            match &*known { Some((of, path)) if *of == area && self.node(id).numbers.is_none() => path.clone(), _ => { let path = Rc::new(make()); *known = Some((area, path.clone())); path } }
        };
        let whole = |shape: &Shape| -> Path { match form(shape, area) { Form::Box(area, corners) => { let mut path = Path::new(); path.rounded(area, corners); path } Form::Path(path) => (*path).clone() } };
        if let (Some((from, to)), Some(line)) = (spec.trim, &spec.line) {
            let line = match line { ShapeLine::Inside(width) => Line::new(*width), ShapeLine::On(line) => line.clone() };
            if to <= from { return }
            let path = match spec.shape {
                // Swift's circle begins at the right.
                Shape::Circle => { let side = area.w.min(area.h); let mut path = Path::new(); path.arc(area.mid(), side / 2.0, side / 2.0, from.max(0.0) * 360.0, to.min(1.0) * 360.0, true); Rc::new(path) }
                _ => Rc::new(trimmed(&whole(&spec.shape), from, to)),
            };
            return put(What::Path { path, fill, line: Some(line) });
        }
        match (&spec.line, &spec.shape) {
            (None, Shape::Path(_)) | (None, Shape::Ellipse) => put(What::Path { path: kept(&|| whole(&spec.shape)), fill, line: None }),
            (None, shape) => match form(shape, area) { Form::Box(area, corners) => put(What::Shape { area, corners, fill, line: None }), Form::Path(_) => put(What::Path { path: kept(&|| whole(shape)), fill, line: None }) },
            (Some(ShapeLine::Inside(width)), shape) => match form(shape, area) {
                Form::Box(area, corners) => put(What::Shape { area, corners, fill, line: Some(*width) }),
                Form::Path(_) => put(What::Path { path: kept(&|| whole(&Shape::Inset(Rc::new(shape.clone()), width / 2.0))), fill, line: Some(Line::new(*width)) }),
            },
            (Some(ShapeLine::On(line)), shape) => match form(shape, area) {
                Form::Box(area, corners) if line.dash.is_none() => {
                    let by = line.width / 2.0;
                    let more = |radius: f64| if radius > 0.0 { radius + by } else { 0.0 };
                    let corners = Corners { top_leading: more(corners.top_leading), top_trailing: more(corners.top_trailing), bottom_trailing: more(corners.bottom_trailing), bottom_leading: more(corners.bottom_leading), round: corners.round };
                    put(What::Shape { area: area.inset(-by, -by), corners, fill, line: Some(line.width) })
                }
                _ => put(What::Path { path: kept(&|| whole(shape)), fill, line: Some(line.clone()) }),
            },
        }
    }

    /// The shape of something that covers all of its own room, for a shadow that needs no picture of it.
    fn outline(&self, id: NodeId, size: Size) -> Option<Shape> {
        let node = self.node(id);
        let kid = || node.kids.first().and_then(|kid| (self.node(*kid).shown(self.now).size() == size).then(|| self.outline(*kid, size)).flatten());
        let is_full = |fill: &Option<Fill>| match fill { Some(Fill::Solid(color)) => color.a >= 0.99, Some(Fill::Linear { stops, .. } | Fill::Radial { stops, .. } | Fill::Angular { stops, .. }) => stops.iter().all(|stop| stop.color.a >= 0.99), None => false };
        match &node.kind {
            Kind::Shape(spec) if spec.line.is_none() && is_full(&spec.fill) && !matches!(spec.shape, Shape::Path(_) | Shape::Ellipse) => Some(spec.shape.clone()),
            Kind::Picture { corners, tint: false, show, .. } if !matches!(show, Show::Own(_)) => Some(Shape::Rect(*corners)),
            Kind::Film(corners) => Some(Shape::Rect(*corners)),
            Kind::Clip(shape) if !matches!(shape, Shape::Path(_) | Shape::Ellipse) => kid().map(|_| shape.clone()),
            Kind::Behind(_) => node.kids.get(1).and_then(|back| self.outline(*back, size)).or_else(kid),
            Kind::Depth(_) => node.kids.iter().find_map(|kid| (self.node(*kid).size == size).then(|| self.outline(*kid, size)).flatten()),
            Kind::Offset(..) | Kind::Scale { .. } | Kind::Turn { .. } | Kind::Opacity(_) | Kind::Mask | Kind::Effect(_) | Kind::Scroll(_) | Kind::Stack { .. } | Kind::Lazy(_) | Kind::Custom(_) | Kind::Group | Kind::Pad(_) => None,
            kind if kind.is_around() || matches!(kind, Kind::View(_) | Kind::Moving { .. } | Kind::Geometry(_)) => kid(),
            _ => None,
        }
    }

    fn paint_bar(&self, id: NodeId, spec: &crate::scroll::ScrollSpec, pen: &Pen, size: Size, scene: &mut Scene) {
        let Some(state) = self.scroll_state(id) else { return };
        let opacity = self.hands.bar_opacity(id, self.now);
        if state.most() < 1.0 || opacity <= 0.0 { return }
        let down = spec.axis == pplay_draw::Axis::Down;
        let long = if down { size.h } else { size.w } - 6.0;
        let part = (long * state.seen / state.content).max(28.0).min(long);
        let start = 3.0 + (long - part) * (state.offset / state.most()).clamp(0.0, 1.0);
        let wide = 5.0;
        let area = if down { rect(pen.at.x + size.w - wide - 3.0, pen.at.y + start, wide, part) } else { rect(pen.at.x + start, pen.at.y + size.h - wide - 3.0, part, wide) };
        let color = solid(&pen.fill).opacity(0.45 * opacity);
        scene.items.push(Item { what: What::Shape { area, corners: Corners::circular(wide / 2.0), fill: color.into(), line: None }, xf: pen.xf, clip: pen.clip, opacity: pen.opacity });
    }

    /// What is held by the pointer, and the ring around what has the keys.
    fn paint_hands(&self, pen: &mut Pen, scene: &mut Scene) {
        let Some((id, age)) = self.hands.focus.filter(|_| self.hands.shows_focus) else { return };
        if !self.is_there(id, age) || matches!(self.node(id).kind, Kind::Field(_)) { return }
        let area = self.global(id);
        let shape = self.outline(id, self.node(id).size).unwrap_or(Shape::rounded(8.0));
        if let Form::Box(area, corners) = form(&shape, area.inset(-3.0, -3.0)) {
            let corners = if corners.is_none() { Corners::all(6.0) } else { let more = |radius: f64| radius + 3.0; Corners { top_leading: more(corners.top_leading), top_trailing: more(corners.top_trailing), bottom_trailing: more(corners.bottom_trailing), bottom_leading: more(corners.bottom_leading), round: corners.round } };
            scene.items.push(Item { what: What::Shape { area, corners, fill: self.fg.opacity(0.9).into(), line: Some(2.0) }, xf: pen.xf, clip: 0, opacity: 1.0 });
        }
    }
}

/// What a transition does to something that is `part` of the way there.
fn pass(how: &Transition, part: f64, size: Size, pen: &mut Pen) {
    match how {
        Transition::Identity => {}
        Transition::Opacity => pen.opacity *= part.clamp(0.0, 1.0) as f32,
        Transition::Scale { scale, anchor } => { let by = scale + (1.0 - scale) * part; pen.go_in(Xf::scaled(by, by).around(size.rect().at(*anchor))) }
        Transition::Move(side) => {
            let far = 1.0 - part;
            pen.go_in(match side { crate::el::Side::Top => Xf::moved(0.0, -size.h * far), crate::el::Side::Bottom => Xf::moved(0.0, size.h * far), crate::el::Side::Leading => Xf::moved(-size.w * far, 0.0), crate::el::Side::Trailing => Xf::moved(size.w * far, 0.0) })
        }
        Transition::Offset(x, y) => pen.go_in(Xf::moved(x * (1.0 - part), y * (1.0 - part))),
        Transition::Both(one, two) => { pass(one, part, size, pen); pass(two, part, size, pen) }
        Transition::Apart { coming, .. } => pass(coming, part, size, pen),
        Transition::Timed(how, _) => pass(how, part, size, pen),
    }
}

#[allow(unused)] const _: (f64, V, fn(&Kind) -> Option<crate::anim::Values>) = (INF, V::Top, numbers);
