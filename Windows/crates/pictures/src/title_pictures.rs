//! Pictures of films and series.

use std::cell::RefCell;
use std::rc::Rc;

use pplay_base::dates::Date;
use pplay_base::net::Url;
use pplay_draw::Picture;
use pplay_logic::anime::Now;
use pplay_logic::core::address;
use pplay_logic::people::Wikidata;
use pplay_logic::shell::TitleRef;
use rustc_hash::FxHashMap;

use crate::crew::Haste;
use crate::cut::Cut;
use crate::episode_stills::is_metahub;
use crate::picture_search::{PictureFinder, PictureSearch};
use crate::pictures::Pictures;
use crate::tvmaze::TVmaze;

/// Finds pictures of films and series: where the add-on says, where Cinemeta keeps them, and in TVmaze's open list of series.
pub struct TitlePictures {
    list: Rc<TVmaze>,
    /// What was found since the app started, so that a list that scrolls doesn't search again.
    kept: RefCell<FxHashMap<WantedPicture, (Search, Date)>>,
    now: Now,
}

/// A poster, or a wide picture. A poster stands in for a wide one, but never the other way round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PictureKind { #[default] Poster, Wide }

/// What is known of a title whose picture is wanted.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WantedPicture {
    pub id: String,
    /// "movie", "series" and so on.
    pub r#type: String,
    pub kind: PictureKind,
    pub poster: Option<Url>,
    pub background: Option<Url>,
    /// More may become known of it in a moment. Until then only its own picture will do.
    pub is_decided: bool,
}

impl WantedPicture {
    pub fn new(title: &TitleRef, kind: PictureKind) -> WantedPicture {
        WantedPicture { id: title.id.clone(), r#type: title.r#type.clone(), kind, poster: title.poster.clone(),
                        background: if kind == PictureKind::Wide { title.background.clone() } else { None }, is_decided: true }
    }
    pub fn decided(self, is_decided: bool) -> WantedPicture { WantedPicture { is_decided, ..self } }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TitleWay { At(Url), Listed }

type Search = PictureSearch<TitleWay>;

pplay_base::shared!(TitlePictures);

impl TitlePictures {
    fn new() -> TitlePictures { TitlePictures::with(crate::shared_list(), Rc::new(Date::now)) }
    pub fn with(list: Rc<TVmaze>, now: Now) -> TitlePictures { TitlePictures { list, kept: RefCell::default(), now } }

    /// The places to look in, the best ones first.
    pub fn ways(wanted: &WantedPicture) -> Vec<TitleWay> {
        let is_wide = wanted.kind == PictureKind::Wide;
        if !wanted.is_decided { return if is_wide { &wanted.background } else { &wanted.poster }.iter().cloned().map(TitleWay::At).collect() }
        let mut ways = Vec::with_capacity(5);
        if is_wide { ways.extend([wanted.background.clone(), TitlePictures::usual("background", &wanted.id, wanted.background.as_ref())]) }
        ways.extend([wanted.poster.clone(), TitlePictures::usual("poster", &wanted.id, wanted.poster.as_ref())]);
        let ways = ways.into_iter().flatten().map(TitleWay::At);
        // It has no films.
        if wanted.r#type == "series" { ways.chain([TitleWay::Listed]).collect() } else { ways.collect() }
    }

    /// Where Cinemeta, which every account has, keeps the pictures of whatever IMDb numbers.
    /// - `given`: what is known already. `None` comes back if that is there too.
    pub fn usual(kind: &str, id: &str, given: Option<&Url>) -> Option<Url> {
        if !Wikidata::is_title(id) || given.is_some_and(is_metahub) { return None }
        address(&format!("https://images.metahub.space/{kind}/medium/{id}/img"))
    }

    /// The first picture that there really is.
    pub async fn first(&self, wanted: &WantedPicture, cut: Cut) -> Option<Picture> {
        let mut search = self.search(wanted);
        while !search.is_over() {
            if let Some(address) = search.address.take() {
                if let Some(picture) = Pictures::shared().picture(&address, cut, Haste::Normal).await { return Some(picture) }
            } else {
                search = self.next(search, wanted).await;
            }
        }
        None
    }
}

impl PictureFinder for TitlePictures {
    type Wanted = WantedPicture;
    type Way = TitleWay;

    fn search(&self, wanted: &WantedPicture) -> Search {
        // Where nothing was found, the connection can have been bad.
        if let Some((known, at)) = self.kept.borrow().get(wanted) && (!known.is_over() || (self.now)() - *at < 10.0 * 60.0) { return known.clone() }
        let mut ways = TitlePictures::ways(wanted);
        if !matches!(ways.first(), Some(TitleWay::At(_))) { return Search::to_ask(ways) }
        let TitleWay::At(first) = ways.remove(0) else { return Search::to_ask(ways) };
        Search { address: Some(first), left: ways }
    }

    async fn next(&self, search: Search, wanted: &WantedPicture) -> Search {
        let (mut next, mut is_sure) = (search.without_address(), true);
        while next.address.is_none() && !next.left.is_empty() {
            match next.left.remove(0) {
                TitleWay::At(address) => next.address = Some(address),
                TitleWay::Listed => match self.list.poster(&wanted.id).await { Some(answer) => next.address = answer.picture, None => is_sure = false },
            }
        }
        // The list may answer the next time.
        if is_sure { self.kept.borrow_mut().insert(wanted.clone(), (next.clone(), (self.now)())); }
        next
    }
}
