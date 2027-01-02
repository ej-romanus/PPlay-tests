//! Puts a page into a window of the system: events go in, pictures come out.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use pplay_draw::{Point, Scene};
use pplay_window::accesskit::TreeUpdate;
use pplay_window::{App, Event, Window, Zone};

use crate::cx::Cx;
use crate::el::El;
use crate::reader;
use crate::tree::{Tree, TreeCell, frame, needs_frame};

/// Puts a scene on the window's screen. Returns whether there was anything new to present.
pub type Show = Box<dyn FnMut(&Window, &Scene) -> bool>;
/// Gets every event first. Returns whether that was all that should come of it.
pub type First = Box<dyn FnMut(&Window, &Event) -> bool>;

pub struct Host { tree: Rc<TreeCell>, scene: Scene, show: Show, first: First, told: Told }

/// What the screen reader knows.
#[derive(Default)]
struct Told { mark: u64, at: Option<Instant>, waits: Rc<Cell<bool>> }

impl Host {
    pub fn new(window: &Window, show: Show, first: First, page: impl Fn(&mut Cx) -> El + 'static) -> Host {
        let tree = Tree::new(window.size(), window.scale(), page);
        let mine = window.clone();
        *tree.borrow().inbox.knock.borrow_mut() = Some(Rc::new(move || mine.ask_for_frame()));
        window.ask_for_frame();
        Host { tree, scene: Scene::default(), show, first, told: Told::default() }
    }
    pub fn tree(&self) -> &Rc<TreeCell> { &self.tree }

    /// Tells a screen reader what changed, a few times a second at most: a page that moves would keep it busy otherwise.
    fn tell(&mut self, window: &Window) {
        const PAUSE: Duration = Duration::from_millis(120);
        if !window.is_read() || self.told.waits.get() { return }
        if let Some(at) = self.told.at && at.elapsed() < PAUSE {
            let (waits, window) = (self.told.waits.clone(), window.clone());
            waits.set(true);
            pplay_base::spawn(async move { pplay_base::sleep(PAUSE).await; waits.set(false); window.ask_for_frame() });
            return
        }
        let update = reader::tell(&self.tree);
        let mark = reader::mark(&update);
        self.told.at = Some(Instant::now());
        if mark != self.told.mark { self.told.mark = mark; window.tell_tree(|| update) }
    }
}

impl App for Host {
    fn event(&mut self, window: &Window, event: Event) -> bool {
        if let Event::Act(request) = &event { let is_used = reader::act(&self.tree, request); window.ask_for_frame(); return is_used }
        let is_used = (self.first)(window, &event) || crate::input::handle(&self.tree, &event).is_used;
        if matches!(event, Event::Move { .. } | Event::Press { .. } | Event::Release { .. } | Event::Leave) { window.set_cursor(self.tree.borrow().cursor()) }
        if matches!(event, Event::Press { .. } | Event::KeyDown { .. } | Event::Text(_) | Event::Composing { .. } | Event::Focused(_)) { window.set_typing(self.tree.borrow().typing()) }
        if matches!(event, Event::Resized { .. }) || needs_frame(&self.tree) { window.ask_for_frame() }
        is_used
    }

    fn frame(&mut self, window: &Window) {
        let more = frame(&self.tree, &mut self.scene);
        if !(self.show)(window, &self.scene) { window.skipped() }
        self.tell(window);
        if more || needs_frame(&self.tree) { window.ask_for_frame() }
    }

    fn tree(&mut self, _: &Window) -> Option<TreeUpdate> { Some(reader::tell(&self.tree)) }

    fn zone(&self, at: Point) -> Zone { self.tree.try_borrow().map_or(Zone::Content, |tree| tree.zone(at)) }
}
