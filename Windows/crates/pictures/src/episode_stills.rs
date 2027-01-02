//! Pictures of episodes.

use std::cell::RefCell;
use std::rc::Rc;

use pplay_base::dates::Date;
use pplay_base::net::Url;
use pplay_logic::anime::Now;
use pplay_logic::pictures::WantedStill;
use rustc_hash::FxHashMap;

use crate::picture_search::{PictureFinder, PictureSearch};
use crate::tvmaze::TVmaze;

/// Finds pictures of episodes: where the add-on says, and in TVmaze's open list where that leads nowhere.
///
/// When there is none, the title's own wide picture stands in for it, with the episode's number on it.
pub struct EpisodeStills {
    list: Rc<TVmaze>,
    /// What was found since the app started, so that a list that scrolls doesn't search again.
    kept: RefCell<FxHashMap<Exactly, (Search, Date)>>,
    now: Now,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StillWay { Given, Listed }

type Search = PictureSearch<StillWay>;
type Exactly = (String, String, [Option<i64>; 2], Option<u64>, Option<Url>, bool);

fn exactly(wanted: &WantedStill) -> Exactly {
    (wanted.id.clone(), wanted.name.clone(), [wanted.season, wanted.episode], wanted.released.map(|day| day.since_2001().to_bits()), wanted.given.clone(),
        wanted.is_drawn)
}

/// Its name and picture are kept from the viewer, or the add-on knows nothing about it either.
fn is_secret(wanted: &WantedStill) -> bool { wanted.name.is_empty() && wanted.given.is_none() }

/// The usual add-on gives every episode an address, made from its own numbers. The server behind it counts as TMDB does,
/// which has most anime in one long season. So past the first season there is often nothing there, or another episode.
fn is_doubtful(wanted: &WantedStill) -> bool { wanted.is_drawn && wanted.season.unwrap_or(0) > 1 && wanted.given.as_ref().is_some_and(is_metahub) }

pub(crate) fn is_metahub(address: &Url) -> bool { address.host_str().is_some_and(|host| host.ends_with("metahub.space")) }

pplay_base::shared!(EpisodeStills);

impl EpisodeStills {
    fn new() -> EpisodeStills { EpisodeStills::with(crate::shared_list(), Rc::new(Date::now)) }
    pub fn with(list: Rc<TVmaze>, now: Now) -> EpisodeStills { EpisodeStills { list, kept: RefCell::default(), now } }

    /// What is known of an episode's picture, without asking anyone.
    pub fn known(&self, wanted: &WantedStill) -> Option<Url> { self.search(wanted).address }
}

impl PictureFinder for EpisodeStills {
    type Wanted = WantedStill;
    type Way = StillWay;

    fn search(&self, wanted: &WantedStill) -> Search {
        // Where nothing was found, the connection can have been bad.
        if let Some((known, at)) = self.kept.borrow().get(&exactly(wanted)) && (!known.is_over() || (self.now)() - *at < 10.0 * 60.0) { return known.clone() }
        if is_secret(wanted) { return Search::to_ask(vec![]) }
        let Some(given) = &wanted.given else { return Search::to_ask(vec![StillWay::Listed]) };
        if is_doubtful(wanted) { Search::to_ask(vec![StillWay::Listed, StillWay::Given]) }
            else { Search { address: Some(given.clone()), left: vec![StillWay::Listed] } }
    }

    async fn next(&self, search: Search, wanted: &WantedStill) -> Search {
        let (mut next, mut is_sure) = (search.without_address(), true);
        while next.address.is_none() && !next.left.is_empty() {
            match next.left.remove(0) {
                StillWay::Given => next.address = wanted.given.clone(),
                StillWay::Listed => match self.list.picture(wanted).await { Some(answer) => next.address = answer.picture, None => is_sure = false },
            }
        }
        // The list may answer the next time.
        if is_sure { self.kept.borrow_mut().insert(exactly(wanted), (next.clone(), (self.now)())); }
        next
    }
}
