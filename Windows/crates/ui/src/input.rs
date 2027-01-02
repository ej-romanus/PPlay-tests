//! What the pointer, a finger and the keys do to what is there.

use std::any::Any;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use pplay_base::exec::seconds;
use pplay_base::{Bind, Task, clock, spawn};
use pplay_draw::text::{Cut, Font, Setting, Words};
use pplay_draw::{Axis, Color, H, Point, Rect, Size, Unit, point, rect};
use pplay_window::{Button, Cursor, Event, Key, Mods, Pointer, WheelPhase, Zone};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::el::{Act, El, Kind, Shape};
use crate::paint::{Painter, is_within};
use crate::tree::{NodeId, Tree, TreeCell, settle};

// MARK: What is told

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Began, Moved, Ended, /// Something else took the pointer, so nothing should come of it.
    Cancelled }

/// One step of a drag. All places are in the element's own points, or in the window's with [`DragSpec::global`].
#[derive(Clone, Copy, Debug)]
pub struct Drag { pub phase: Phase, pub start: Point, pub at: Point, pub dx: f64, pub dy: f64, /// Points for each second.
    pub speed: Point, pub pointer: Pointer, pub mods: Mods }

/// What begins a drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragSpec { /// It begins once the pointer is this far from where it was pressed. Swift's usual is 10.
    pub least: f64, /// Only when it goes this way more than the other.
    pub axis: Option<Axis>, /// Everything else goes on beside it, Swift's `.simultaneousGesture`.
    pub beside: bool, /// Places are the window's.
    pub global: bool }

impl Default for DragSpec { fn default() -> Self { DragSpec { least: 10.0, axis: None, beside: false, global: false } } }
impl DragSpec {
    pub fn after(least: f64) -> DragSpec { DragSpec { least, ..DragSpec::default() } }
    pub fn along(self, axis: Axis) -> DragSpec { DragSpec { axis: Some(axis), ..self } }
    pub fn beside(self) -> DragSpec { DragSpec { beside: true, ..self } }
    pub fn global(self) -> DragSpec { DragSpec { global: true, ..self } }
}

#[derive(Clone, Debug)]
pub struct KeyPress { pub key: Key, pub mods: Mods, /// It is held down and comes again.
    pub repeats: bool, /// It was let go.
    pub is_up: bool }

/// A key with what is held beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut { pub key: Key, pub mods: Mods, /// It counts again and again while it is held.
    pub repeats: bool }

impl Shortcut {
    pub fn new(key: Key) -> Shortcut { Shortcut { key, mods: Mods::default(), repeats: false } }
    /// A letter with Ctrl, where the Mac has Command.
    pub fn ctrl(letter: char) -> Shortcut { Shortcut { key: Key::Char(letter), mods: Mods { ctrl: true, ..Mods::default() }, repeats: false } }
    pub fn with_ctrl(mut self) -> Shortcut { self.mods.ctrl = true; self }
    pub fn with_shift(mut self) -> Shortcut { self.mods.shift = true; self }
    pub fn with_alt(mut self) -> Shortcut { self.mods.alt = true; self }
    pub fn repeating(mut self) -> Shortcut { self.repeats = true; self }
}

/// What is dragged over an element, and then dropped there or not.
#[derive(Clone)]
pub struct Dropped { pub at: Point, pub phase: Drop, pub what: Load }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop { Over, Gone, Here }
#[derive(Clone)]
pub enum Load { Files(Rc<[PathBuf]>), /// Something of PPlay's own, from `.draggable(…)`.
    Thing(Rc<dyn Any>) }
impl Load { pub fn thing<T: 'static>(&self) -> Option<&T> { match self { Load::Thing(thing) => thing.downcast_ref(), _ => None } } }

// MARK: Text fields

/// A line to type in. Made with [`crate::widgets::text_field`].
#[derive(Clone)]
pub struct Field { pub text: Bind<String>, pub prompt: Rc<str>, pub prompt_color: Option<Color>, pub tint: Color, pub is_secret: bool, pub lines: usize, pub on_submit: Option<Act>, /// What may be typed.
    pub allows: Option<Rc<dyn Fn(char) -> bool>>, /// With another number all that stands in it is chosen.
    pub chosen: u64 }

/// What a field that is there keeps.
pub(crate) struct Editor { text: String, caret: usize, /// The other end of what is selected.
    anchor: usize, composing: Option<(String, usize)>, /// How far its text is moved to the left, so that the caret can be seen.
    left: f64, since: Instant, undo: Vec<(String, usize)>, redo: Vec<(String, usize)>, chosen: u64 }

impl Editor {
    pub fn new(field: &Field) -> Editor { let text = field.text.get(); let caret = text.len(); Editor { text, caret, anchor: caret, composing: None, left: 0.0, since: clock::now(), undo: vec![], redo: vec![], chosen: field.chosen } }
    /// The value was changed from outside.
    pub fn follow(&mut self, field: &Field) {
        let text = field.text.get();
        if text != self.text { (self.caret, self.anchor) = (text.len(), text.len()); self.text = text; self.undo.clear(); self.redo.clear() }
        if field.chosen != self.chosen { (self.anchor, self.caret, self.chosen) = (0, self.text.len(), field.chosen) }
    }
    fn selected(&self) -> std::ops::Range<usize> { self.caret.min(self.anchor)..self.caret.max(self.anchor) }
    fn keep(&mut self) { if self.undo.last().is_none_or(|last| last.0 != self.text) { self.undo.push((self.text.clone(), self.caret)); if self.undo.len() > 100 { self.undo.remove(0); } } self.redo.clear() }
    fn put(&mut self, text: &str) { self.keep(); let range = self.selected(); let at = range.start + text.len(); self.text.replace_range(range, text); (self.caret, self.anchor) = (at, at) }
    fn before(&self, at: usize, by_word: bool) -> usize {
        let text = &self.text[..at];
        if !by_word { return grapheme_before(text) }
        let end = text.trim_end_matches(|one: char| !one.is_alphanumeric());
        end.rfind(|one: char| !one.is_alphanumeric()).map_or(0, |at| at + end[at..].chars().next().map_or(1, char::len_utf8))
    }
    fn after(&self, at: usize, by_word: bool) -> usize {
        let text = &self.text[at..];
        if !by_word { return at + grapheme_after(text) }
        let word = text.find(|one: char| !one.is_alphanumeric()).unwrap_or(text.len());
        let rest = text[word..].find(char::is_alphanumeric).unwrap_or(text.len() - word);
        at + word + rest
    }
}

/// Joined letters, accents and emoji in several parts count as one.
fn joins(one: char) -> bool { matches!(one as u32, 0x300..=0x36F | 0x1AB0..=0x1AFF | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0x200D | 0xE0020..=0xE007F) }
fn grapheme_before(text: &str) -> usize {
    let mut at = text.len();
    for (start, one) in text.char_indices().rev() {
        at = start;
        if joins(one) { continue }
        if text[..start].ends_with('\u{200D}') { continue }
        break;
    }
    at
}
fn grapheme_after(text: &str) -> usize {
    let mut all = text.char_indices();
    let mut was_joiner = false;
    all.next();
    for (at, one) in all { if !joins(one) && !was_joiner { return at } was_joiner = one == '\u{200D}' }
    text.len()
}

// MARK: The hands

type There = (NodeId, u32);

/// The pointer that is down.
struct Hold {
    pointer: Pointer, start: Point, at: Point, clicks: u32, mods: Mods,
    path: SmallVec<[There; 32]>,
    press: Option<There>, is_inside: bool,
    drag: SmallVec<[There; 2]>,
    /// A page that a finger moves.
    scroll: Option<There>,
    timers: Vec<Task>, pressing: Option<There>,
    /// A long hold did something, so letting go does nothing more.
    is_spent: bool,
    has_moved: bool,
    steps: SmallVec<[(Instant, Point); 8]>,
    carries: Option<Load>, over: Option<There>,
    field: Option<There>,
}

#[derive(Default)]
pub(crate) struct Hands {
    at: Option<Point>, is_mouse: bool,
    hovered: SmallVec<[There; 8]>,
    hold: Option<Hold>,
    pub focus: Option<There>,
    /// The keys brought it there, so the ring around it is seen.
    pub shows_focus: bool,
    pub wants_focus: Option<There>, pub drops_focus: bool,
    wheel: Option<(There, Axis)>,
    waiting_tap: Option<Task>,
    blink: Option<Task>,
    bars: FxHashMap<NodeId, Instant>,
    files: Option<(Rc<[PathBuf]>, Option<There>)>,
    /// A picture of what is carried, and where it is.
    pub carried: Option<El>,
}

impl Hands {
    /// A bar is seen while its page moves, and a moment longer.
    pub fn bar_opacity(&self, id: NodeId, now: Instant) -> f64 {
        let Some(moved) = self.bars.get(&id) else { return 0.0 };
        let gone = now.saturating_duration_since(*moved).as_secs_f64();
        (1.0 - (gone - 0.8) / 0.3).clamp(0.0, 1.0)
    }
}

/// What came of an event.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reply { pub is_used: bool }

#[derive(Clone, Copy, PartialEq)]
enum Look { Press, Hover, Wheel, Drop }

type Acts = SmallVec<[Box<dyn FnOnce()>; 4]>;

impl Tree {
    /// Everything at a place, from the innermost outwards. Empty where there is nothing to touch.
    fn path(&self, at: Point, look: Look) -> SmallVec<[NodeId; 32]> {
        let mut path = SmallVec::new();
        // What lies over the window comes first, and then the elements that it belongs to.
        for portal in self.portals.iter().rev() {
            if self.node(*portal).kids.iter().skip(1).rev().any(|kid| self.seek(*kid, at, look, &mut path)) { return path }
        }
        self.seek(self.root(), at, look, &mut path);
        path
    }

    fn seek(&self, id: NodeId, at: Point, look: Look, path: &mut SmallVec<[NodeId; 32]>) -> bool {
        let node = self.node(id);
        if !node.has_place || node.trans.as_ref().is_some_and(|trans| trans.leaves) { return false }
        let shown = node.shown(self.now);
        let at = point(at.x - shown.x, at.y - shown.y);
        let size = shown.size();
        let is_in = size.rect().contains(at);
        let mut inside = at;
        match &node.kind {
            Kind::Empty | Kind::Spacer(_) | Kind::Hits(false) => return false,
            Kind::Opacity(opacity) if *opacity < 0.01 => return false,
            Kind::Clip(shape) => if !is_within(shape, size.rect(), at) { return false },
            Kind::Scroll(spec) if !spec.spills && !is_in => return false,
            _ => {}
        }
        if matches!(node.kind, Kind::Offset(..) | Kind::Scale { .. } | Kind::Turn { .. } | Kind::Scroll(_)) {
            let Some(back) = self.inner(id).inverse() else { return false };
            inside = back.point(at);
        }
        let found = match &node.kind {
            Kind::Mask | Kind::Portal => node.kids.first().is_some_and(|kid| self.seek(*kid, inside, look, path)),
            Kind::Behind(_) => node.kids.iter().any(|kid| self.seek(*kid, inside, look, path)),
            _ => self.in_order(id).iter().rev().any(|kid| self.seek(*kid, inside, look, path)),
        };
        let is_solid = || match &node.kind {
            Kind::Text(_) | Kind::Picture { .. } | Kind::Canvas(_) | Kind::Film(_) | Kind::Field(_) | Kind::Press(..) | Kind::Barrier => is_in,
            Kind::Shape(spec) => spec.fill.as_ref().is_none_or(|fill| !matches!(fill, pplay_draw::Fill::Solid(color) if color.a <= 0.0)) && is_within(&spec.shape, size.rect(), at),
            Kind::HitShape(shape) => is_within(shape, size.rect(), at),
            Kind::Hover(_) | Kind::Cursor(_) | Kind::Zone(_) => look == Look::Hover && is_in,
            Kind::Scroll(_) | Kind::Wheel(_) | Kind::WheelSeen(_) | Kind::Pinch(_) => look == Look::Wheel && is_in,
            Kind::Drop(_) => look == Look::Drop && is_in,
            _ => false,
        };
        if found || is_solid() { path.push(id); return true }
        false
    }

    fn there(&self, id: NodeId) -> There { (id, self.age(id)) }
    fn still(&self, one: There) -> Option<NodeId> { self.is_there(one.0, one.1).then_some(one.0) }
    fn local(&self, id: NodeId, at: Point) -> Point { self.to_window(id, false).inverse().map_or(at, |back| back.point(at)) }
    fn is_over(&self, id: NodeId, at: Point) -> bool { self.node(id).shown(self.now).size().rect().contains(self.local(id, at)) }
    fn is_enabled(&self, id: NodeId) -> bool { self.node(id).env.is_enabled() }

    /// What the pointer should look like, and what of the window's frame is here.
    pub fn zone(&self, at: Point) -> Zone {
        for id in self.path(at, Look::Hover) {
            match &self.node(id).kind { Kind::Zone(zone) => return *zone, Kind::Press(..) | Kind::Tap { .. } | Kind::Drag(..) | Kind::Field(_) | Kind::HitShape(_) | Kind::Barrier => return Zone::Content, _ => {} }
        }
        Zone::Content
    }
    pub fn cursor(&self) -> Cursor {
        let Some(at) = self.hands.at else { return Cursor::Arrow };
        if self.hands.hold.as_ref().is_some_and(|hold| hold.carries.is_some()) { return Cursor::Grabbing }
        for id in self.path(at, Look::Hover) { match &self.node(id).kind { Kind::Cursor(cursor) => return *cursor, Kind::Field(_) if self.is_enabled(id) => return Cursor::Text, _ => {} } }
        Cursor::Arrow
    }

    /// Where typed letters go, for the window of an input method.
    pub fn typing(&self) -> Option<Rect> {
        let id = self.still(self.hands.focus?)?;
        let (Kind::Field(field), Some(editor)) = (&self.node(id).kind, &self.node(id).editor) else { return None };
        let size = self.node(id).size;
        let x = self.letters_to(id, field, editor, editor.caret) - editor.left;
        Some(self.to_window(id, false).rect(rect(x, 0.0, 1.0, size.h)))
    }

    // MARK: Fields

    fn field_setting(&self, id: NodeId) -> Setting { Setting { lines: Some(1), align: H::Leading, cut: Cut::Tail, least_scale: 1.0, keeps_lines: false, ..(**self.node(id).env.text()).clone() } }
    fn field_font(&self, id: NodeId) -> Font { self.node(id).env.text().font.clone() }
    pub(crate) fn field_height(&self, id: NodeId, field: &Field) -> f64 {
        let setting = self.field_setting(id);
        let one = pplay_text::lay_out(&Words::plain("Ag"), &setting, None, None, self.scale).size.h;
        one * field.lines.max(1) as f64
    }
    /// What is seen of it, and where in that a place of the text is.
    fn seen_text(&self, field: &Field, editor: &Editor) -> String {
        let mut text = editor.text.clone();
        if let Some((composing, _)) = &editor.composing { text.insert_str(editor.caret, composing) }
        if field.is_secret { "•".repeat(text.chars().count()) } else { text }
    }
    fn letters_to(&self, id: NodeId, field: &Field, editor: &Editor, at: usize) -> f64 {
        let text = &editor.text[..at.min(editor.text.len())];
        let more = editor.composing.as_ref().filter(|_| at == editor.caret).map_or("", |(text, caret)| &text[..*caret]);
        let text = if field.is_secret { "•".repeat(text.chars().count() + more.chars().count()) } else { format!("{text}{more}") };
        if text.is_empty() { 0.0 } else { pplay_text::width(&text, &self.field_font(id)) }
    }
    fn letter_at(&self, id: NodeId, field: &Field, x: f64) -> usize {
        let Some(editor) = &self.node(id).editor else { return 0 };
        let x = x + editor.left;
        let mut places: Vec<usize> = Vec::new();
        let mut at = 0;
        loop { places.push(at); if at >= editor.text.len() { break } at += grapheme_after(&editor.text[at..]) }
        // The widths only grow, so half of them can be left out each time.
        let (mut low, mut high) = (0, places.len() - 1);
        while low < high { let middle = (low + high) / 2; if self.letters_to(id, field, editor, places[middle + 1]) <= x { low = middle + 1 } else { high = middle } }
        let next = places.get(low + 1).copied();
        match next { Some(next) if (self.letters_to(id, field, editor, places[low]) + self.letters_to(id, field, editor, next)) / 2.0 < x => next, _ => places[low] }
    }

    pub(crate) fn paint_field(&self, id: NodeId, field: &Field, _at: Point, size: Size, color: Color, painter: &mut Painter) {
        let Some(editor) = &self.node(id).editor else { return };
        let setting = self.field_setting(id);
        let has_focus = self.hands.focus == Some(self.there(id));
        let text = self.seen_text(field, editor);
        painter.clipped(&Shape::RECT, rect(-1.0, -4.0, size.w + 2.0, size.h + 8.0), |painter| {
            let middle = size.h / 2.0;
            if text.is_empty() {
                painter.text(Words::plain(field.prompt.clone()), &setting, field.prompt_color.unwrap_or(color.opacity(0.5)), point(0.0, middle), Unit::LEADING);
            }
            let range = editor.selected();
            if has_focus && !range.is_empty() {
                let (from, to) = (self.letters_to(id, field, editor, range.start), self.letters_to(id, field, editor, range.end));
                painter.fill(&Shape::rounded(2.0), rect(from - editor.left, 0.0, to - from, size.h), field.tint.opacity(0.35));
            }
            if !text.is_empty() { painter.text(text.as_str(), &setting, color, point(-editor.left, middle), Unit::LEADING); }
            if let Some((composing, _)) = &editor.composing {
                let from = self.letters_to(id, field, &Editor { composing: None, ..editor.copy() }, editor.caret);
                let wide = pplay_text::width(composing, &self.field_font(id));
                painter.fill(&Shape::RECT, rect(from - editor.left, size.h - 1.5, wide, 1.0), color);
            }
            let is_lit = (self.now.saturating_duration_since(editor.since).as_millis() / 530) % 2 == 0;
            if has_focus && range.is_empty() && is_lit {
                let x = self.letters_to(id, field, editor, editor.caret) - editor.left;
                painter.fill(&Shape::RECT, rect(x.min(size.w - 1.5).max(0.0), 1.0, 1.5, size.h - 2.0), field.tint);
            }
        });
    }

    /// Something of a field changed: the caret is lit and can be seen.
    fn show_caret(&mut self, id: NodeId) {
        let Kind::Field(field) = self.node(id).kind.clone() else { return };
        let Some(mut editor) = self.node_mut(id).editor.take() else { return };
        editor.since = self.now;
        let (x, wide) = (self.letters_to(id, &field, &editor, editor.caret), self.node(id).size.w);
        let whole = self.letters_to(id, &field, &editor, editor.text.len());
        editor.left = editor.left.min(x).max(x - wide + 2.0).min((whole - wide + 2.0).max(0.0)).max(0.0);
        self.node_mut(id).editor = Some(editor);
        self.is_dirty = true;
        self.inbox.ask();
    }

    /// Returns what has to be told, and whether the key was for the field.
    fn type_key(&mut self, id: NodeId, press: &KeyPress, acts: &mut Acts) -> bool {
        let Kind::Field(field) = self.node(id).kind.clone() else { return false };
        let Some(mut editor) = self.node_mut(id).editor.take() else { return false };
        let before = editor.text.clone();
        let (shift, by_word) = (press.mods.shift, press.mods.ctrl);
        let mut is_used = true;
        let go = |editor: &mut Editor, to: usize| { editor.caret = to; if !shift { editor.anchor = to } };
        match &press.key {
            Key::Left => { let to = if !shift && !editor.selected().is_empty() { editor.selected().start } else { editor.before(editor.caret, by_word) }; go(&mut editor, to) }
            Key::Right => { let to = if !shift && !editor.selected().is_empty() { editor.selected().end } else if editor.caret >= editor.text.len() { editor.caret } else { editor.after(editor.caret, by_word) }; go(&mut editor, to) }
            Key::Home => go(&mut editor, 0),
            Key::End => { let to = editor.text.len(); go(&mut editor, to) }
            Key::Backspace => { if editor.selected().is_empty() { editor.anchor = editor.before(editor.caret, by_word) } if !editor.selected().is_empty() { editor.put("") } }
            Key::Delete => { if editor.selected().is_empty() && editor.caret < editor.text.len() { editor.anchor = editor.after(editor.caret, by_word) } if !editor.selected().is_empty() { editor.put("") } }
            Key::Enter => match &field.on_submit { Some(act) => { let act = act.clone(); acts.push(Box::new(move || act())) } None => is_used = false },
            Key::Char('a') if press.mods.ctrl => (editor.anchor, editor.caret) = (0, editor.text.len()),
            Key::Char(key @ ('c' | 'x')) if press.mods.ctrl => {
                let range = editor.selected();
                if !range.is_empty() && !field.is_secret { pplay_window::copy(&editor.text[range]); if *key == 'x' { editor.put("") } }
            }
            Key::Char('v') if press.mods.ctrl => if let Some(text) = pplay_window::pasted() {
                let text: String = text.chars().map(|one| if one == '\n' || one == '\r' || one == '\t' { ' ' } else { one }).filter(|one| !one.is_control() && field.allows.as_ref().is_none_or(|allows| allows(*one))).collect();
                editor.put(text.trim_end());
            },
            Key::Char('z') if press.mods.ctrl && !shift => if let Some((text, caret)) = editor.undo.pop() { let now = (std::mem::replace(&mut editor.text, text), editor.caret); editor.redo.push(now); (editor.caret, editor.anchor) = (caret, caret) },
            Key::Char('z' | 'y') if press.mods.ctrl => if let Some((text, caret)) = editor.redo.pop() { let now = (std::mem::replace(&mut editor.text, text), editor.caret); editor.undo.push(now); (editor.caret, editor.anchor) = (caret.min(editor.text.len()), caret.min(editor.text.len())) },
            // Letters come as text. They must not do anything else on the way.
            Key::Char(_) | Key::Space => is_used = !(press.mods.ctrl || press.mods.alt || press.mods.win),
            _ => is_used = false,
        }
        let text = editor.text.clone();
        self.node_mut(id).editor = Some(editor);
        if text != before { acts.push(Box::new(move || field.text.set(text))) }
        if is_used { self.show_caret(id) }
        // The letter itself has still to come.
        is_used && !matches!(&press.key, Key::Char(_) if !press.mods.ctrl) && press.key != Key::Space
    }

    fn type_text(&mut self, text: &str, acts: &mut Acts) -> bool {
        let Some(id) = self.hands.focus.and_then(|focus| self.still(focus)) else { return false };
        let Kind::Field(field) = self.node(id).kind.clone() else { return false };
        let text: String = text.chars().filter(|one| !one.is_control() && field.allows.as_ref().is_none_or(|allows| allows(*one))).collect();
        let Some(editor) = &mut self.node_mut(id).editor else { return false };
        editor.composing = None;
        if !text.is_empty() { editor.put(&text); let text = editor.text.clone(); acts.push(Box::new(move || field.text.set(text))) }
        self.show_caret(id);
        true
    }

    // MARK: The focus

    /// Everything that can have the keys, in the order in which one reads.
    fn stops(&self) -> Vec<NodeId> {
        fn look(tree: &Tree, id: NodeId, all: &mut Vec<NodeId>) {
            let node = tree.node(id);
            if !node.has_place { return }
            match &node.kind {
                Kind::Opacity(opacity) if *opacity < 0.01 => return,
                Kind::Hits(false) => return,
                Kind::Field(_) | Kind::Focus { .. } if node.env.is_enabled() => all.push(id),
                Kind::Press(_, _, spec) if spec.is_focusable && node.env.is_enabled() => all.push(id),
                _ => {}
            }
            if let Some(chosen) = node.chosen { return look(tree, chosen, all) }
            for kid in &node.kids { look(tree, *kid, all) }
        }
        let mut all = vec![];
        look(self, self.front(), &mut all);
        all
    }

    /// What is over everything else, or else the whole page.
    pub(crate) fn front(&self) -> NodeId { self.barriers.last().copied().unwrap_or(self.root()) }
    pub(crate) fn focused(&self) -> Option<NodeId> { self.hands.focus.and_then(|focus| self.still(focus)) }
    /// Gives it the keys with the next picture.
    pub(crate) fn ask_focus(&mut self, id: NodeId) { self.hands.wants_focus = Some(self.there(id)); self.hands.shows_focus = true; self.is_dirty = true; self.inbox.ask() }

    fn set_focus(&mut self, to: Option<NodeId>, acts: &mut Acts) {
        let to = to.map(|id| self.there(id));
        if self.hands.focus == to { return }
        let old = std::mem::replace(&mut self.hands.focus, to);
        self.is_dirty = true;
        self.inbox.ask();
        for (one, has) in [(old, false), (to, true)] {
            let Some(id) = one.and_then(|one| self.still(one)) else { continue };
            if let Some(editor) = &mut self.node_mut(id).editor { editor.composing = None; if !has { editor.anchor = editor.caret } }
            // Those around it are told too: a field can say by `.focused(…)` on itself or on what is around it.
            let mut at = Some(id);
            while let Some(around) = at {
                if let Kind::Focus { tell: Some(tell), .. } = &self.node(around).kind { let tell = tell.clone(); acts.push(Box::new(move || tell(has))) }
                at = self.node(around).parent.filter(|parent| self.node(*parent).kind.is_around());
            }
        }
        if let Some(task) = self.hands.blink.take() { acts.push(Box::new(move || task.cancel())) }
        if let Some(id) = to.and_then(|to| self.still(to)) && matches!(self.node(id).kind, Kind::Field(_)) {
            self.show_caret(id);
            let inbox = self.inbox.clone();
            self.hands.blink = Some(spawn(async move { loop { seconds(0.53).await; inbox.ask(); } }));
        }
    }

    /// A field around or in an element that asks for the keys.
    fn focus_of(&self, id: NodeId) -> NodeId {
        let mut at = id;
        loop {
            let node = self.node(at);
            if matches!(node.kind, Kind::Field(_)) { return at }
            match &node.kind { kind if kind.is_around() || matches!(kind, Kind::View(_)) => {}, _ => return id }
            match node.kids.first() { Some(kid) => at = *kid, None => return id }
        }
    }

    fn grant_focus(&mut self, acts: &mut Acts) {
        if std::mem::take(&mut self.hands.drops_focus) { self.set_focus(None, acts) }
        if let Some(wants) = self.hands.wants_focus.take() && let Some(id) = self.still(wants) { let id = self.focus_of(id); self.set_focus(Some(id), acts) }
        if let Some(focus) = self.hands.focus && self.still(focus).is_none() { self.hands.focus = None; if let Some(task) = self.hands.blink.take() { acts.push(Box::new(move || task.cancel())) } }
    }

    // MARK: The pointer

    fn hover(&mut self, acts: &mut Acts) {
        let path = match self.hands.at { Some(at) if self.hands.is_mouse => self.path(at, Look::Hover), _ => SmallVec::new() };
        let now: SmallVec<[There; 8]> = path.into_iter().filter(|id| matches!(self.node(*id).kind, Kind::Hover(_))).map(|id| self.there(id)).collect();
        let before = std::mem::replace(&mut self.hands.hovered, now.clone());
        for one in &before { if !now.contains(one) && let Some(id) = self.still(*one) && let Kind::Hover(act) = &self.node(id).kind { let act = act.clone(); acts.push(Box::new(move || act(None, true))) } }
        for one in &now {
            let Kind::Hover(act) = &self.node(one.0).kind else { continue };
            let (act, at, is_new) = (act.clone(), self.local(one.0, self.hands.at.unwrap()), !before.contains(one));
            acts.push(Box::new(move || act(Some(at), is_new)));
        }
    }

    fn tell_drag(&self, one: There, hold: &Hold, phase: Phase, acts: &mut Acts) {
        let Some(id) = self.still(one) else { return };
        let Kind::Drag(spec, act) = &self.node(id).kind else { return };
        let to = |at: Point| if spec.global { at } else { self.local(id, at) };
        let (start, at) = (to(hold.start), to(hold.at));
        let speed = hold.speed(self.now);
        let (act, drag) = (act.clone(), Drag { phase, start, at, dx: at.x - start.x, dy: at.y - start.y, speed, pointer: hold.pointer, mods: hold.mods });
        acts.push(Box::new(move || act(drag)));
    }

    fn set_pressed(&self, one: Option<There>, is: bool, acts: &mut Acts) {
        if let Some(id) = one.and_then(|one| self.still(one)) && let Kind::Press(tell, ..) = &self.node(id).kind { let tell = tell.clone(); acts.push(Box::new(move || tell(is))) }
    }

    fn press(&mut self, cell: &Rc<TreeCell>, at: Point, button: Button, clicks: u32, pointer: Pointer, mods: Mods, acts: &mut Acts) -> bool {
        let path: SmallVec<[NodeId; 32]> = self.path(at, Look::Press);
        self.hands.shows_focus = false;
        self.is_dirty = true;
        if button == Button::Right { return path.iter().any(|id| matches!(self.node(*id).kind, Kind::Secondary(_))) && { self.hands.hold = Some(Hold::new(self, at, clicks, pointer, mods, &path)); self.hands.hold.as_mut().unwrap().is_spent = true; true } }
        if button != Button::Left { return false }
        if let Some(hold) = self.hands.hold.take() { self.cancel(hold, acts) }
        let mut hold = Hold::new(self, at, clicks, pointer, mods, &path);
        // A tap next to a field takes the keys from it.
        let field = path.iter().copied().find(|id| matches!(self.node(*id).kind, Kind::Field(_)) && self.is_enabled(*id));
        if let Some(id) = field {
            self.set_focus(Some(id), acts);
            let Kind::Field(spec) = self.node(id).kind.clone() else { unreachable!() };
            let to = self.letter_at(id, &spec, self.local(id, at).x);
            if let Some(editor) = &mut self.node_mut(id).editor {
                match clicks { 2 => { let start = if to == 0 { 0 } else { let end = editor.after(to.min(editor.text.len()), false).min(editor.text.len()); editor.before(end, true).min(to) }; let end = editor.text[start..].find(|one: char| !one.is_alphanumeric()).map_or(editor.text.len(), |at| start + at); (editor.anchor, editor.caret) = (start, end) } 3.. => (editor.anchor, editor.caret) = (0, editor.text.len()), _ => { editor.caret = to; if !mods.shift { editor.anchor = to } } }
            }
            self.show_caret(id);
            hold.field = Some(self.there(id));
        } else if self.hands.focus.and_then(|focus| self.still(focus)).is_some_and(|id| matches!(self.node(id).kind, Kind::Field(_))) { self.set_focus(None, acts) }

        hold.press = path.iter().copied().find(|id| matches!(self.node(*id).kind, Kind::Press(..)) && self.is_enabled(*id)).map(|id| self.there(id));
        self.set_pressed(hold.press, true, acts);
        for id in &path {
            match &self.node(*id).kind {
                Kind::Drag(spec, _) if spec.least <= 0.0 && self.is_enabled(*id) => if hold.drag.is_empty() || spec.beside { hold.drag.push(self.there(*id)) },
                Kind::Hold { after, pressing, .. } if hold.pressing.is_none() && self.is_enabled(*id) => {
                    hold.pressing = Some(self.there(*id));
                    if let Some(pressing) = pressing.clone() { acts.push(Box::new(move || pressing(true))) }
                    let (after, cell, one) = (*after, Rc::downgrade(cell), self.there(*id));
                    hold.timers.push(spawn(async move { seconds(after).await; if let Some(cell) = cell.upgrade() { held(&cell, one) } }));
                }
                Kind::Press(_, _, spec) if spec.repeats && hold.press == Some(self.there(*id)) => {
                    let (cell, one) = (Rc::downgrade(cell), self.there(*id));
                    hold.timers.push(spawn(async move { seconds(0.45).await; while let Some(cell) = cell.upgrade() { again(&cell, one); seconds(0.1).await } }));
                }
                _ => {}
            }
        }
        // A finger that stays is what the right button is for a mouse.
        if matches!(pointer, Pointer::Touch(_)) && path.iter().any(|id| matches!(self.node(*id).kind, Kind::Secondary(_))) {
            let cell = Rc::downgrade(cell);
            hold.timers.push(spawn(async move { seconds(0.5).await; if let Some(cell) = cell.upgrade() { held_for_menu(&cell) } }));
        }
        if let Some(wait) = self.hands.waiting_tap.take() { if clicks > 1 { acts.push(Box::new(move || wait.cancel())) } else { self.hands.waiting_tap = Some(wait) } }
        for one in hold.drag.clone() { self.tell_drag(one, &hold, Phase::Began, acts) }
        // A page that still rolls stops under a finger.
        if matches!(pointer, Pointer::Touch(_)) {
            for id in &path { if matches!(self.node(*id).kind, Kind::Scroll(_)) { let state = self.node_mut(*id).scroll_mut(); if state.way.take().is_some() { state.wanted = None; hold.is_spent = true } } }
            if hold.is_spent { self.set_pressed(hold.press.take(), false, acts) }
        }
        self.hands.hold = Some(hold);
        !path.is_empty()
    }

    fn cancel(&mut self, mut hold: Hold, acts: &mut Acts) {
        for timer in hold.timers.drain(..) { acts.push(Box::new(move || timer.cancel())) }
        if hold.is_inside { self.set_pressed(hold.press.take(), false, acts) }
        self.end_pressing(&mut hold, acts);
        for one in std::mem::take(&mut hold.drag) { self.tell_drag(one, &hold, Phase::Cancelled, acts) }
        if let Some(id) = hold.scroll.and_then(|one| self.still(one)) { let now = self.now; self.node_mut(id).scroll_mut().let_go(false, now, |end| end) }
        self.hands.carried = None;
        if let (Some(over), Some(what)) = (hold.over, hold.carries) { self.tell_drop(over, Point::ZERO, Drop::Gone, what, acts); }
    }

    fn end_pressing(&self, hold: &mut Hold, acts: &mut Acts) {
        if let Some(id) = hold.pressing.take().and_then(|one| self.still(one)) && let Kind::Hold { pressing: Some(pressing), .. } = &self.node(id).kind { let pressing = pressing.clone(); acts.push(Box::new(move || pressing(false))) }
    }

    fn moved(&mut self, at: Point, acts: &mut Acts) {
        let Some(mut hold) = self.hands.hold.take() else { return };
        let now = self.now;
        let last = hold.at;
        hold.at = at;
        hold.steps.push((now, at));
        if hold.steps.len() > 8 { hold.steps.remove(0); }
        let (dx, dy) = (at.x - hold.start.x, at.y - hold.start.y);
        let far = dx.hypot(dy);
        let is_touch = matches!(hold.pointer, Pointer::Touch(_));

        if let Some(what) = hold.carries.clone() {
            let over = self.path(at, Look::Drop).into_iter().find(|id| matches!(self.node(*id).kind, Kind::Drop(_))).map(|id| self.there(id));
            if hold.over != over && let Some(old) = hold.over { self.tell_drop(old, at, Drop::Gone, what.clone(), acts); }
            hold.over = over;
            if let Some(over) = over { self.tell_drop(over, at, Drop::Over, what, acts); }
            self.is_dirty = true;
            self.hands.hold = Some(hold);
            return;
        }
        if let Some(id) = hold.field.and_then(|one| self.still(one)) {
            let Kind::Field(field) = self.node(id).kind.clone() else { unreachable!() };
            if far > 3.0 && hold.clicks == 1 { let to = self.letter_at(id, &field, self.local(id, at).x); if let Some(editor) = &mut self.node_mut(id).editor { editor.caret = to } self.show_caret(id) }
        }
        if let Some(id) = hold.scroll.and_then(|one| self.still(one)) {
            let Kind::Scroll(spec) = &self.node(id).kind else { unreachable!() };
            let by = if spec.axis == Axis::Down { at.y - last.y } else { at.x - last.x };
            self.node_mut(id).scroll_mut().drag(by, now);
            self.note_scroll(id);
            self.hands.hold = Some(hold);
            return;
        }
        // Something that is held gives up when the pointer goes too far.
        if let Some(id) = hold.pressing.and_then(|one| self.still(one)) && let Kind::Hold { far: most, .. } = self.node(id).kind && far > most {
            self.end_pressing(&mut hold, acts);
        }
        if far > 10.0 && !hold.has_moved { hold.has_moved = true; if hold.pressing.is_none() { for timer in hold.timers.drain(..) { acts.push(Box::new(move || timer.cancel())) } } }
        for one in hold.drag.clone() { self.tell_drag(one, &hold, Phase::Moved, acts) }
        let is_free = hold.drag.iter().all(|one| self.still(*one).is_some_and(|id| matches!(&self.node(id).kind, Kind::Drag(spec, _) if spec.beside)));
        if is_free && !hold.is_spent {
            for one in hold.path.clone() {
                let Some(id) = self.still(one) else { continue };
                if hold.drag.contains(&one) || !self.is_enabled(id) { continue }
                match &self.node(id).kind {
                    Kind::Drag(spec, _) if spec.least > 0.0 && far >= spec.least && spec.axis.is_none_or(|axis| if axis == Axis::Down { dy.abs() > dx.abs() } else { dx.abs() > dy.abs() }) => {
                        let beside = spec.beside;
                        hold.drag.push(one);
                        if !beside { self.give_up(&mut hold, acts) }
                        self.tell_drag(one, &hold, Phase::Began, acts);
                        if !beside { break }
                    }
                    Kind::DragOut(make) if !is_touch && far > 5.0 => {
                        let Some((what, look)) = make() else { continue };
                        self.give_up(&mut hold, acts);
                        hold.carries = Some(Load::Thing(what));
                        self.hands.carried = Some(look);
                        break;
                    }
                    Kind::Scroll(spec) if is_touch && !spec.is_disabled => {
                        let axis = spec.axis;
                        let (along, across) = if axis == Axis::Down { (dy, dx) } else { (dx, dy) };
                        if along.abs() < 8.0 || along.abs() < across.abs() { continue }
                        if self.scroll_state(id).is_none_or(|state| state.most() < 1.0) { continue }
                        self.give_up(&mut hold, acts);
                        hold.scroll = Some(one);
                        self.node_mut(id).scroll_mut().drag(0.0, now);
                        break;
                    }
                    _ => {}
                }
            }
        }
        // A button is only pressed while the pointer is on it, or close to it.
        if let Some(id) = hold.press.and_then(|one| self.still(one)) {
            let at = self.local(id, at);
            let is_inside = self.node(id).size.rect().inset(-12.0, -12.0).contains(at);
            if is_inside != hold.is_inside { hold.is_inside = is_inside; self.set_pressed(hold.press, is_inside, acts) }
        }
        self.hands.hold = Some(hold);
    }

    /// Something else has the pointer now, so letting go presses nothing.
    fn give_up(&self, hold: &mut Hold, acts: &mut Acts) {
        for timer in hold.timers.drain(..) { acts.push(Box::new(move || timer.cancel())) }
        if hold.is_inside { self.set_pressed(hold.press, false, acts) }
        hold.press = None;
        self.end_pressing(hold, acts);
        hold.is_spent = true;
    }

    fn released(&mut self, cell: &Rc<TreeCell>, at: Point, button: Button, acts: &mut Acts) -> bool {
        let Some(mut hold) = self.hands.hold.take() else { return false };
        self.is_dirty = true;
        hold.at = at;
        for timer in hold.timers.drain(..) { acts.push(Box::new(move || timer.cancel())) }
        if button == Button::Right {
            if hold.start.distance(at) < 12.0 { self.secondary(&hold, acts) }
            return true;
        }
        if let Some(what) = hold.carries.take() {
            self.hands.carried = None;
            if let Some(over) = hold.over { self.tell_drop(over, at, Drop::Here, what, acts); }
            return true;
        }
        self.end_pressing(&mut hold, acts);
        for one in hold.drag.clone() { self.tell_drag(one, &hold, Phase::Ended, acts) }
        if let Some(id) = hold.scroll.and_then(|one| self.still(one)) { self.let_go(id, true); return true }
        if hold.press.is_some() && hold.is_inside { self.set_pressed(hold.press, false, acts) }
        if hold.is_spent { return true }
        let is_near = hold.start.distance(at) < 12.0;
        // The innermost that wants one tap, and the innermost that wants two.
        let find = |count: u32| hold.path.iter().enumerate().find_map(|(place, one)| { let id = self.still(*one)?; (matches!(&self.node(id).kind, Kind::Tap { count: wants, .. } if *wants == count) && self.is_enabled(id)).then_some((place, id)) });
        // What lies further in than a drag that took the pointer still counts, and nothing else.
        let most = hold.drag.iter().filter(|one| self.still(**one).is_some_and(|id| !matches!(&self.node(id).kind, Kind::Drag(spec, _) if spec.beside))).filter_map(|one| hold.path.iter().position(|other| other == one)).min().unwrap_or(usize::MAX);
        let (single, double) = (if is_near { find(1) } else { None }.filter(|one| one.0 < most), if is_near { find(2) } else { None }.filter(|one| one.0 < most));
        let press = hold.press.filter(|_| hold.is_inside).and_then(|one| self.still(one)).and_then(|id| Some((hold.path.iter().position(|one| one.0 == id)?, id)));
        let tap = |id: NodeId| -> Option<Box<dyn FnOnce()>> { match &self.node(id).kind { Kind::Tap { act, .. } => { let (act, at) = (act.clone(), self.local(id, at)); Some(Box::new(move || act(at))) } Kind::Press(_, act, _) => { let act = act.clone(); Some(Box::new(move || act())) } _ => None } };
        let first = match (single, press) { (Some(one), Some(two)) => Some(if one.0 < two.0 { one } else { two }), (one, two) => one.or(two) };
        match (first, double) {
            (first, Some((place, id))) if hold.clicks % 2 == 0 && first.is_none_or(|first| place <= first.0 || !matches!(self.node(first.1).kind, Kind::Press(..))) => {
                let act = tap(id);
                if let Some(wait) = self.hands.waiting_tap.take() { acts.push(Box::new(move || wait.cancel())) }
                acts.extend(act);
            }
            // It could still become two.
            (Some((place, id)), Some((other, _))) if other <= place => if let Some(act) = tap(id) {
                let cell = Rc::downgrade(cell);
                let wait = pplay_window::system().double_click.min(0.3);
                self.hands.waiting_tap = Some(spawn(async move { seconds(wait).await; act(); if let Some(cell) = cell.upgrade() { settle(&cell, None) } }));
            },
            (Some((_, id)), _) => acts.extend(tap(id)),
            _ => {}
        }
        true
    }

    fn secondary(&self, hold: &Hold, acts: &mut Acts) {
        for one in &hold.path {
            if let Some(id) = self.still(*one) && let Kind::Secondary(act) = &self.node(id).kind && self.is_enabled(id) { let (act, at) = (act.clone(), self.local(id, hold.at)); acts.push(Box::new(move || act(at))); return }
        }
    }

    fn tell_drop(&self, one: There, at: Point, phase: Drop, what: Load, acts: &mut Acts) -> bool {
        let Some(id) = self.still(one) else { return false };
        let Kind::Drop(act) = &self.node(id).kind else { return false };
        let (act, at) = (act.clone(), self.local(id, at));
        acts.push(Box::new(move || { act(Dropped { at, phase, what }); }));
        true
    }

    // MARK: Pages

    /// Its bar is seen for a moment.
    fn note_scroll(&mut self, id: NodeId) {
        let now = self.now;
        self.is_dirty = true;
        self.inbox.ask();
        if self.hands.bars.insert(id, now).is_none_or(|before| now.saturating_duration_since(before) > Duration::from_millis(400)) {
            let inbox = self.inbox.clone();
            spawn(async move { for _ in 0..30 { seconds(0.05).await; inbox.ask() } });
        }
    }

    fn let_go(&mut self, id: NodeId, rolls: bool) {
        let Kind::Scroll(spec) = self.node(id).kind.clone() else { return };
        let (now, seen) = (self.now, self.scroll_state(id).map_or(1.0, |state| state.seen));
        let edges = if spec.rests == crate::scroll::Rest::OnElement { self.edges(id) } else { vec![] };
        self.node_mut(id).scroll_mut().let_go(rolls, now, |end| match spec.rests {
            crate::scroll::Rest::Anywhere => end,
            crate::scroll::Rest::OnPage => (end / seen).round() * seen,
            crate::scroll::Rest::OnElement => edges.iter().copied().min_by(|one, two| (one - end).abs().total_cmp(&(two - end).abs())).unwrap_or(end),
        });
        self.note_scroll(id);
    }

    /// Where the elements of a row begin, as the offsets that bring each to the row's edge.
    pub(crate) fn edges(&self, scroll: NodeId) -> Vec<f64> {
        let Kind::Scroll(spec) = &self.node(scroll).kind else { return vec![] };
        let down = spec.axis == Axis::Down;
        let (mut at, mut start) = (self.node(scroll).kids.first().copied(), 0.0);
        while let Some(id) = at {
            let node = self.node(id);
            start += if down { node.at.y } else { node.at.x };
            match &node.kind {
                Kind::Lazy(_) => { let before = if down { spec.margins.top } else { spec.margins.leading }; return node.lazy().starts.iter().map(|one| one + start - before).collect() }
                Kind::Stack { axis, .. } if (*axis == Axis::Down) == down => { let before = if down { spec.margins.top } else { spec.margins.leading }; return self.items(id).iter().map(|item| { let at = self.node(*item).at; start + if down { at.y } else { at.x } - before }).collect() }
                _ => at = node.kids.first().copied(),
            }
        }
        vec![]
    }

    fn turn_wheel(&mut self, path: &[There], from: usize, dx: f64, dy: f64, phase: WheelPhase, mods: Mods) -> bool {
        let (dx, dy) = if mods.shift && dx == 0.0 { (dy, 0.0) } else { (dx, dy) };
        let now = self.now;
        // Two fingers stay with the page that they began to move.
        if matches!(phase, WheelPhase::Moved | WheelPhase::Ended | WheelPhase::Rolling) && let Some((one, axis)) = self.hands.wheel {
            let Some(id) = self.still(one) else { self.hands.wheel = None; return false };
            let by = if axis == Axis::Down { dy } else { dx };
            match phase {
                WheelPhase::Ended => { self.node_mut(id).scroll_mut().let_go(false, now, |end| end); self.note_scroll(id) }
                WheelPhase::Rolling => { let state = self.node_mut(id).scroll_mut(); if state.way.is_none() { state.offset = (state.offset - by).clamp(0.0, state.most()) } self.note_scroll(id) }
                _ => { self.node_mut(id).scroll_mut().drag(by, now); self.note_scroll(id) }
            }
            return true;
        }
        let axis = if dx.abs() > dy.abs() { Axis::Across } else { Axis::Down };
        for one in &path[from..] {
            let Some(id) = self.still(*one) else { continue };
            let Kind::Scroll(spec) = &self.node(id).kind else { continue };
            if spec.axis != axis || spec.is_disabled || self.scroll_state(id).is_none_or(|state| state.most() < 0.5) { continue }
            let by = if axis == Axis::Down { dy } else { dx };
            if phase == WheelPhase::Notch { if self.node_mut(id).scroll_mut().notch(by, now) { self.note_scroll(id); return true } continue }
            if dx == 0.0 && dy == 0.0 { return true }
            self.hands.wheel = Some((*one, axis));
            self.node_mut(id).scroll_mut().drag(by, now);
            self.note_scroll(id);
            return true;
        }
        false
    }

    /// The page that the keys move: the largest one that goes down.
    fn main_page(&self) -> Option<NodeId> {
        self.scrolls.iter().copied().filter(|id| matches!(&self.node(*id).kind, Kind::Scroll(spec) if spec.axis == Axis::Down) && self.scroll_state(*id).is_some_and(|state| state.most() > 1.0) && self.is_reached(*id))
            .max_by(|one, two| { let area = |id: NodeId| self.node(id).size.w * self.node(id).size.h; area(*one).total_cmp(&area(*two)) })
    }

    /// Whether the keys get there: not past a dialog, and not to what is on its way out.
    fn is_reached(&self, id: NodeId) -> bool {
        let barrier = self.barriers.last().copied();
        let (mut at, mut is_within) = (Some(id), barrier.is_none());
        while let Some(id) = at {
            let node = self.node(id);
            if node.trans.as_ref().is_some_and(|trans| trans.leaves) { return false }
            if Some(id) == barrier { is_within = true }
            at = node.parent;
            if let Some(parent) = at && self.node(parent).chosen.is_some_and(|chosen| chosen != id) { return false }
        }
        is_within
    }
}

impl Editor { fn copy(&self) -> Editor { Editor { text: self.text.clone(), caret: self.caret, anchor: self.anchor, composing: self.composing.clone(), left: self.left, since: self.since, undo: vec![], redo: vec![], chosen: self.chosen } } }

impl Hold {
    fn new(tree: &Tree, at: Point, clicks: u32, pointer: Pointer, mods: Mods, path: &[NodeId]) -> Hold {
        Hold { pointer, start: at, at, clicks, mods, path: path.iter().map(|id| tree.there(*id)).collect(), press: None, is_inside: true, drag: SmallVec::new(), scroll: None, timers: vec![], pressing: None, is_spent: false, has_moved: false,
               steps: smallvec::smallvec![(tree.now, at)], carries: None, over: None, field: None }
    }
    fn speed(&self, now: Instant) -> Point {
        let recent: SmallVec<[(Instant, Point); 8]> = self.steps.iter().copied().filter(|(when, _)| now.saturating_duration_since(*when) < Duration::from_millis(100)).collect();
        let (Some(first), Some(last)) = (recent.first(), recent.last()) else { return Point::ZERO };
        let time = last.0.saturating_duration_since(first.0).as_secs_f64();
        if time < 0.004 { return Point::ZERO }
        point((last.1.x - first.1.x) / time, (last.1.y - first.1.y) / time)
    }
}

/// Something was held for as long as it asked for.
fn held(cell: &Rc<TreeCell>, one: There) {
    let act = {
        let mut tree = cell.borrow_mut();
        let Some(id) = tree.still(one) else { return };
        let Kind::Hold { act, .. } = &tree.node(id).kind else { return };
        let act = act.clone();
        let Some(mut hold) = tree.hands.hold.take() else { return };
        if hold.pressing != Some(one) { tree.hands.hold = Some(hold); return }
        let mut acts = Acts::new();
        if hold.is_inside { tree.set_pressed(hold.press.take(), false, &mut acts) }
        hold.press = None;
        hold.is_spent = true;
        tree.hands.hold = Some(hold);
        acts.push(Box::new(move || act()));
        acts
    };
    run(cell, act);
}

fn again(cell: &Rc<TreeCell>, one: There) {
    let act = {
        let mut tree = cell.borrow_mut();
        let Some(id) = tree.still(one) else { return };
        let Kind::Press(_, act, _) = tree.node(id).kind.clone() else { return };
        let Some(hold) = &mut tree.hands.hold else { return };
        if hold.press != Some(one) || !hold.is_inside { return }
        // Letting go doesn't count once more.
        hold.is_spent = true;
        act
    };
    act();
    settle(cell, None);
}

fn held_for_menu(cell: &Rc<TreeCell>) {
    let acts = {
        let mut tree = cell.borrow_mut();
        let Some(mut hold) = tree.hands.hold.take() else { return };
        let mut acts = Acts::new();
        if !hold.is_spent && !hold.has_moved && hold.scroll.is_none() {
            tree.secondary(&hold, &mut acts);
            if hold.is_inside { tree.set_pressed(hold.press.take(), false, &mut acts) }
            (hold.press, hold.is_spent) = (None, true);
        }
        tree.hands.hold = Some(hold);
        acts
    };
    run(cell, acts);
}

fn run(cell: &Rc<TreeCell>, acts: Acts) {
    for act in acts { act(); settle(cell, None) }
    grant(cell);
}

/// Gives the keys to who asked for them.
fn grant(cell: &Rc<TreeCell>) {
    for _ in 0..4 {
        let acts = { let mut tree = cell.borrow_mut(); let mut acts = Acts::new(); tree.grant_focus(&mut acts); acts };
        if acts.is_empty() { return }
        for act in acts { act(); settle(cell, None) }
    }
}

/// After every picture: what is under the pointer may have moved. Returns whether anyone was told.
pub(crate) fn look_again(cell: &Rc<TreeCell>) -> bool {
    let mut acts = Acts::new();
    {
        let mut tree = cell.borrow_mut();
        tree.grant_focus(&mut acts);
        if tree.hands.at.is_some() && tree.hands.hold.is_none() {
            let before = tree.hands.hovered.clone();
            let mut told = Acts::new();
            tree.hover(&mut told);
            if before != tree.hands.hovered { acts.extend(told) }
        }
    }
    let is_any = !acts.is_empty();
    for act in acts { act() }
    is_any
}

/// Hands an event of the window to what it is for.
pub fn handle(cell: &Rc<TreeCell>, event: &Event) -> Reply {
    settle(cell, None);
    let mut acts = Acts::new();
    let mut is_used = true;
    {
        let mut tree = cell.borrow_mut();
        tree.now = clock::now();
        match event {
            Event::Move { at, pointer, mods } => {
                (tree.hands.at, tree.hands.is_mouse) = (Some(*at), !matches!(pointer, Pointer::Touch(_)));
                if let Some(hold) = &mut tree.hands.hold { hold.mods = *mods }
                tree.moved(*at, &mut acts);
                if tree.hands.hold.as_ref().is_none_or(|hold| hold.drag.is_empty() && hold.scroll.is_none()) { tree.hover(&mut acts) }
            }
            Event::Leave => { if tree.hands.hold.is_none() { tree.hands.at = None; tree.hover(&mut acts) } }
            Event::Press { at, button, clicks, pointer, mods } => {
                (tree.hands.at, tree.hands.is_mouse) = (Some(*at), !matches!(pointer, Pointer::Touch(_)));
                match button {
                    Button::Back | Button::Forward => {
                        drop(tree);
                        return key(cell, &KeyPress { key: if *button == Button::Back { Key::BrowserBack } else { Key::BrowserForward }, mods: *mods, repeats: false, is_up: false });
                    }
                    _ => is_used = tree.press(cell, *at, *button, *clicks, *pointer, *mods, &mut acts),
                }
            }
            Event::Release { at, button, .. } => is_used = tree.released(cell, *at, *button, &mut acts),
            Event::Cancel { .. } => if let Some(hold) = tree.hands.hold.take() { tree.cancel(hold, &mut acts) },
            Event::Wheel { at, dx, dy, phase, mods } => {
                tree.hands.at = Some(*at);
                if *phase == WheelPhase::Began { tree.hands.wheel = None }
                let path: Vec<There> = tree.path(*at, Look::Wheel).into_iter().map(|id| tree.there(id)).collect();
                let seen: Vec<crate::el::Act> = if !matches!(phase, WheelPhase::Notch | WheelPhase::Began) { vec![] }
                    else { path.iter().filter_map(|one| match &tree.node(one.0).kind { Kind::WheelSeen(act) => Some(act.clone()), _ => None }).collect() };
                drop(tree);
                if !seen.is_empty() { seen.iter().for_each(|act| act()); settle(cell, None) }
                // From the inside out: who takes it first has it.
                for (place, one) in path.iter().enumerate() {
                    let handler = { let tree = cell.borrow(); tree.still(*one).and_then(|id| match &tree.node(id).kind { Kind::Wheel(act) => Some(act.clone()), _ => None }) };
                    if let Some(handler) = handler { let took = handler(*dx, *dy, *phase); settle(cell, None); if took { return Reply { is_used: true } } continue }
                    let is_page = { let tree = cell.borrow(); tree.still(*one).is_some_and(|id| matches!(tree.node(id).kind, Kind::Scroll(_))) };
                    if is_page && cell.borrow_mut().turn_wheel(&path[..=place], place, *dx, *dy, *phase, *mods) { return Reply { is_used: true } }
                }
                if *phase == WheelPhase::Ended && !path.is_empty() { let mut tree = cell.borrow_mut(); return Reply { is_used: tree.turn_wheel(&path, 0, *dx, *dy, *phase, *mods) } }
                return Reply { is_used: false };
            }
            Event::Pinch { at, by } => {
                let act = tree.path(*at, Look::Wheel).into_iter().find_map(|id| match &tree.node(id).kind { Kind::Pinch(act) => Some(act.clone()), _ => None });
                match act { Some(act) => { let by = *by; acts.push(Box::new(move || act(by))) } None => is_used = false }
            }
            Event::KeyDown { key: pressed, repeats, mods } => { let press = KeyPress { key: pressed.clone(), mods: *mods, repeats: *repeats, is_up: false }; drop(tree); return key(cell, &press) }
            Event::KeyUp { key: pressed, mods } => { let press = KeyPress { key: pressed.clone(), mods: *mods, repeats: false, is_up: true }; drop(tree); return key(cell, &press) }
            Event::Text(text) => is_used = tree.type_text(text, &mut acts),
            Event::Composing { text, caret } => {
                let Some(id) = tree.hands.focus.and_then(|focus| tree.still(focus)) else { return Reply { is_used: false } };
                let Some(editor) = &mut tree.node_mut(id).editor else { return Reply { is_used: false } };
                editor.composing = (!text.is_empty()).then(|| (text.clone(), (*caret).min(text.len())));
                tree.show_caret(id);
            }
            Event::Resized { size, scale } => tree.resize(*size, *scale),
            Event::Focused(false) => { if let Some(hold) = tree.hands.hold.take() { tree.cancel(hold, &mut acts) } is_used = false }
            Event::FilesOver { at, paths } => {
                let over = tree.path(*at, Look::Drop).into_iter().find(|id| matches!(tree.node(*id).kind, Kind::Drop(_))).map(|id| tree.there(id));
                let files: Rc<[PathBuf]> = match &tree.hands.files { Some((files, _)) if files.len() == paths.len() => files.clone(), _ => paths.clone().into() };
                let before = tree.hands.files.take().and_then(|files| files.1);
                if before != over && let Some(before) = before { tree.tell_drop(before, *at, Drop::Gone, Load::Files(files.clone()), &mut acts); }
                is_used = over.is_some_and(|over| tree.tell_drop(over, *at, Drop::Over, Load::Files(files.clone()), &mut acts));
                tree.hands.files = Some((files, over));
            }
            Event::FilesGone => if let Some((files, Some(over))) = tree.hands.files.take() { tree.tell_drop(over, Point::ZERO, Drop::Gone, Load::Files(files), &mut acts); },
            Event::FilesDropped { at, paths } => {
                let over = tree.hands.files.take().and_then(|files| files.1).or_else(|| tree.path(*at, Look::Drop).into_iter().find(|id| matches!(tree.node(*id).kind, Kind::Drop(_))).map(|id| tree.there(id)));
                is_used = over.is_some_and(|over| tree.tell_drop(over, *at, Drop::Here, Load::Files(paths.clone().into()), &mut acts));
            }
            _ => is_used = false,
        }
    }
    run(cell, acts);
    Reply { is_used }
}

/// A key goes to what has the focus and outwards from there, then to the shortcuts of everything that is there, the newest first.
fn key(cell: &Rc<TreeCell>, press: &KeyPress) -> Reply {
    let used = Reply { is_used: true };
    // Who asked for every key, whoever has the focus.
    let (everywhere, chain): (Vec<_>, Vec<There>) = {
        let tree = cell.borrow();
        let focus = tree.hands.focus.and_then(|focus| tree.still(focus));
        let mut chain = vec![];
        let mut at = focus;
        while let Some(id) = at { chain.push(tree.there(id)); at = tree.node(id).parent }
        let everywhere = tree.shortcuts.iter().rev().filter(|id| matches!(tree.node(**id).kind, Kind::Shortcut(..)) && tree.is_enabled(**id) && tree.is_reached(**id)).map(|id| tree.there(*id)).collect::<Vec<_>>();
        (everywhere, chain)
    };
    let is_field = |one: &There| { let tree = cell.borrow(); tree.still(*one).is_some_and(|id| matches!(tree.node(id).kind, Kind::Field(_))) };
    for (place, one) in chain.iter().enumerate() {
        if place == 0 && is_field(one) && !press.is_up && press.key != Key::Escape && press.key != Key::Tab {
            // Those right around a field may want Enter or the arrows before it.
            for around in chain.iter().skip(1).take(6) {
                let handler = { let tree = cell.borrow(); tree.still(*around).and_then(|id| match &tree.node(id).kind { Kind::Keys(act) => Some(act.clone()), _ => None }) };
                if let Some(handler) = handler && !matches!(press.key, Key::Char(_) | Key::Space) { let took = handler(press); settle(cell, None); if took { grant(cell); return used } }
            }
            let mut acts = Acts::new();
            let took = { let mut tree = cell.borrow_mut(); tree.now = clock::now(); tree.type_key(one.0, press, &mut acts) };
            run(cell, acts);
            if took { return used }
            // The letter comes as text in a moment.
            if matches!(press.key, Key::Char(_) | Key::Space) && !press.mods.ctrl && !press.mods.alt { return Reply { is_used: false } }
            continue;
        }
        let handler = { let tree = cell.borrow(); tree.still(*one).and_then(|id| match &tree.node(id).kind { Kind::Keys(act) if tree.is_enabled(id) => Some(act.clone()), _ => None }) };
        if let Some(handler) = handler { let took = handler(press); settle(cell, None); if took { grant(cell); return used } }
    }
    if press.is_up { return Reply { is_used: false } }
    // A button that the keys chose is pressed by them.
    if matches!(press.key, Key::Enter | Key::Space) && press.mods == Mods::default() && !press.repeats {
        let act = { let tree = cell.borrow(); if tree.hands.shows_focus { tree.hands.focus.and_then(|focus| tree.still(focus)).and_then(|id| match &tree.node(id).kind { Kind::Press(_, act, _) => Some(act.clone()), _ => None }) } else { None } };
        if let Some(act) = act { act(); settle(cell, None); grant(cell); return used }
    }
    for one in everywhere {
        let act = { let tree = cell.borrow(); tree.still(one).and_then(|id| match &tree.node(id).kind { Kind::Shortcut(shortcut, act) if shortcut.key == press.key && shortcut.mods == press.mods && (shortcut.repeats || !press.repeats) => Some(act.clone()), _ => None }) };
        if let Some(act) = act { act(); settle(cell, None); grant(cell); return used }
    }
    let mut acts = Acts::new();
    let mut is_used = false;
    {
        let mut tree = cell.borrow_mut();
        tree.now = clock::now();
        match press.key {
            Key::Tab if !press.mods.ctrl && !press.mods.alt => {
                let stops = tree.stops();
                if !stops.is_empty() {
                    let now = tree.hands.focus.and_then(|focus| stops.iter().position(|id| *id == focus.0));
                    let next = match (now, press.mods.shift) { (Some(now), false) => (now + 1) % stops.len(), (Some(now), true) => (now + stops.len() - 1) % stops.len(), (None, false) => 0, (None, true) => stops.len() - 1 };
                    tree.hands.shows_focus = true;
                    tree.set_focus(Some(stops[next]), &mut acts);
                    tree.reveal(stops[next]);
                    is_used = true;
                }
            }
            Key::PageDown | Key::PageUp | Key::Home | Key::End | Key::Down | Key::Up if press.mods == Mods::default() => if let Some(page) = tree.main_page() {
                let now = tree.now;
                let state = tree.node_mut(page).scroll_mut();
                let by = match press.key { Key::PageDown => -state.seen * 0.9, Key::PageUp => state.seen * 0.9, Key::Home => f64::MAX / 4.0, Key::End => -f64::MAX / 4.0, Key::Down => -80.0, _ => 80.0 };
                is_used = state.notch(by, now);
                tree.note_scroll(page);
            },
            _ => {}
        }
    }
    run(cell, acts);
    Reply { is_used }
}

impl Tree {
    /// Scrolls until something can be seen.
    pub(crate) fn reveal(&mut self, id: NodeId) {
        let now = self.now;
        let mut at = self.node(id).parent;
        while let Some(page) = at {
            if let Kind::Scroll(spec) = &self.node(page).kind {
                let axis = spec.axis;
                let (area, view) = (self.global(id), self.global(page));
                let (start, end, from, to) = if axis == Axis::Down { (area.y, area.max_y(), view.y, view.max_y()) } else { (area.x, area.max_x(), view.x, view.max_x()) };
                let by = if start < from + 24.0 { from + 24.0 - start } else if end > to - 24.0 { to - 24.0 - end } else { 0.0 };
                if by != 0.0 { self.node_mut(page).scroll_mut().notch(by, now); self.note_scroll(page) }
            }
            at = self.node(page).parent;
        }
    }

    /// The one that the keys are for, to be told apart by what is in the window. `None` takes them from it.
    pub fn has_focus(&self) -> bool { self.hands.focus.is_some() }
}

/// Presses what has this name or these words, as a click on its middle would. For tests and tools. Returns whether it is there.
pub fn click(cell: &Rc<TreeCell>, name: &str) -> bool {
    let Some(at) = cell.borrow().find(name).map(Rect::mid) else { return false };
    let (pointer, mods) = (Pointer::Mouse, Mods::default());
    handle(cell, &Event::Move { at, pointer, mods });
    handle(cell, &Event::Press { at, button: Button::Left, clicks: 1, pointer, mods });
    handle(cell, &Event::Release { at, button: Button::Left, pointer, mods });
    true
}
