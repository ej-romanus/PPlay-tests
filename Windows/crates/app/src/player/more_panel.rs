//! What is needed less often: for this film, and while it plays.

use pplay_logic::player::controls::{PlayerLayout, PlayerPanel};
use pplay_logic::player::{PlayerButton, PlayerButtons, SmallWindow};
use rustc_hash::FxHashSet;

use crate::player::{KEPT_BUTTONS, PanelShell, PlayerState, SHOWS_STATISTICS, act_line, panel_head, panel_parts};
use crate::prelude::*;

pub struct MorePanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

/// What of it there is for this film.
struct Parts<'a> {
    state: &'a Rc<PlayerState>,
    /// Those that the viewer sees on the player already, and those that this film has a use for.
    buttons: Vec<PlayerButton>,
    possible: FxHashSet<PlayerButton>,
    is_episode: bool,
}

impl Parts<'_> {
    fn line(&self, button: PlayerButton, words: String, value: impl Into<Rc<str>>) -> Option<El> {
        let state = self.state.clone();
        self.possible.contains(&button).then(|| act_line(words, icon_of(button.icon()), value, move || match PlayerPanel::of(button) { Some(panel) => state.open_panel(panel), None => state.act(button) }).id(button.raw()))
    }
    /// The same, unless the viewer sees it on the player already.
    fn unseen(&self, button: PlayerButton, words: String, value: impl Into<Rc<str>>) -> Option<El> { if self.buttons.contains(&button) { None } else { self.line(button, words, value) } }

    fn film(&self, is_under_way: bool) -> El {
        let (state, starts, videos, queue) = (self.state, self.state.clone(), self.state.clone(), self.state.clone());
        vstack(0.0, els![
            panel_head(if self.is_episode { tr!("This episode"; "heading") } else { tr!("This film"; "heading") }),
            is_under_way.then(|| act_line(tr!("Play from the start"), Icon::Refresh, "", move || starts.plays_from_start())),
            self.line(PlayerButton::Sources, tr!("Other sources"), state.showing.as_ref().and_then(|showing| showing.source_count()).map(|count| count.to_string()).unwrap_or_default()),
            state.download().map(|(name, act)| { let state = state.clone(); act_line(name, Icon::Drop, "", move || { act(); state.touch() }) }),
            (state.model.videos.with(Vec::len) > 1).then(|| act_line(tr!("Choose another video"), Icon::List, "", move || { videos.close_panel(); videos.model.chooses_video.set(true) })),
            self.unseen(PlayerButton::Next, state.showing.as_ref().map_or_else(|| PlayerButton::Next.name(), |showing| showing.next_name()), ""),
            state.showing.as_ref().map(|showing| {
                let count = showing.waiting.films().len();
                act_line(if self.is_episode { tr!("Up next and queue") } else { tr!("Queue") }, Icon::Rows, if count > 0 { count.to_string() } else { String::new() }, move || queue.open_panel(PlayerPanel::UpNext))
            }),
        ]).align(H::Leading)
    }

    /// Without what the viewer sees on the player already.
    fn while_watching(&self) -> El {
        let (state, model, buttons, statistics) = (self.state, &self.state.model, self.state.clone(), self.state.clone());
        // Those at the top of the player.
        let at_the_top = PlayerButtons::new(&KEPT_BUTTONS.get());
        let is_at_the_top = |button: PlayerButton| at_the_top.shown().contains(&button);
        let on = |is_on: bool| if is_on { tr!("On") } else { tr!("Off") };
        vstack(0.0, els![
            panel_head(tr!("While you watch")),
            [PlayerButton::Speed, PlayerButton::Tracks, PlayerButton::Episodes].into_iter().filter_map(|button| self.unseen(button, button.name(), "")).collect::<Vec<El>>(),
            // Always, because it is looked for here too.
            self.line(PlayerButton::Picture, tr!("Picture"), model.picture_words()),
            self.unseen(PlayerButton::Chapters, tr!("Chapters"), model.chapters.with(Vec::len).to_string()),
            self.unseen(PlayerButton::Moment, tr!("Repeat, or save a frame"), if model.repeats.get() { tr!("Repeats") } else { String::new() }),
            self.unseen(PlayerButton::Sleep, tr!("Sleep timer"), state.companion.sleep.words()),
            // Where the film is seen, and how it stands there.
            (!is_at_the_top(PlayerButton::Window)).then(|| self.line(PlayerButton::Window, PlayerButton::Window.name(), if model.small_window.get() == SmallWindow::Open { tr!("On") } else { String::new() })),
            // The window has a button for the whole screen, so this isn't among the player's own.
            self.line(PlayerButton::Fill, tr!("Fill the screen"), on(model.choices.with(|choices| choices.fills))),
            (!is_at_the_top(PlayerButton::Turn)).then(|| self.line(PlayerButton::Turn, tr!("Turn the picture"), "")),
            act_line(tr!("Choose the buttons"), Icon::Grip, "", move || buttons.open_panel(PlayerPanel::Buttons)),
            act_line(tr!("Statistics"), Icon::Stats, on(SHOWS_STATISTICS.get()), move || { SHOWS_STATISTICS.toggle(); statistics.close_panel() }),
        ]).align(H::Leading)
    }
}

impl View for MorePanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, layout) = (&self.state, self.layout);
        // Looked up once, or the list would be made anew several times a second.
        let is_under_way = *cx.keep(|| state.model.duration.peek() > 0.0 && state.model.time.peek() > 60.0);
        let is_episode = state.showing.as_ref().is_some_and(|showing| showing.title.with(|title| title.as_ref().is_some_and(TitleRef::is_series)));
        let parts = Parts { state, buttons: state.row(&layout), possible: state.possible(), is_episode };
        // A link has no lines of its own, and nothing stands in for them.
        let has_film_lines = is_under_way || state.showing.is_some() || state.model.videos.with(Vec::len) > 1;
        let (film, watching) = (has_film_lines.then(|| parts.film(is_under_way)), parts.while_watching());
        PanelShell::new(tr!("More"), state, layout).el(els![match film {
            Some(film) => panel_parts(layout, 52.0, els![film], els![watching]),
            None => watching,
        }])
    }
}

/// Which buttons stand on the player.
pub struct ButtonsPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for ButtonsPanel {
    fn body(&self, _: &mut Cx) -> El {
        let mut first = els![panel_head(tr!("Below the timeline"))];
        first.extend(button_switches(PlayerButton::row().filter(|button| PlayerButton::all().any(|one| one == *button)), false));
        let mut second = els![panel_head(tr!("At the top"))];
        second.extend(button_switches(PlayerButton::TOP.into_iter().filter(|button| PlayerButton::all().any(|one| one == *button)), false));
        PanelShell::new(tr!("Buttons"), &self.state, self.layout).note(Some(tr!("Whatever isn’t here is in More."))).el(els![panel_parts(self.layout, 44.0, first, second)])
    }
}

/// The switches, for the player and for Settings.
pub fn button_switches(buttons: impl Iterator<Item = PlayerButton>, is_in_card: bool) -> Vec<El> {
    buttons.enumerate().map(|(place, button)| {
        let set = move |on: bool| { let mut buttons = PlayerButtons::new(&KEPT_BUTTONS.peek()); buttons.set(button, on); KEPT_BUTTONS.set(buttons.kept()) };
        let bind = Bind::new(move || PlayerButtons::new(&KEPT_BUTTONS.get()).shown().contains(&button), set);
        group(els![(is_in_card && place > 0).then(rule), if is_in_card { switch_line(bind, text(button.name())) } else { switch_line_in(bind, 0.0, 44.0, text(button.name())) }]).id(button.raw())
    }).collect()
}
