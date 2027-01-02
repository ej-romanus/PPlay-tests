//! What can be done with a title without opening its page: it comes up when a poster is clicked with the other button, or held.

use crate::prelude::*;
use pplay_base::spawn;
use pplay_logic::home::{EndlessRows, Opinions, Thumb, Unwanted};
use pplay_logic::library::{Keeping, What};
use pplay_logic::queue::FilmQueue;
use pplay_logic::title::{BegunTitle, MenuAct, TitleMenu};

/// What the menu of a title of "Continue watching" has besides a poster's.
#[derive(Clone)]
pub struct Begun {
    /// "Continue S1 E2", in the place of "Play", and the same in full words for the screen reader. `None` where it can't play.
    pub play: Option<(String, String, Act)>,
    /// `None` where there is no place in it.
    pub restart: Option<Act>,
    /// Takes it out of that row.
    pub unlist: Act,
}

#[derive(Clone, Default)]
pub struct MenuWishes {
    /// It stands in "Continue watching". The part of it that the screen reader reads needs `speaks_menu` too.
    pub begun: Option<Begun>,
    /// Takes the viewer's place in it away. `None` where there is none.
    pub forget: Option<Act>,
    /// Begins to pick several titles, with this one. `None` where that can't be done.
    pub select: Option<Act>,
    /// It stands in the library, which says more about each title itself.
    pub is_kept: bool,
}

pub trait HasTitleMenu {
    /// The menu of a poster.
    fn title_menu(self, poster: &Poster) -> El;
    fn title_menu_with(self, poster: &Poster, wishes: MenuWishes) -> El;
    /// The first lines of that menu, on what the screen reader reads of a card of "Continue watching".
    fn speaks_menu(self, poster: &Poster, begun: Begun) -> El;
}

impl<T: Into<El>> HasTitleMenu for T {
    #[track_caller]
    fn title_menu(self, poster: &Poster) -> El { self.title_menu_with(poster, MenuWishes::default()) }

    #[track_caller]
    fn title_menu_with(self, poster: &Poster, wishes: MenuWishes) -> El {
        let (card, poster) = (self.into(), Rc::new(poster.clone()));
        part(move |cx| {
            // Of the poster's picture.
            let place = (*cx.keep(CardPlace::default)).clone();
            let card = card.clone().env(&MENU_PLACE, Some(place.clone()));
            let card = if wishes.begun.is_none() && reads_aloud() { spoken(card, &poster, None, wishes.is_kept) } else { card };
            let (poster, wishes) = (poster.clone(), wishes.clone());
            // What the menu says is only worked out once it opens.
            card.context_menu(move || items(&poster, &wishes, &place))
        })
    }

    #[track_caller]
    fn speaks_menu(self, poster: &Poster, begun: Begun) -> El {
        let (card, poster) = (self.into(), Rc::new(poster.clone()));
        // The few that were begun always have them, as the arrow on their picture isn't there for a screen reader.
        part(move |_| spoken(card.clone(), &poster, Some(&begun), false))
    }
}

fn reads_aloud() -> bool { MainWindow::shared().system().reads_aloud }

fn known(begun: &Begun) -> BegunTitle { BegunTitle { play: begun.play.as_ref().map(|(name, spoken, _)| (name.clone(), spoken.clone())), has_restart: begun.restart.is_some() } }

/// An add-on has sources, or the title is on the device.
pub fn can_play(title: &TitleRef) -> bool { Core::shared().gives_sources() || downloaded(title) }

/// It is on the device.
pub fn downloaded(title: &TitleRef) -> bool { pplay_logic::downloads::Downloads::shared().finished(title).is_some() }

fn facts<'a>(title: &TitleRef, begun: Option<&'a BegunTitle>, wishes: &MenuWishes) -> TitleMenu<'a> {
    let (core, id) = (Core::shared(), &title.id);
    TitleMenu {
        begun, can_play: can_play(title), gives_sources: core.gives_sources(), is_queued: FilmQueue::shared().holds(id),
        is_saved: core.saved.with(|saved| saved.contains(id)), is_watched: core.watched.with(|watched| watched.contains(id)), is_seen: core.seen.with(|seen| seen.contains(id)),
        is_unwanted: Unwanted::shared().has(id), thumb: Opinions::shared().of(id), can_forget: wishes.forget.is_some(), can_select: wishes.select.is_some(),
    }
}

fn items(poster: &Rc<Poster>, wishes: &MenuWishes, place: &CardPlace) -> Vec<MenuItem> {
    let (title, begun) = (TitleRef::from(&**poster), wishes.begun.as_ref().map(known));
    facts(&title, begun.as_ref(), wishes).lines(&title).into_iter().map(|line| {
        let (poster, wishes, place, act) = (poster.clone(), wishes.clone(), place.clone(), line.act);
        let item = MenuItem::new(line.name, move || run(act, &poster, &wishes, Some(&place))).icon(icon(icon_of(line.icon), 18.0));
        if act == MenuAct::Unlist { item.destructive() } else { item }
    }).collect()
}

/// For whoever can't click a poster with the other button: the screen reader has the first lines right on it.
fn spoken(card: El, poster: &Rc<Poster>, begun: Option<&Begun>, is_kept: bool) -> El {
    let (title, words) = (TitleRef::from(&**poster), begun.map(known));
    let wishes = MenuWishes { begun: begun.cloned(), is_kept, ..MenuWishes::default() };
    let menu = facts(&title, words.as_ref(), &wishes);
    let actions = menu.spoken_lines(&title, is_kept).into_iter().map(|(name, act)| {
        let (poster, wishes) = (poster.clone(), wishes.clone());
        (Rc::from(name), Rc::new(move || run(act, &poster, &wishes, None)) as Act)
    }).collect();
    let place = menu.spoken_place();
    card.says(Says { value: (!is_kept && !place.is_empty()).then(|| place.into()), actions, ..Says::default() })
}

/// - `place`: of the picture that it flies out of, where there is one.
fn run(act: MenuAct, poster: &Poster, wishes: &MenuWishes, place: Option<&CardPlace>) {
    let (core, keeping, title) = (Core::shared(), Keeping::shared(), TitleRef::from(poster));
    let kept = listed(&title, poster.shape);
    match act {
        MenuAct::Play => match wishes.begun.as_ref().and_then(|begun| begun.play.as_ref()) {
            Some((.., play)) => play(),
            None => Stage::shared().play(&title, PlayWishes::default(), Core::shared()),
        },
        MenuAct::Restart => if let Some(restart) = wishes.begun.as_ref().and_then(|begun| begun.restart.as_ref()) { restart() },
        MenuAct::Queue => keeping.queue(vec![title], FilmQueue::shared(), core),
        MenuAct::Unqueue => keeping.unqueue(&[title.id].into_iter().collect(), FilmQueue::shared(), core),
        MenuAct::Unlist => if let Some(begun) = &wishes.begun { (begun.unlist)() },
        // The menu goes back into the poster first.
        MenuAct::Keep => keeping.keep(kept, place.and_then(CardPlace::area), Duration::from_millis(if place.is_some() { 260 } else { 0 }), None, core),
        MenuAct::Remove => keeping.remove(kept, None, core),
        MenuAct::Mark(watched) => keeping.mark(vec![kept], watched, core),
        MenuAct::Say(thumb) => say(thumb, poster, kept),
        MenuAct::Hide => hide(poster, kept),
        MenuAct::Suggest => Unwanted::shared().remove(&poster.id),
        MenuAct::Forget => if let Some(forget) = &wishes.forget { forget() },
        MenuAct::Share => if let Some(page) = title.page() { share(&page, &poster.name) },
        MenuAct::Select => if let Some(select) = &wishes.select { select() },
    }
}

// What a poster's menu does at once. A note says that it happened, because nothing on a poster shows it, and has the way back. On the title's page the
// button itself shows it.

fn leaving() -> Option<Animation> { Motion::page(!Openings::is_wanted()) }

fn hide(poster: &Poster, kept: Listed) {
    let (opinions, core) = (Opinions::shared(), Core::shared());
    let (before, poster) = (opinions.of(&poster.id), poster.clone());
    with_animation(leaving(), || opinions.say(Some(Thumb::Not), &poster));
    EndlessRows::forget_everywhere(&poster.id);
    Keeping::shared().tell(kept, What::Hidden, core, Some(Box::new(move || {
        with_animation(leaving(), || opinions.say(before, &poster));
        // What they loved has a row of its own on Home.
        if before == Some(Thumb::Love) { spawn(async move { opinions.answer(before, &poster, core).await; }); }
    })));
}

/// - `thumb`: `None` takes it back, which the filled one in the menu has already said.
fn say(thumb: Option<Thumb>, poster: &Poster, kept: Listed) {
    let (opinions, core) = (Opinions::shared(), Core::shared());
    let (before, now, poster) = (opinions.of(&poster.id), poster.clone(), poster.clone());
    spawn(async move { opinions.answer(thumb, &now, core).await; });
    if thumb.is_none() { return }
    Keeping::shared().tell(kept, What::Liked, core, Some(Box::new(move || { spawn(async move { opinions.answer(before, &poster, core).await; }); })));
}
