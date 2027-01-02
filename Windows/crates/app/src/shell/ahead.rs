//! What a page would play next is opened before anyone asks for it.

use std::cell::Cell;

use pplay_logic::title::TitleSources;

use crate::prelude::*;

/// Of the page that wants it, which is the only one that may take it back.
fn new_owner() -> u64 {
    thread_local! { static NEXT: Cell<u64> = const { Cell::new(0) }; }
    NEXT.set(NEXT.get() + 1);
    NEXT.get()
}

pub trait OpensAhead {
    /// What this page would play next is opened ahead, for as long as the page is what the viewer sees.
    fn opens_ahead(self, title: Option<TitleRef>, is_on_screen: bool) -> El;
}

impl OpensAhead for El {
    #[track_caller]
    fn opens_ahead(self, title: Option<TitleRef>, is_on_screen: bool) -> El { self.background(OpeningAhead { title, is_on_screen }.el()) }
}

#[derive(PartialEq)]
struct OpeningAhead { title: Option<TitleRef>, is_on_screen: bool }

impl View for OpeningAhead {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, stage, owner, title) = (Core::shared(), Stage::shared(), *cx.keep(new_owner), self.title.clone());
        let is_seen = self.is_on_screen && !stage.covers() && core.phase.get() == Phase::Ready && !core.is_offline.get();
        empty().task_id((title.clone(), is_seen), move || {
            let title = title.clone();
            async move {
                match title { Some(title) if is_seen => stage.ahead.prepare(&title, None, Duration::from_secs(2), Some(owner), core), _ => stage.ahead.close_for(owner) }
            }
        })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// The same for a title's page, which knows its sources. It shows nothing, and only this follows them.
pub struct AheadOfPlay { pub title: TitleRef, pub sources: Rc<TitleSources>, pub is_on_screen: bool }

impl View for AheadOfPlay {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, stage, owner) = (Core::shared(), Stage::shared(), *cx.keep(new_owner));
        let (best, is_seen) = (self.sources.best().map(|best| best.id().to_owned()), self.is_on_screen && !stage.covers());
        let (title, sources) = (self.title.clone(), self.sources.clone());
        empty().task_id((title.video.clone(), best, is_seen), move || {
            let (title, sources) = (title.clone(), sources.clone());
            async move {
                if !is_seen { return stage.ahead.close_for(owner) }
                loop {
                    if pplay_base::untracked(|| sources.best()).is_none() { return }
                    // Not while a better one may still come.
                    if let Some(choice) = pplay_base::untracked(|| sources.ready()) { return stage.ahead.prepare(&title, Some(&choice), Duration::ZERO, Some(owner), core) }
                    pplay_base::sleep(Duration::from_millis(300)).await;
                }
            }
        })
    }
}
