//! What the library's page says and asks for.

use super::{Keeping, LibraryFilter, LibraryOrder, Reel, Seen};
use crate::core::{AccountState, Core, CoreCommand, KeptTitle, Library, Listed, listed};
use crate::shell::TitleRef;
use pplay_base::{exec, tr};
use std::sync::Arc;

pub struct LibraryPage;

impl LibraryPage {
    /// Every title is needed, also those that the core would only give to whoever scrolls.
    pub fn needs_all(filter: &LibraryFilter, is_picking: bool, order: LibraryOrder) -> bool {
        filter.is_on() || is_picking || order != LibraryOrder::LastWatched
    }

    /// There is something, or there may be, but it isn't here yet.
    /// - `is_sorted`: the titles are in the viewer's order, where the core doesn't have that.
    pub fn is_blank(core: &Core, order: LibraryOrder, is_sorted: bool) -> bool {
        let (is_empty, is_asked) = core.library.with(|library| (library.items.is_empty(), library.sort.is_some()));
        if !is_empty { return order != LibraryOrder::LastWatched && !is_sorted }
        if is_asked {
            core.account.with(|account| account.state == AccountState::SigningIn && !account.library_failed)
        } else {
            core.saved.with(|saved| !saved.is_empty())
        }
    }

    /// With one or two there is nothing to choose.
    pub fn offers(reel: &Reel) -> bool { reel.titles.len() >= 3 }

    /// How many titles there are, once that is certain.
    /// - `saved`: all that are in the library.
    pub fn count(library: &Library, filter: &LibraryFilter, shown: usize, saved: usize) -> Option<String> {
        if library.more { return if library.r#type.is_none() && !filter.is_on() { Some(tr!("%lld titles", count = saved)) } else { None } }
        let all = library.items.len();
        Some(if filter.is_on() { tr!("%@ of %lld titles", shown, count = all) } else { tr!("%lld titles", count = all) })
    }

    /// Nothing in the library fits: a title, and what stands below it.
    pub fn nothing(filter: &LibraryFilter) -> (String, String) {
        let words = filter.words();
        if !words.is_empty() { return (tr!("Not in your library"), tr!("Nothing you kept has “%@” in its name.", words)) }
        (tr!("Nothing here"), match filter.seen {
            Some(Seen::Started) => tr!("You haven’t begun any of these."),
            Some(Seen::Watched) => tr!("You haven’t watched any of these yet."),
            Some(Seen::NotStarted) | None => tr!("You’ve begun all of these."),
        })
    }

    /// Nothing was ever kept.
    /// - `is_clicked`: with a mouse rather than a finger.
    pub fn empty(is_clicked: bool) -> (String, String) {
        (tr!("Nothing saved yet"), if is_clicked { tr!("Click the plus on any film or series and it waits for you here, on every device you sign in on.") }
            else { tr!("Tap the plus on any film or series and it waits for you here, on every device you sign in on.") })
    }

    /// Nothing came from the account, and the device remembers nothing either. That isn't an empty library.
    pub fn lost(is_offline: bool) -> (String, String) {
        (tr!("Your library didn’t load"), if is_offline { tr!("Connect to the internet, then try again.") } else {
            tr!("Your account didn’t answer. Nothing is lost.")
        })
    }

    /// The button to try again rests so long, in seconds.
    pub const LOST_RESTS: f64 = 8.0;
    /// So many places are there while the titles are on their way.
    pub const BLANK: usize = 12;
    /// So many pictures are fetched before anyone opens the page.
    pub const WARM: usize = 24;

    /// The library is ready before it is opened for the first time. Gives the titles that are seen first, whose pictures are worth having.
    /// Not while a film plays, which needs the connection for itself.
    pub async fn warm(core: &Core) -> Vec<KeptTitle> {
        exec::seconds(1.0).await;
        if core.library.peek_with(|library| library.sort.is_none()) && core.run(CoreCommand::OpenLibrary { r#type: None, sort: None }).await.is_err() {
            return Vec::new()
        }
        exec::seconds(3.0).await;
        let order = LibraryOrder::saved();
        if order != LibraryOrder::LastWatched && core.library.peek_with(|library| library.more) && core.run(CoreCommand::WholeLibrary {}).await.is_err() {
            return Vec::new()
        }
        let sorted: Arc<Vec<KeptTitle>> = order.sort(core.library.peek_with(|library| library.items.clone())).await;
        sorted.iter().take(LibraryPage::WARM).cloned().collect()
    }
}

/// What a poster in the library shows and does.
impl KeptTitle {
    pub fn listed(&self) -> Listed { listed(&TitleRef::from(self), self.shape) }
    pub fn is_forgotten(&self) -> bool { Keeping::shared().forgetting.with(|ids| ids.contains(&self.id)) }

    /// How far its line goes, if it has one.
    pub fn shown_part(&self) -> Option<f64> { (self.is_begun() && !self.is_forgotten()).then_some(self.progress) }
    /// It has the check for what was seen. They may just have marked it.
    pub fn has_check(&self) -> bool { self.is_seen() || Keeping::shared().marking.with(|ids| ids.contains(&self.id)) }
    /// Its place can be forgotten.
    pub fn can_be_forgotten(&self) -> bool { self.progress > 0.0 && !self.is_forgotten() }
}
