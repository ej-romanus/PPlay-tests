//! The film on screen, and the ways to it.

use super::{FilmAbout, FilmAhead, Showing, TitleRef};
use crate::core::Core;
use crate::library::Keeping;
use crate::player::touch::{Fingers, Loop};
use crate::player::{PlaybackSettings, PlayerItem, PlayerModel, Resume, SystemPlayback};
use crate::queue::FilmQueue;
use crate::title::SourceChoice;
use crate::torrents::TorrentFile;
use pplay_base::Signal;
use std::rc::Rc;

/// The film on screen. Only the start view shows it, over everything else, so a link from outside can replace what is playing.
pub struct Stage {
    pub showing: Signal<Option<Rc<Showing>>>,
    /// What the page below would play.
    pub ahead: Rc<FilmAhead>,
    /// What the viewer has lined up.
    pub waiting: &'static FilmQueue,
}

pplay_base::shared!(Stage);

/// How a title is to be played.
#[derive(Clone, Default)]
pub struct PlayWishes {
    /// What is known of the film besides its name: its picture, its number, its length.
    pub about: Option<FilmAbout>,
    /// Whatever place is kept in it.
    pub from_start: bool,
}

/// How a source that was chosen is to be played.
#[derive(Clone)]
pub struct ChoiceWishes {
    pub about: FilmAbout,
    /// The viewer picked it from the list, so the title stays with it.
    pub is_picked: bool,
    /// False for one that is the best anyway. Then the best leads the next time too, whichever that is.
    pub keeps: bool,
}

impl Stage {
    fn new() -> Stage { Stage::with(FilmAhead::new(), FilmQueue::shared()) }
    pub fn with(ahead: Rc<FilmAhead>, waiting: &'static FilmQueue) -> Stage { Stage { showing: Signal::new(None), ahead, waiting } }

    /// Closes what is open for something else, which takes the sound over.
    fn make_room(&self) {
        let is_open = self.showing.peek_with(Option::is_some);
        self.close();
        if is_open { SystemPlayback::expect_more() }
    }

    /// Nothing below the film can be seen.
    pub fn covers(&self) -> bool { self.showing.with(Option::is_some) }

    /// Plays a link that didn't come from an add-on.
    pub fn play_item(&self, mut item: PlayerItem, on_video: Rc<dyn Fn(&TorrentFile)>, on_progress: Rc<dyn Fn(f64, f64)>) {
        self.make_room();
        item.start = Resume::earlier(item.start, PlaybackSettings::goes_back());
        self.showing.put(Some(Showing::link(item, on_video, on_progress, self.waiting)));
    }

    /// Plays a film or episode from its download, or else from its best source as soon as the add-ons have one. For a series
    /// without a video, the episode that comes next.
    pub fn play(&self, title: &TitleRef, wishes: PlayWishes, core: &'static Core) {
        Keeping::shared().settle(core);
        let (head_start, ready) = (self.ahead.waited(title), self.ahead.take(title, None));
        self.make_room();
        let about = wishes.about.unwrap_or_else(|| FilmAbout {
            title: title.name.clone(), art: title.background.clone(), poster: title.poster.clone(), ..FilmAbout::default()
        });
        let showing = Showing::new(title.clone(), about, core, ready.as_ref().map(|ready| ready.wishes.clone()), self.waiting);
        if ready.is_none() && let Some(head_start) = head_start { showing.head_start.set(head_start) }
        self.showing.put(Some(showing.clone()));
        if wishes.from_start { showing.place.set(Some(0.0)) }
        match ready { Some(ready) => showing.start(&ready.choice.clone(), false, true, Some(ready.coming())), None => showing.ask() }
    }

    /// Plays this source, even if the film is on the device. The title is open already.
    pub fn play_choice(&self, choice: &SourceChoice, title: &TitleRef, wishes: ChoiceWishes, core: &'static Core) {
        Keeping::shared().settle(core);
        // Another source of what plays. The sleep timer, the queue and everything else that is set for this evening stay.
        if let Some(showing) = self.showing.peek()
            && showing.has_more() && showing.title.peek_with(|now| now.as_ref().is_some_and(|now| now.played_id() == title.played_id())) {
            self.ahead.close();
            return showing.change_to(choice, wishes.is_picked);
        }
        let ready = self.ahead.take(title, Some(choice));
        self.make_room();
        let showing = Showing::new(title.clone(), wishes.about, core, ready.as_ref().map(|ready| ready.wishes.clone()), self.waiting);
        self.showing.put(Some(showing.clone()));
        showing.start(choice, wishes.is_picked, wishes.keeps, ready.map(super::film_ahead::Ready::coming));
    }

    pub fn close(&self) {
        self.ahead.close();
        let Some(showing) = self.showing.peek() else { return };
        showing.end();
        self.showing.put(None);
    }
}

/// How the viewer watches, whatever plays. It goes along to the next film or episode, and to another source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    pub speed: f64,
    pub fills: bool,
    /// The picture was turned for someone who lies down.
    pub turns: i64,
    /// It starts over at its end. That goes to another source, but not to another film.
    pub repeats: bool,
    /// The part that repeats, or only its start. It goes to another source of the same film, too.
    pub part: Option<Loop>,
}

impl Default for Manner { fn default() -> Manner { Manner { speed: 1.0, fills: false, turns: 0, repeats: false, part: None } } }

impl Manner {
    pub fn of(model: &PlayerModel, fingers: &Fingers) -> Manner {
        Manner {
            speed: fingers.chosen_speed(), fills: model.choices.with(|choices| choices.fills), turns: model.turns.get(), repeats: model.repeats.get(),
            part: fingers.repeats.get(),
        }
    }

    pub fn apply(&self, model: &PlayerModel) {
        let (speed, fills) = model.choices.peek_with(|choices| (choices.speed, choices.fills));
        if speed != self.speed { model.set_speed(self.speed) }
        if fills != self.fills { model.set_fills(self.fills) }
        if model.turns.peek() != self.turns { model.turn_picture_to(self.turns) }
        if model.repeats.peek() != self.repeats { model.set_repeats(self.repeats) }
    }
}
