//! Over everything else while a film is on screen, from the search for a source until it is closed.

use pplay_logic::shell::{Showing, Step};
use pplay_logic::title::{SourceChooser, SourceWords};
use pplay_logic::downloads::{Download, Downloads};

use crate::player::{OpeningView, PlayerView, film_notice, notice_main, notice_other};
use crate::prelude::*;
use crate::shell::Measured;

/// The stage's film over the pages, or nothing.
#[track_caller]
pub fn film_cover() -> El {
    part(|_| {
        let Some(showing) = Stage::shared().showing.get() else { return empty() };
        let tint = showing.about.with(|about| Pictures::shared().known_tint(about.poster.as_ref()));
        let id = showing.id;
        // What is below isn't laid out anew while it is covered, so the window is read again here.
        FilmCover { showing }.el().themed(tint).env(&IS_UNDER_FILM, false).measured(false).id(id)
    })
}

struct FilmCover { showing: Rc<Showing> }

impl View for FilmCover {
    fn body(&self, _: &mut Cx) -> El {
        let (showing, core) = (self.showing.clone(), Core::shared());
        let is_offline = core.is_offline.get();
        // Whoever waited for the connection doesn't have to press anything.
        self.content().env(&IS_OFFLINE, is_offline).barrier().on_change(is_offline, move |_, is_offline| if !is_offline && matches!(showing.step.peek(), Step::Nothing { .. }) { showing.ask_again() })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.showing, &other.showing) }
}

fn close() -> Act { Rc::new(|| Stage::shared().close()) }

impl FilmCover {
    fn content(&self) -> El {
        let (showing, core) = (self.showing.clone(), Core::shared());
        let (about, again) = (showing.about.get(), { let showing = showing.clone(); move || showing.ask_again() });
        match showing.step.get() {
            Step::Asking => self.asking(about),
            // Trying again would never help.
            Step::Nothing { tried: 0 } if !core.gives_sources() && !core.is_offline.get() => {
                film_notice(&about, tr!("No add-on has sources yet"), tr!("PPlay plays what your add-ons find. Add one, then try again."), close(), els![
                    notice_main(tr!("Find an add-on"), || { Stage::shared().close(); Places::shared().find_addons() }),
                    notice_other(tr!("Close"), || Stage::shared().close()),
                ]).id("none")
            }
            Step::Nothing { .. } if core.is_offline.get() => {
                let has_downloads = Downloads::shared().items().iter().any(Download::is_playable);
                let words = if has_downloads { tr!("Connect to the internet, then try again. What you downloaded plays without it.") } else { tr!("Connect to the internet, then try again.") };
                film_notice(&about, tr!("You’re offline"), words, close(), els![
                    notice_main(tr!("Try again"), again),
                    has_downloads.then(|| notice_other(tr!("Downloads"), || { Stage::shared().close(); Places::shared().open(SettingsStep::Downloads) })),
                    notice_other(tr!("Close"), || Stage::shared().close()),
                ]).id("offline")
            }
            Step::Nothing { tried } => film_notice(&about, if tried > 0 { tr!("None of the sources worked") } else { tr!("No source found") }, reason(tried), close(), els![
                notice_main(tr!("Try again"), again),
                notice_other(tr!("Close"), || Stage::shared().close()),
            ]).id("nothing"),
            Step::Playing(play) => {
                let id = play.id;
                PlayerView::new(play, Some(showing.clone())).el().id(("film", id)).background(EpisodesReader { showing })
            }
        }
    }

    fn asking(&self, about: FilmAbout) -> El {
        let (showing, core) = (self.showing.clone(), Core::shared());
        let looks = |showing: &Rc<Showing>| { let showing = showing.clone(); move || showing.look() };
        let (title, sources, state, wait) = (looks(&showing), looks(&showing), looks(&showing), showing.clone());
        let (now_title, now_sources) = (core.title.get(), core.sources.get());
        OpeningView { about, note: self.note(), is_quiet: false, on_close: close(), ways: vec![] }.el().id("asking")
            .on_change(now_title, move |_, _| title())
            .on_change(now_sources, move |_, _| sources())
            .on_change(core.account.with(|account| account.state.clone()), move |_, _| state())
            .task(move || {
                let showing = wait.clone();
                async move {
                    // Until the commands before this have run, the core can still have another title open.
                    core.save(Duration::ZERO).await;
                    showing.look();
                    let now = pplay_base::clock::now();
                    let began = now.checked_sub(showing.take_head_start()).unwrap_or(now);
                    for (at, wait) in Showing::WAITS.into_iter().enumerate() {
                        pplay_base::exec::sleep_until(began + wait).await;
                        showing.has_waited(at + 1);
                    }
                }
            })
    }

    /// Whoever waits hears for whom.
    fn note(&self) -> String {
        let (showing, core) = (&self.showing, Core::shared());
        let video = showing.title.with(|title| title.as_ref().and_then(|title| title.video.clone()));
        let names: Vec<String> = if showing.waited.get() == 0 { vec![] } else {
            core.sources.with(|sources| {
                sources.as_ref().filter(|sources| Some(&sources.video) == video.as_ref()).map(|sources| SourceChooser::still_asking(sources).into_iter().map(str::to_owned).collect())
            }).unwrap_or_default()
        };
        if names.is_empty() { return showing.change.get().map_or_else(|| tr!("Asking your add-ons"), |change| change.asking()) }
        tr!("Still asking %@.", SourceWords::names(&names.iter().map(String::as_str).collect::<Vec<_>>()))
    }
}

fn reason(tried: usize) -> String {
    match tried {
        0 => tr!("None of your add-ons has this right now. New and rare titles can take a while to turn up."),
        1 => tr!("The only one your add-ons gave didn’t play. They may have others later."),
        _ => tr!("PPlay tried all %lld that your add-ons gave. They may have others later.", count = tried),
    }
}

/// Follows the core for the player, which isn't built again for that. It shows nothing.
struct EpisodesReader { showing: Rc<Showing> }

impl View for EpisodesReader {
    fn body(&self, _: &mut Cx) -> El {
        let core = Core::shared();
        let showing = || self.showing.clone();
        let (learns, sequel, spare, next, subtitles, known) = (showing(), showing(), showing(), showing(), showing(), showing());
        color(Color::CLEAR).allows_hit_testing(false).accessibility_hidden(true)
            .on_change(core.title.get(), move |_, _| learns.learn())
            // It can have come in while the episode was still being opened.
            .on_change_initial(core.following.get(), move |_, _| sequel.learn_sequel())
            .task_id(core.sources.get(), move || spare.clone().look_for_spare())
            // Its films can be moved, and new ones come in, while one plays.
            .on_change_initial(self.showing.waiting.films(), move |_, _| next.find_next())
            .on_change_initial(core.playback.get(), move |_, _| subtitles.learn_subtitles())
            .on_change_initial(self.showing.title.with(|title| title.as_ref().and_then(|title| title.video.clone())), move |_, _| known.get_to_know())
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.showing, &other.showing) }
}
