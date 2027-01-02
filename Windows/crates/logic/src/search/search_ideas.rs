//! What the search page shows before anything is typed.

use super::{GenrePicture, Standing};
use crate::core::{Choice, Core, Discover, Poster};
use crate::look::{Measures, MeasuresKind, Theme};
use crate::shell::Places;
use pplay_base::{Signal, tr};
use pplay_draw::{Size, size};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// What was there the last time.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundIdeas {
    /// The add-ons there were. With others it counts no more.
    pub addons: Vec<String>,
    pub discover: Arc<Discover>,
}

/// What the search page shows before anything is typed: recent searches, what one can describe, genres, and the first list of Discover.
pub struct SearchIdeas {
    /// It stays when the core opens another list, and while something is typed.
    found: Signal<Option<FoundIdeas>>,
    owner: u64,
}

impl Default for SearchIdeas { fn default() -> SearchIdeas { SearchIdeas { found: Signal::default(), owner: Places::new_discover_owner() } } }

impl SearchIdeas {
    /// `ask` is called again with others. So it is when the page comes on screen or the connection comes and goes.
    pub fn addons(core: &Core) -> Vec<String> { core.addons.with(|addons| addons.iter().map(|addon| addon.url.clone()).collect()) }

    pub fn ideas(&self, core: &Core) -> Option<Arc<Discover>> {
        let addons = SearchIdeas::addons(core);
        self.found.with(|found| found.as_ref().filter(|found| found.addons == addons).map(|found| found.discover.clone()))
    }

    /// Whichever add-ons they are from.
    pub fn items(&self) -> Arc<Vec<Poster>> { self.found.with(|found| found.as_ref().map(|found| found.discover.items.clone()).unwrap_or_default()) }

    pub fn name(ideas: &Discover) -> String { ideas.name().unwrap_or_else(|| tr!("Discover")) }

    pub async fn ask(&self, is_on_screen: bool, places: &Places, core: &Core) {
        if !is_on_screen || pplay_base::untracked(|| self.ideas(core)).is_some() { return }
        places.open_discover_for(self.owner, &[], core).await;
        self.take(core.discover.peek(), places, core);
    }

    /// What the core has open, while it is this one's. `take` gets it whenever it changes.
    pub fn open(&self, places: &Places, core: &Core) -> Option<Arc<Discover>> { if places.has_discover(self.owner) { core.discover.get() } else { None } }

    /// Once they are here, the core needn’t keep them.
    pub fn take(&self, discover: Option<Arc<Discover>>, places: &Places, core: &Core) {
        if places.discover_owner.peek() != Some(self.owner) { return }
        let Some(discover) = discover.filter(|discover| discover.standing() != Standing::Loading) else { return };
        if discover.standing() == Standing::Showing || !discover.genres().is_empty() {
            self.found.set(Some(FoundIdeas { addons: pplay_base::untracked(|| SearchIdeas::addons(core)), discover }));
        }
        places.close_discover(core);
    }

    /// They went off the page.
    pub fn leave(&self, places: &Places, core: &Core) { if places.discover_owner.peek() == Some(self.owner) { places.close_discover(core) } }
}

/// The genres of a list, each over a picture of a title that is known already.
#[derive(Default)]
pub struct GenreGrid { pictures: Signal<FxHashMap<String, GenrePicture>> }

impl GenreGrid {
    /// - `is_large`: the viewer has letters far larger than usual.
    pub fn columns(kind: MeasuresKind, is_large: bool) -> usize {
        match (kind == MeasuresKind::Phone, is_large) { (true, true) => 1, (true, false) | (false, true) => 2, (false, false) => 4 }
    }

    /// Of one genre.
    pub fn tile(measures: &Measures, theme: &Theme, is_large: bool) -> Size {
        let (kind, columns) = (measures.kind(), GenreGrid::columns(measures.kind(), is_large) as f64);
        // The page is no wider than this.
        let width = measures.grid() - 2.0 * measures.margin() - theme.gap * (columns - 1.0);
        size((width / columns).floor().max(1.0), if kind == MeasuresKind::Phone { 112.0 } else { 140.0 })
    }

    pub fn picture(&self, genre: &str) -> Option<GenrePicture> { self.pictures.with(|pictures| pictures.get(genre).cloned()) }

    /// More pictures can be found once there are more titles.
    pub fn titles(core: &Core) -> usize {
        core.about.with(|about| about.len()) + core.board.with(|rows| rows.iter().map(|row| row.items.len()).sum::<usize>())
    }

    /// With other genres, or another number of titles.
    pub fn look(&self, genres: &[Choice], posters: &[Poster], core: &Core) {
        let names = || genres.iter().map(|genre| genre.name.as_str());
        // Most often all of them have one, and then nothing has to be looked through.
        if self.pictures.peek_with(|pictures| names().all(|genre| pictures.contains_key(genre))) { return }
        let (mut pictures, board, about) = (self.pictures.peek(), core.board.peek(), core.about.peek());
        GenrePicture::add(&mut pictures, names(), &about, board.iter().flat_map(|row| row.items.iter()).chain(posters));
        self.pictures.set(pictures);
    }
}
