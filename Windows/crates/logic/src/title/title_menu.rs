//! What can be done with a title without opening its page.

use crate::core::{Core, Listed, Poster};
use crate::home::{EndlessRows, Opinions, Thumb};
use crate::library::{Keeping, What};
use crate::queue::FilmQueue;
use crate::shell::TitleRef;
use pplay_base::exec::spawn;
use pplay_base::signal::untracked;
use pplay_base::tr;

/// What the menu of a title of "Continue watching" has besides a poster's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BegunTitle {
    /// "Continue S1 E2", in the place of "Play", and the same in full words for the screen reader. `None` where it can't play.
    pub play: Option<(String, String)>,
    /// There is a place in it.
    pub has_restart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAct {
    /// What `BegunTitle` names, or the title.
    Play,
    Restart,
    Queue,
    Unqueue,
    /// Takes it out of "Continue watching".
    Unlist,
    Keep,
    Remove,
    Mark(bool),
    /// `None` takes it back, which the filled one in the menu has already said.
    Say(Option<Thumb>),
    /// It isn't suggested any more.
    Hide,
    Suggest,
    /// Takes the viewer's place in it away.
    Forget,
    Share,
    /// Begins to pick several titles, with this one.
    Select,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuLine {
    pub name: String,
    /// The name of its picture among the icons.
    pub icon: &'static str,
    pub act: MenuAct,
    pub is_on: bool,
}

/// What the menu of a poster says about it. Only worked out once the menu opens.
#[derive(Clone, Copy, Default)]
pub struct TitleMenu<'a> {
    /// It stands in "Continue watching".
    pub begun: Option<&'a BegunTitle>,
    /// An add-on has sources, or the title is on the device.
    pub can_play: bool,
    pub gives_sources: bool,
    pub is_queued: bool,
    pub is_saved: bool,
    pub is_watched: bool,
    /// The viewer has begun it.
    pub is_seen: bool,
    /// It isn't suggested any more.
    pub is_unwanted: bool,
    pub thumb: Option<Thumb>,
    pub can_forget: bool,
    pub can_select: bool,
}

impl TitleMenu<'_> {
    pub fn lines(&self, title: &TitleRef) -> Vec<MenuLine> {
        let mut lines = vec![];
        let mut add = |name: String, icon: &'static str, act: MenuAct, is_on: bool| lines.push(MenuLine { name, icon, act, is_on });
        let is_film = title.r#type == "movie";
        if let Some(begun) = self.begun {
            if let Some((name, _)) = &begun.play { add(name.clone(), "play", MenuAct::Play, false) }
            if begun.has_restart { add(tr!("Play from the start"), "refresh", MenuAct::Restart, false) }
        } else if self.can_play { add(tr!("Play"), "play", MenuAct::Play, false) }
        if self.gives_sources && FilmQueue::takes(&title.r#type) {
            if self.is_queued { add(tr!("Remove from queue"), "close", MenuAct::Unqueue, false) }
                else { add(tr!("Add to queue"), "rows", MenuAct::Queue, false) }
        }
        // Before the library's, which somebody who only wants this would take otherwise.
        if self.begun.is_some() { add(tr!("Remove from Continue watching"), "close", MenuAct::Unlist, false) }
        if self.is_saved { add(tr!("Remove from library"), if self.begun.is_none() { "close" } else { "library" }, MenuAct::Remove, false) }
        else { add(tr!("Add to library"), "plus", MenuAct::Keep, false) }
        // A series is marked on its page, by its episodes.
        if is_film {
            let (name, icon) = TitleMenu::mark(self.is_watched);
            add(name, icon, MenuAct::Mark(!self.is_watched), false);
        }
        // Of one that they aren't interested in, the line below takes that back.
        if (is_film || title.is_series()) && !self.is_unwanted {
            // The filled one takes it back.
            for (thumb, name, icon, on) in [(Thumb::Like, tr!("I like this"), "thumbup", "thumbupon"),
                (Thumb::Love, tr!("Love this"), "thumbsup", "thumbsupon")] {
                let is_on = self.thumb == Some(thumb);
                add(name, if is_on { on } else { icon }, MenuAct::Say((!is_on).then_some(thumb)), is_on);
            }
        }
        // What the viewer kept or has begun isn't a suggestion.
        if self.is_unwanted { add(tr!("Suggest it again"), "turn", MenuAct::Suggest, false) }
        else if !self.is_saved && !self.is_seen { add(tr!("Not interested"), "eyeoff", MenuAct::Hide, false) }
        if self.can_forget { add(tr!("Start from the beginning next time"), "turn", MenuAct::Forget, false) }
        if title.page().is_some() { add(tr!("Share"), "link", MenuAct::Share, false) }
        if self.can_select { add(tr!("Select"), "check", MenuAct::Select, false) }
        lines
    }

    /// Marks it as watched, or takes that back: the words and the name of the picture.
    pub fn mark(is_watched: bool) -> (String, &'static str) {
        if is_watched { (tr!("Mark as not watched"), "eyeoff") } else { (tr!("Mark as watched"), "eye") }
    }

    /// They aren't interested in it. A note says that it happened, because nothing on a poster shows it, and has the way back.
    pub fn hide(poster: &Poster, listed: Listed, core: &'static Core) {
        let (opinions, poster) = (Opinions::shared(), poster.clone());
        let before = untracked(|| opinions.of(&poster.id));
        opinions.say(Some(Thumb::Not), &poster);
        EndlessRows::forget_everywhere(&poster.id);
        Keeping::shared().tell(listed, What::Hidden, core, Some(Box::new(move || {
            opinions.say(before, &poster);
            // What they loved has a row of its own on Home.
            if before == Some(Thumb::Love) { spawn(async move { opinions.answer(before, &poster, core).await; }); }
        })));
    }

    /// - `thumb`: `None` takes it back, which the filled one in the menu has already said.
    pub fn say(thumb: Option<Thumb>, poster: &Poster, listed: Listed, core: &'static Core) {
        let (opinions, poster) = (Opinions::shared(), poster.clone());
        let before = untracked(|| opinions.of(&poster.id));
        let answer = move |thumb: Option<Thumb>, poster: Poster| { spawn(async move { opinions.answer(thumb, &poster, core).await; }); };
        answer(thumb, poster.clone());
        if thumb.is_none() { return }
        Keeping::shared().tell(listed, What::Liked, core, Some(Box::new(move || answer(before, poster))));
    }

    /// The first lines of the menu, for whoever can't hold a poster.
    /// - `is_kept`: the library says more about each title itself, and removes it.
    pub fn spoken_lines(&self, title: &TitleRef, is_kept: bool) -> Vec<(String, MenuAct)> {
        let mut lines = vec![];
        if let Some(begun) = self.begun {
            if let Some((_, spoken)) = &begun.play { lines.push((spoken.clone(), MenuAct::Play)) }
            if begun.has_restart { lines.push((tr!("Play from the start"), MenuAct::Restart)) }
            lines.push((tr!("Remove from Continue watching"), MenuAct::Unlist));
        } else if self.can_play { lines.push((tr!("Play"), MenuAct::Play)) }
        if !is_kept { lines.push(if self.is_saved { (tr!("Remove from library"), MenuAct::Remove) } else { (tr!("Add to library"), MenuAct::Keep) }) }
        if title.r#type == "movie" { lines.push((TitleMenu::mark(self.is_watched).0, MenuAct::Mark(!self.is_watched))) }
        lines
    }

    /// What the screen reader says of a poster besides its name.
    pub fn spoken_place(&self) -> String {
        let words = [self.is_watched.then(|| tr!("Watched"; "single")), self.is_saved.then(|| tr!("In your library"))];
        words.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}
