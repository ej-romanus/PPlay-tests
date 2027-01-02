//! Download on a title's page: how it stands, and what can be done about it.

use pplay_logic::downloads::{Download, DownloadGetter, DownloadStep, DownloadWords, Downloads};
use crate::prelude::*;
use pplay_logic::title::{DownloadAnswer, DownloadQuestion, TitleAct, TitleAction, TitleDownload as Standing};

/// The download of one film or episode, for its button or its line in a menu.
#[derive(Clone)]
pub struct TitleDownload {
    /// With the film or episode in `video`.
    pub title: TitleRef,
    pub about: FilmAbout,
    /// Asks what to do with one that is there.
    pub ask: Rc<dyn Fn(Download)>,
}

impl TitleDownload {
    pub fn act(&self) { match self.download() { Some(download) => (self.ask)(download), None => DownloadGetter::shared().get(self.title.clone(), self.about.clone(), None, Core::shared()) } }

    pub fn download(&self) -> Option<Download> { Downloads::shared().find(&self.title.id, self.title.video.as_deref()) }

    /// The words, the icon and whether there is a download. Whoever reads this follows the store, which changes several times a second while something
    /// loads, so it belongs in a small view of its own or in a menu, which is made when it opens.
    pub fn action(&self) -> TitleAction {
        let (download, is_asking, hold) = (self.download(), DownloadGetter::shared().is_asking(&self.title), Downloads::shared().hold.get());
        Standing {
            name: DownloadWords::action(download.as_ref(), is_asking, hold),
            step: download.as_ref().map(|download| download.state.step()), percent: download.as_ref().and_then(DownloadWords::percent), is_held: hold.is_some(), is_asking,
        }.action()
    }
}

/// Only this follows the store.
#[track_caller]
pub fn title_download(source: TitleDownload, content: impl Fn(TitleAction) -> El + 'static) -> El { part(move |_| content(source.action())) }

pub trait AsksAboutDownloads {
    /// What can be done with a download that is there, once one was asked about.
    fn asks_about(self, download: Bind<Option<Download>>) -> El;
    /// Says why a download didn't start.
    /// - `is_free`: nothing lies over this view, where a message could not be seen.
    fn says_problems(self, is_free: bool) -> El;
}

impl AsksAboutDownloads for El {
    #[track_caller]
    fn asks_about(self, download: Bind<Option<Download>>) -> El {
        let (get, set, asked) = (download.clone(), download.clone(), download);
        self.dialog(Bind::new(move || get.get().is_some(), move |is| if !is { set.set(None) }), move || pplay_base::untracked(|| asked.get()).map_or_else(|| Dialog::new(""), |download| question(&download)))
    }

    #[track_caller]
    fn says_problems(self, is_free: bool) -> El {
        let getter = DownloadGetter::shared();
        self.dialog(Bind::new(move || is_free && getter.holder().is_none() && getter.problem.get().is_some(), move |is| if !is { getter.problem.set(None) }), move || {
            let (title, text) = getter.problem.peek().map(|problem| (problem.title, problem.text)).unwrap_or_default();
            Dialog::new(title).message(text).button(tr!("OK"), ButtonRole::Cancel, || {})
        })
    }
}

fn question(download: &Download) -> Dialog {
    let (store, step) = (Downloads::shared(), download.state.step());
    let question = Dialog::new(DownloadQuestion::title(step)).message(DownloadQuestion::message(step, &download.full_name(), &DownloadWords::now(download), &DownloadWords::size(download.bytes)));
    DownloadQuestion::answers(step, store.waits_behind(download.id)).into_iter().fold(question, |question, (answer, name)| {
        let id = download.id;
        question.button(name, if answer == DownloadAnswer::Remove { ButtonRole::Destructive } else { ButtonRole::Usual }, move || match answer {
            DownloadAnswer::Pause => store.pause(id),
            DownloadAnswer::PutFirst => store.put_first(id),
            DownloadAnswer::Resume => store.resume(id),
            DownloadAnswer::Remove => store.remove(id),
        })
    }).button(tr!("Cancel"), ButtonRole::Cancel, || {})
}

/// How a download stands, for the line under an episode's name.
pub(super) fn standing(download: &Download) -> (DownloadStep, String) { (download.state.step(), DownloadWords::action(Some(download), false, Downloads::shared().hold.get())) }

/// What the buttons and the menu of a title's page have, and what they do.
#[derive(Clone)]
pub struct PageActions {
    pub actions: Rc<[TitleAction]>,
    /// `None` for a series, whose episodes have it in their menus.
    pub download: Option<TitleDownload>,
    /// With the name that its page has.
    pub share: TitleRef,
    pub act: Rc<dyn Fn(&TitleAct)>,
}
