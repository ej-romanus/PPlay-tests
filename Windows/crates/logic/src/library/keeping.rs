//! Puts titles into the library and takes them out, and says so.

use crate::core::{Core, CoreCommand, Listed, PosterShape, Url, listed};
use crate::queue::FilmQueue;
use crate::shell::TitleRef;
use pplay_base::{Signal, TaskSlot, exec, shared, tr};
use pplay_draw::Rect;
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// What was just done with a title or several, such as putting them into the library, for as long as the note about it is there. Only the last
/// one counts.
#[derive(Clone, Default, PartialEq)]
pub struct KeptNote {
    now: Option<NoteNow>,
    count: usize,
}

#[derive(Clone, PartialEq)]
pub struct NoteNow {
    pub id: usize,
    pub titles: Arc<Vec<Listed>>,
    pub what: What,
    /// There is a way back.
    pub can_undo: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What { Kept, Removed, Forgotten, Unlisted, Queued, Unqueued, Watched, Unwatched, Hidden, Liked }

impl KeptNote {
    pub fn now(&self) -> Option<&NoteNow> { self.now.as_ref() }

    /// Gives its id, to end it with.
    pub fn say(&mut self, titles: Vec<Listed>, what: What, can_undo: bool) -> usize {
        self.count += 1;
        self.now = Some(NoteNow { id: self.count, titles: Arc::new(titles), what, can_undo });
        self.count
    }

    /// Its time is over. Another one may have taken its place.
    pub fn end(&mut self, id: usize) { if self.now.as_ref().is_some_and(|now| now.id == id) { self.now = None } }

    /// What takes it back in the library, or `None` where nothing was done to that, or not yet. The note goes with it, so that works only once.
    pub fn undo(&mut self) -> Option<CoreCommand> {
        let now = self.now.take()?;
        match now.what {
            What::Kept => Some(CoreCommand::RemoveManyFromLibrary { ids: now.titles.iter().map(|title| title.id.clone()).collect() }),
            What::Removed => Some(CoreCommand::KeepTitles { titles: now.titles.to_vec() }),
            What::Forgotten | What::Unlisted | What::Queued | What::Unqueued | What::Watched | What::Unwatched | What::Hidden | What::Liked => None,
        }
    }
}

impl What {
    pub const ALL: [What; 10] = [
        What::Kept, What::Removed, What::Forgotten, What::Unlisted, What::Queued, What::Unqueued, What::Watched, What::Unwatched, What::Hidden, What::Liked,
    ];

    /// - `count`: of the titles that it was done with.
    pub fn words(self, count: usize) -> String {
        match self {
            What::Kept => tr!("Added to your library"),
            What::Removed => if count == 1 { tr!("Removed from your library") } else { tr!("Removed %lld titles", count = count) },
            What::Forgotten => tr!("Starts from the beginning next time"),
            What::Unlisted => tr!("Removed from Continue watching"),
            What::Queued => if count == 1 { tr!("Added to your queue") } else { tr!("Added %lld films to your queue", count = count) },
            What::Unqueued => if count == 1 { tr!("Removed from your queue") } else { tr!("Removed %lld films from your queue", count = count) },
            What::Watched => if count == 1 { tr!("Marked as watched") } else { tr!("Marked %lld films as watched", count = count) },
            What::Unwatched => if count == 1 { tr!("Marked as not watched") } else { tr!("Marked %lld films as not watched", count = count) },
            What::Hidden => tr!("You won’t be suggested this again"),
            What::Liked => tr!("You’ll see more like this"),
        }
    }

    /// The name of its icon.
    pub fn icon(self) -> &'static str {
        match self {
            What::Kept => "saved",
            What::Removed => "library",
            What::Forgotten => "turn",
            What::Unlisted => "close",
            What::Queued | What::Unqueued => "rows",
            What::Watched => "check",
            What::Unwatched | What::Hidden => "eyeoff",
            What::Liked => "thumbup",
        }
    }
}

/// A poster on its way to the library in the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Flight {
    pub id: usize,
    pub title: TitleRef,
    /// What it comes out of, in the window.
    pub start: Rect,
    /// The library's button, in the window.
    pub end: Rect,
}

/// What the window tells `Keeping`.
#[derive(Clone)]
pub struct KeepingWindow {
    /// `Openings.isWanted`: things may fly.
    pub moves: Rc<dyn Fn() -> bool>,
    /// `Device.readsScreenAloud`
    pub is_heard: Rc<dyn Fn() -> bool>,
    /// Has the screen reader say something, before anything else.
    pub announce: Rc<dyn Fn(String)>,
    /// Where the bar has the library.
    pub library: Rc<dyn Fn() -> Option<Rect>>,
}

impl Default for KeepingWindow {
    fn default() -> KeepingWindow {
        KeepingWindow { moves: Rc::new(|| true), is_heard: Rc::new(|| false), announce: Rc::new(|_| {}), library: Rc::new(|| None) }
    }
}

/// Puts titles into the library and takes them out, wherever that is asked for. The poster then flies to the library in the bar, and
/// a note says what happened, with a way back. Other things that a menu does with a title say it here too.
#[derive(Default)]
pub struct Keeping {
    pub note: Signal<KeptNote>,
    pub flight: Signal<Option<Flight>>,
    /// The titles whose place is forgotten once the note is gone. The core can't bring a place back, so until then it is only out of sight.
    pub forgetting: Signal<Arc<FxHashSet<String>>>,
    /// Those of them that count as watched by then.
    pub marking: Signal<Arc<FxHashSet<String>>>,
    /// How many arrived. The library's icon jumps for each.
    pub arrivals: Signal<usize>,
    window: RefCell<KeepingWindow>,
    ending: TaskSlot,
    leaving: TaskSlot,
    flights: Cell<usize>,
    /// What the core does with `forgetting` once the note is gone.
    waiting: RefCell<Option<CoreCommand>>,
    /// Takes back what the note says, where the core has no command for that.
    back: RefCell<Option<Box<dyn FnOnce()>>>,
}

shared!(Keeping);

impl Keeping {
    fn new() -> Keeping { Keeping::default() }

    pub fn use_window(&self, window: KeepingWindow) { self.window.replace(window); }

    /// - `area`: the picture that it comes out of. Without one there is only the note.
    /// - `wait`: until a menu is out of the way.
    /// - `command`: does the same for the title that is open, of which the core knows more.
    pub fn keep(&'static self, title: Listed, area: Option<Rect>, wait: Duration, command: Option<CoreCommand>, core: &'static Core) {
        core.send(command.unwrap_or_else(|| CoreCommand::KeepTitle { title: title.clone() }));
        let flies = TitleRef {
            poster: title.poster.as_deref().and_then(|poster| Url::parse(poster).ok()), ..TitleRef::new(&title.r#type, &title.id, &title.name)
        };
        self.say(vec![title], What::Kept, true, core);
        self.fly(flies, area, wait);
    }

    pub fn remove(&'static self, title: Listed, command: Option<CoreCommand>, core: &'static Core) {
        core.send(command.unwrap_or_else(|| CoreCommand::RemoveFromLibrary { id: Some(title.id.clone()) }));
        self.say(vec![title], What::Removed, true, core);
    }

    /// Several at once.
    pub fn remove_many(&'static self, titles: Vec<Listed>, core: &'static Core) {
        core.send(CoreCommand::RemoveManyFromLibrary { ids: titles.iter().map(|title| title.id.clone()).collect() });
        self.say(titles, What::Removed, true, core);
    }

    /// Films only: a series is marked by its episodes. The core forgets the place in a film that is marked, so one that was begun waits until
    /// the note is gone.
    pub fn mark(&'static self, mut films: Vec<Listed>, watched: bool, core: &'static Core) {
        core.watched.peek_with(|done| films.retain(|film| done.contains(&film.id) != watched));
        if films.is_empty() { return }
        let (begun, others): (Vec<Listed>, Vec<Listed>) = core.seen.peek_with(|seen| films.iter().cloned()
            .partition(|film| watched && seen.contains(&film.id)));
        self.say(films, if watched { What::Watched } else { What::Unwatched }, true, core);
        if !others.is_empty() {
            core.send(CoreCommand::MarkFilms { titles: others.clone(), watched });
            self.back.replace(Some(Box::new(move || core.send(CoreCommand::MarkFilms { titles: others, watched: !watched }))));
        }
        if begun.is_empty() { return }
        let ids: Arc<FxHashSet<String>> = Arc::new(begun.iter().map(|film| film.id.clone()).collect());
        self.waiting.replace(Some(CoreCommand::MarkFilms { titles: begun, watched: true }));
        self.forgetting.set(ids.clone());
        self.marking.set(ids);
    }

    /// Puts films at the end of the queue. What is in there already stays where it is.
    pub fn queue(&'static self, films: Vec<TitleRef>, queue: &'static FilmQueue, core: &'static Core) {
        let new: Vec<TitleRef> = films.into_iter().filter(|film| !queue.holds(&film.id)).collect();
        if new.is_empty() { return }
        let titles = new.iter().map(|film| listed(film, PosterShape::default())).collect();
        let ids: FxHashSet<String> = new.iter().map(|film| film.id.clone()).collect();
        for film in new { queue.add(film) }
        self.say(titles, What::Queued, true, core);
        self.back.replace(Some(Box::new(move || queue.remove_all(&ids))));
    }

    /// Takes them out of the queue. The way back has them at their old places again.
    pub fn unqueue(&'static self, ids: &FxHashSet<String>, queue: &'static FilmQueue, core: &'static Core) {
        let gone: Vec<(usize, TitleRef)> = queue.films().iter().cloned().enumerate().filter(|(_, film)| ids.contains(&film.id)).collect();
        if gone.is_empty() { return }
        queue.remove_all(ids);
        self.say(gone.iter().map(|(_, film)| listed(film, PosterShape::default())).collect(), What::Unqueued, true, core);
        self.back.replace(Some(Box::new(move || for (place, film) in gone { queue.insert(film, place) })));
    }

    /// The viewer wants to begin again.
    pub fn forget(&'static self, title: Listed, core: &'static Core) { self.let_go(title, What::Forgotten, core) }

    /// The viewer doesn't want to go on. A title is in "Continue watching" for as long as it has a place.
    pub fn unlist(&'static self, title: Listed, core: &'static Core) { self.let_go(title, What::Unlisted, core) }

    fn let_go(&'static self, title: Listed, what: What, core: &'static Core) {
        let id = title.id.clone();
        self.say(vec![title], what, true, core);
        self.forgetting.set(Arc::new([id.clone()].into_iter().collect()));
        self.waiting.replace(Some(CoreCommand::ForgetProgress { id }));
    }

    /// Something else was done with it.
    /// - `undo`: takes that back. `None` where nothing can.
    pub fn tell(&'static self, title: Listed, what: What, core: &'static Core, undo: Option<Box<dyn FnOnce()>>) {
        self.say(vec![title], what, undo.is_some(), core);
        self.back.replace(undo);
    }

    /// Before anything is played, when the app is left, and when another note comes: what waits for its note to end is done now. There is no way
    /// back from that, so the note goes too.
    pub fn settle(&self, core: &Core) {
        let Some(command) = self.waiting.take() else { return };
        if self.note.peek_with(|note| note.now.is_some()) { self.note.update(|note| note.now = None) }
        self.forget_none();
        core.send(command);
    }

    fn forget_none(&self) {
        self.forgetting.set(Arc::default());
        self.marking.set(Arc::default());
    }

    pub fn undo(&self, core: &Core) {
        self.ending.cancel();
        self.leaving.cancel();
        self.flight.set(None);
        self.waiting.take();
        self.forget_none();
        if let Some(command) = self.note.update(KeptNote::undo) { core.send(command) }
        if let Some(back) = self.back.take() { back() }
    }

    pub fn arrived(&self, id: usize) {
        if !self.flight.peek_with(|flight| flight.as_ref().is_some_and(|flight| flight.id == id)) { return }
        self.flight.set(None);
        self.arrivals.update(|arrivals| *arrivals += 1);
    }

    fn say(&'static self, titles: Vec<Listed>, what: What, can_undo: bool, core: &'static Core) {
        self.settle(core);
        self.back.take();
        let words = what.words(titles.len());
        let id = self.note.update(|note| note.say(titles, what, can_undo));
        let (is_heard, announce) = { let window = self.window.borrow(); ((window.is_heard)(), window.announce.clone()) };
        self.ending.start(async move {
            // The screen reader first reads the button's new name, and would drop this.
            if is_heard {
                exec::millis(600).await;
                announce(words);
            }
            // Whoever hears it needs a while to get to its button.
            exec::seconds(if is_heard { 20.0 } else if can_undo { 6.0 } else { 4.0 }).await;
            self.note.update(|note| note.end(id));
            self.back.take();
            self.settle(core);
        });
    }

    fn fly(&'static self, title: TitleRef, area: Option<Rect>, wait: Duration) {
        self.leaving.cancel();
        self.flight.set(None);
        let Some(start) = area.filter(|_| (self.window.borrow().moves)()) else { return };
        self.leaving.start(async move {
            exec::sleep(wait).await;
            let library = self.window.borrow().library.clone();
            let Some(end) = library() else { return };
            self.flights.set(self.flights.get() + 1);
            self.flight.set(Some(Flight { id: self.flights.get(), title, start, end }));
        });
    }
}
