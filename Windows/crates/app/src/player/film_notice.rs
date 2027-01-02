//! What went wrong with a film, in place of its picture, and the buttons that help.

use pplay_logic::player::controls::PlayerWords;
use pplay_logic::player::{PlaybackFailure, PlayerModel};

use crate::player::{FILM_MUTED, FilmBackdrop};
use crate::prelude::*;

/// - `buttons`: beside each other, or below where there isn't room.
#[track_caller]
pub fn film_notice(about: &FilmAbout, title: String, words: String, on_close: Act, buttons: Vec<El>) -> El {
    let content = vstack(14.0, els![
        text(title).lettering(26.0, Bold).says(Says { role: Some(Role::Heading), ..Says::default() }),
        text(words).lettering(16.0, Regular).line_spacing(2.4).fg(FILM_MUTED).max_width(420.0),
        fits(Some(Axis::Across), els![hstack(10.0, buttons.clone()), vstack(10.0, buttons)]).pad_top(10.0),
    ]);
    FilmBackdrop { about: about.clone(), on_close, content }.el()
}

/// The one button that helps, and those beside it.
pub fn notice_main(words: String, act: impl Fn() + 'static) -> El { ThemeButton::new(ButtonLook::HeroMain).padding(22.0).button(act, text(words)) }
pub fn notice_other(words: String, act: impl Fn() + 'static) -> El { ThemeButton::new(ButtonLook::Film).button(act, text(words)) }

/// The film can't be played, or no longer.
pub struct FilmFailure {
    pub model: Rc<PlayerModel>,
    pub about: FilmAbout,
    pub reason: String,
    /// It had played before.
    pub has_shown: bool,
    pub on_other_source: Option<Act>,
    pub on_close: Act,
}

impl View for FilmFailure {
    fn body(&self, _: &mut Cx) -> El {
        let (model, is_offline) = (self.model.clone(), self.reason == PlaybackFailure::offline());
        // Another one wouldn't come in either.
        let waits = model.waits_for_internet() || is_offline;
        let other = self.on_other_source.clone().filter(|_| !waits);
        let has_more = other.is_some();
        let title = if is_offline { tr!("You’re offline") } else if waits { tr!("Nothing is coming in") } else { PlayerWords::failure(self.has_shown, has_more) };
        let (again, anyway, on_close) = (model.clone(), model.clone(), self.on_close.clone());
        film_notice(&self.about, title, PlayerWords::failure_at(&self.reason, model.time.get(), has_more), self.on_close.clone(), els![
            other.map(|other| notice_main(tr!("Try another source"), move || other())),
            if has_more { notice_other(tr!("Try again"), move || again.retry()) } else { ThemeButton::new(ButtonLook::HeroMain).button(move || again.retry(), text(tr!("Try again"))) },
            model.server_is_unknown.get().then(|| notice_other(tr!("Play anyway"), move || anyway.play_from_unknown_server())),
            notice_other(tr!("Close"), move || on_close()),
        ])
    }
}
