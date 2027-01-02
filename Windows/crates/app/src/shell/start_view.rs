//! The window: the places with their bar, and what lies over all of them.

use crate::addons::AddAddonSheet;
use crate::calendar::asks_what_is_coming;
use crate::desktop::place_commands;
use crate::prelude::*;
use crate::shell::{PlaysLinks, film_cover, item_for, looks_elsewhere, places_view, play_file};
use crate::title::AsksAboutDownloads;
use pplay_logic::downloads::DownloadGetter;
use pplay_logic::home::HomeShelf;
use pplay_logic::letterboxd::Letterboxd;

pub struct StartView;

impl View for StartView {
    fn body(&self, cx: &mut Cx) -> El {
        let (places, core, stage) = (Places::shared(), Core::shared(), Stage::shared());
        let told = cx.state(|| None::<CoreNotice>);
        let answered_luggage = cx.state(|| false);
        let page = part(move |_| {
            let covers = stage.covers();
            let is_free = !covers && !places.adds_addon.get();
            let next_notice = if is_free {
                core.notices.with(|all| all.iter().find(|one| matches!(one.kind, NoticeKind::AddonNotChanged | NoticeKind::AddonsNotSent | NoticeKind::NotStored | NoticeKind::Other)).cloned())
            } else { None };
            let is_signed_out = core.notice(NoticeKind::SignedOut).is_some();
            let has_luggage = core.account.with(|account| account.luggage.is_some());
            let luggage_words = core.account.with(|account| account.luggage.as_ref().map(|luggage| {
                let parts: Vec<String> = [
                    (luggage.addons > 0).then(|| tr!("%lld add-ons", count = luggage.addons)),
                    (luggage.titles > 0).then(|| tr!("%lld titles", count = luggage.titles)),
                ].into_iter().flatten().collect();
                Words::list(&parts)
            }));
            let notice_open = Bind::new(move || told.with(Option::is_some) && !Stage::shared().covers() && !Places::shared().adds_addon.get(), move |on| {
                if !on {
                    if let Some(one) = told.peek() {
                        if Core::shared().notice(one.kind).as_ref() == Some(&one) { Core::shared().drop_notice(one.kind) }
                        told.set(None);
                    }
                }
            });
            let signed_out_open = Bind::new(move || is_free && told.with(Option::is_none) && is_signed_out, move |on| if !on { Core::shared().drop_notice(NoticeKind::SignedOut) });
            let luggage_open = Bind::new(move || is_free && told.with(Option::is_none) && !is_signed_out && !answered_luggage.get() && has_luggage, move |_| {});
            // What was watched moves to another place on Home, so nothing goes back to where it came from.
            places_view().overlay(intro())
                .on_change(covers, |_, now| {
                    Places::shared().forget_origins();
                    HomeShelf::shared().cover(*now);
                })
                .on_change_initial(next_notice, move |_, next| if told.peek().is_none() && let Some(next) = next.clone() { told.set(Some(next)) })
                .on_change(!has_luggage, move |_, gone| if *gone { answered_luggage.set(false) })
                .on_change_initial(core.phase.get() == Phase::Ready, |_, ready| {
                    if *ready {
                        DownloadGetter::shared().go_on(Core::shared());
                    }
                })
                .on_appear(|| {
                    let getter = DownloadGetter::shared();
                    getter.set_is_free(|title| !Stage::shared().covers() && Places::shared().leaves_core(&title.id));
                })
                .task(|| async {
                    seconds(2.0).await;
                    Letterboxd::shared().refresh(false).await;
                    seconds(20.0).await;
                    blocking(|| Pictures::shared().tidy()).await;
                })
                .task_id((!covers, MainWindow::shared().is_seen()), move || async move {
                    if covers || !MainWindow::shared().is_seen() { return }
                    seconds(2.0).await;
                    loop {
                        Core::shared().returned();
                        seconds(3600.0).await;
                    }
                })
                .env(&IS_UNDER_FILM, covers).env(&IS_OFFLINE, core.is_offline.get())
                .background(place_commands()).background(looks_elsewhere()).background(asks_what_is_coming())
                .when(cfg!(debug_assertions), with_showcase)
                .says_problems(is_free)
                .dialog(notice_open, move || {
                    let words = told.peek().map(|one| one.text()).unwrap_or_default();
                    Dialog::new(tr!("Something went wrong")).message(words).button(tr!("OK"), ButtonRole::Cancel, || {})
                })
                .dialog(signed_out_open, || {
                    Dialog::new(tr!("You were signed out"))
                        .message(tr!("Your account ended the session on this device, for example because the password was changed. Sign in again and your library and add-ons come back."))
                        .button(tr!("Sign in"), ButtonRole::Usual, || Places::shared().open(SettingsStep::Account))
                        .button(tr!("Not now"), ButtonRole::Cancel, || {})
                })
                .dialog(luggage_open, move || {
                    let words = luggage_words.clone().unwrap_or_default();
                    Dialog::new(tr!("Bring what you added here into your account?"))
                        .message(tr!("There is more on this device than in your account: %@.", words))
                        .button(tr!("Bring them"), ButtonRole::Usual, move || { answered_luggage.set(true); Core::shared().send(CoreCommand::BringLuggage {}) })
                        .button(tr!("Leave them"), ButtonRole::Usual, move || { answered_luggage.set(true); Core::shared().send(CoreCommand::LeaveLuggage {}) })
                })
        });
        zstack(els![page.grown_sheet(places.adds_addon.bind(), size(520.0, 0.0), || AddAddonSheet {}.el()).measured(true), film_cover()])
    }
}

pub trait Measured {
    /// Hands down what the window and the viewer's settings say: the sizes of pages, the theme, the size of text, and whether things may move.
    /// - `grows`: everything in it is larger in a very large window. Not so over a film, whose controls have sizes of their own.
    fn measured(self, grows: bool) -> El;
}

impl Measured for El {
    #[track_caller]
    fn measured(self, grows: bool) -> El {
        geometry(move |window, _| {
            let (page, window) = (self.clone(), window.size);
            part(move |_| {
                let system = MainWindow::shared().system();
                let look = Look::shared();
                let eyes = Eyes { more_contrast: system.high_contrast, less_transparency: system.reduces_transparency };
                Openings::set_still(system.reduces_motion || system.reads_aloud);
                let measures = Measures::new(window, Insets::default()).with(look.poster_size()).growing(grows);
                page.clone().themed(None).env(&MEASURES, measures).env(&LETTERS, measures.letters())
                    .env(&TEXT_SIZE, TextSize(system.text_scale)).env(&REDUCES_MOTION, system.reduces_motion).env(&NEEDS_SHAPES, system.high_contrast).env(&EYES, eyes)
            })
        })
    }
}

/// A link or a file from outside: another app, Explorer, or something that was dropped onto the window.
pub fn get_link(link: &str) {
    let path = std::path::Path::new(link);
    if path.is_absolute() && path.is_file() { return play_file(path.to_path_buf()) }
    if let Ok(url) = Url::parse(link) && url.scheme() == "file" && let Ok(file) = url.to_file_path() { return play_file(file) }
    match item_for(link) {
        Some(item) => Stage::shared().play_item_from(item),
        None => { Places::shared().bad_link.set(Some(link.to_owned())); Places::shared().open(SettingsStep::Link) }
    }
}

fn with_showcase(page: El) -> El {
    #[cfg(debug_assertions)]
    { return crate::shell::showcase(page) }
    #[cfg(not(debug_assertions))]
    page
}
