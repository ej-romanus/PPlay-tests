//! What Home shows, from what the core says and from what was there before.

use super::{HomeFeatured, HomeKept, HomeKind, HomeOrder, HomeWords, Unwanted};
use crate::core::{About, AccountState, BoardRow, Core, Described, Gift, KeptTitle, LoadState, Phase, Poster};
use crate::shell::TitleRef;
use pplay_base::places;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    /// The core's own, which stays the same from launch to launch.
    pub id: String,
    pub name: String,
    pub r#type: String,
    /// Empty while it loads for the first time.
    pub items: Arc<Vec<Poster>>,
    /// Where the core has it. `None` for one that is only remembered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<usize>,
    /// Nobody has asked for it yet.
    #[serde(default)]
    pub is_waiting: bool,
}

impl Row {
    /// Files rather than films, such as what lies in an account for torrents. They have no pictures worth a place further up.
    pub fn is_files(&self) -> bool { self.r#type.eq_ignore_ascii_case("other") }

    /// By the name that `HomeWords` gave it.
    pub fn is_popular(&self) -> bool {
        ["popular films", "popular movies", "popular series", "popular shows"].contains(&self.name.to_lowercase().as_str())
            || self.name == HomeWords::row("Popular", &self.r#type, false)
    }

    /// Without what only counts for this launch.
    fn plain(&self) -> Row { Row { place: None, is_waiting: false, ..self.clone() } }
}

/// What Home shows. It is saved, so that the next launch opens with it. A copy takes none of the posters along.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomeShown {
    pub version: i64,
    pub owner: String,
    pub rows: Vec<Row>,
    pub kept: Arc<Vec<KeptTitle>>,
    pub about: Vec<Arc<About>>,
    /// The large one at the top.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub featured: Option<TitleRef>,
    /// The row it was picked from. It stays that one for this launch, also when an earlier row comes in later.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    /// An add-on gives sources.
    pub can_play: bool,
    /// What waits in the library. Older versions didn't save it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_watch: Option<Arc<Vec<Poster>>>,
    /// The large one is new to the viewer, by their own choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leads_with_new: Option<bool>,
}

impl Default for HomeShown {
    fn default() -> HomeShown {
        HomeShown {
            version: HomeShown::CURRENT,
            owner: HomeShown::GUEST.into(),
            rows: Vec::new(),
            kept: Arc::default(),
            about: Vec::new(),
            featured: None,
            lead: None,
            can_play: false,
            to_watch: None,
            leads_with_new: None,
        }
    }
}

/// What the core says at this moment.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeNow {
    /// `None` while someone is signing in.
    pub owner: Option<String>,
    pub board: Arc<Vec<BoardRow>>,
    pub kept: Arc<Vec<KeptTitle>>,
    pub to_watch: Arc<Vec<KeptTitle>>,
    pub about: Arc<Vec<About>>,
    pub gives_rows: bool,
    /// More than what everyone begins with.
    pub gives_sources: bool,
    pub is_offline: bool,
    /// The kinds that the viewer looked at alone since the app started.
    pub alone: Vec<HomeKind>,
    /// The viewer's own.
    pub order: HomeOrder,
    /// The ids of what they aren't interested in.
    pub unwanted: FxHashSet<String>,
}

impl Default for HomeNow {
    fn default() -> HomeNow {
        HomeNow {
            owner: None,
            board: Arc::default(),
            kept: Arc::default(),
            to_watch: Arc::default(),
            about: Arc::default(),
            gives_rows: true,
            gives_sources: true,
            is_offline: false,
            alone: Vec::new(),
            order: HomeOrder::default(),
            unwanted: FxHashSet::default(),
        }
    }
}

impl HomeNow {
    /// `None` until the core has started, because it doesn't know whose account it is before that.
    /// - `forgetting`: what the viewer just took off "Continue watching". It can still come back for a moment.
    pub fn of(core: &Core, forgetting: &FxHashSet<String>) -> Option<HomeNow> {
        if core.phase.get() != Phase::Ready { return None }
        let owner = core.account.with(|account| match account.state {
            AccountState::Guest => Some(HomeShown::GUEST.to_owned()),
            AccountState::SigningIn => None,
            AccountState::SignedIn => Some(HomeShown::owner_of(account.email.as_deref())),
        });
        let mut kept = core.continue_watching.get();
        if kept.iter().any(|title| forgetting.contains(&title.id)) {
            kept = Arc::new(kept.iter().filter(|title| !forgetting.contains(&title.id)).cloned().collect())
        }
        // Kept in the library after all.
        let saved = core.saved.get();
        let unwanted = Unwanted::shared().ids().iter().filter(|id| !saved.contains(*id)).cloned().collect();
        Some(HomeNow {
            owner, board: core.board.get(), kept, to_watch: core.to_watch.get(), about: core.about.get(),
            gives_rows: core.addons.with(|addons| addons.iter().any(|addon| addon.gives.contains(&Gift::Rows))), gives_sources: core.gives_sources(),
            is_offline: core.is_offline.get(), unwanted, ..HomeNow::default()
        })
    }
}

fn is_same(title: &Described, r#type: &str, id: &str) -> bool { title.id == id && title.r#type == r#type }

fn add(titles: impl IntoIterator<Item = Described>, wanted: &mut Vec<Described>) {
    // What one call adds is only compared with what was there before.
    let had = wanted.len();
    for title in titles { if !wanted[..had].iter().any(|one| is_same(one, &title.r#type, &title.id)) { wanted.push(title) } }
}

impl HomeShown {
    pub const CURRENT: i64 = 1;
    pub const GUEST: &'static str = "guest";
    /// How many of the titles being watched have a still, which has to be asked for.
    pub const STILLS: usize = 12;
    /// How many posters can be the featured one, because not every title has a wide picture.
    pub const CANDIDATES: usize = 5;

    /// - `before`: what was on screen or was saved. It fills in for what is still loading and for what failed.
    pub fn new(now: &HomeNow, before: Option<&HomeShown>) -> HomeShown {
        let owner = now.owner.clone().or_else(|| before.map(|before| before.owner.clone())).unwrap_or_else(|| HomeShown::GUEST.into());
        let before = before.filter(|before| before.owner == owner);
        let mut shown = HomeShown {
            owner, rows: without(&now.unwanted, now.order.shown(HomeShown::usual(now, before.map_or(&[], |before| &before.rows)))), kept: now.kept.clone(),
            to_watch: Some(if now.order.shows_library { Arc::new(now.to_watch.iter().map(Poster::from).collect()) } else { Arc::default() }),
            leads_with_new: Some(now.order.leads_with_new), can_play: now.gives_sources, ..HomeShown::default()
        };
        // A row of files isn't featured only because it came in before the films.
        let has_films = shown.rows.iter().any(|row| !row.is_files());
        let mut filled = shown.rows.iter().filter(|row| !(has_films && row.is_files()) && !row.items.is_empty()).map(|row| &row.id);
        let first = filled.clone().next().cloned();
        shown.lead = before.and_then(|before| before.lead.clone()).filter(|lead| filled.any(|id| id == lead)).or(first);
        shown.about = shown.wanted(&now.alone).iter().filter_map(|title| about(title, &now.about, before.map_or(&[], |before| &before.about))).collect();
        shown.featured = shown.pick_featured();
        shown
    }

    /// In the order that they have without one of the viewer's own: files come last.
    fn usual(now: &HomeNow, before: &[Row]) -> Vec<Row> {
        let (mut films, files): (Vec<Row>, Vec<Row>) = rows(now, before).into_iter().partition(|row| !row.is_files());
        films.extend(files);
        films
    }

    /// Everything that Home could have.
    pub fn usual_rows(core: &Core) -> Vec<Row> { HomeNow::of(core, &FxHashSet::default()).map(|now| HomeShown::usual(&now, &[])).unwrap_or_default() }

    /// The posters the featured title is picked from when nothing is being watched, or the viewer wants a new one.
    fn posters(&self) -> impl Iterator<Item = &Poster> + Clone {
        // What someone is in the middle of is nothing new.
        self.rows.iter().find(|row| Some(&row.id) == self.lead.as_ref()).map_or(&[][..], |row| &row.items[..]).iter()
            .filter(|poster| !self.kept.iter().any(|title| title.id == poster.id)).take(HomeShown::CANDIDATES)
    }

    fn picks_new(&self) -> bool { self.kept.is_empty() || self.leads_with_new == Some(true) && self.posters().next().is_some() }

    /// The titles Home wants to know more about, also for each kind that is shown alone.
    pub fn wanted(&self, alone: &[HomeKind]) -> Vec<Described> {
        let described = |poster: &Poster| Described { r#type: poster.r#type.clone(), id: poster.id.clone(), video: None };
        let mut wanted: Vec<Described> = self
            .kept
            .iter()
            .take(HomeShown::STILLS)
            .map(|title| Described { r#type: title.r#type.clone(), id: title.id.clone(), video: title.video.clone() })
            .collect();
        let picks_new = self.picks_new();
        if picks_new { add(self.posters().map(described), &mut wanted) }
        for kind in HomeKind::ALL { if alone.contains(kind) { add(self.only(*kind).wanted(&[]), &mut wanted) } }
        // Beside the featured one, so everything else comes first.
        if !picks_new { add(self.posters().map(described), &mut wanted) }
        wanted
    }

    /// Films or series alone, with a featured title of their own.
    pub fn only(&self, kind: HomeKind) -> HomeShown {
        let kind = kind.raw();
        let rows: Vec<Row> = self.rows.iter().filter(|row| row.r#type == kind).cloned().collect();
        let lead = self
            .lead
            .clone()
            .filter(|lead| rows.iter().any(|row| row.id == *lead))
            .or_else(|| rows.iter().find(|row| !row.items.is_empty()).map(|row| row.id.clone()));
        let mut part = HomeShown {
            version: self.version,
            owner: self.owner.clone(),
            rows,
            kept: Arc::new(self.kept.iter().filter(|title| title.r#type == kind).cloned().collect()),
            about: self.about.clone(),
            featured: None,
            lead,
            can_play: self.can_play,
            to_watch: self.to_watch.as_ref().map(|titles| Arc::new(titles.iter().filter(|title| title.r#type == kind).cloned().collect())),
            leads_with_new: self.leads_with_new,
        };
        part.featured = part.pick_featured();
        part
    }

    pub fn about(&self, r#type: &str, id: &str) -> Option<&Arc<About>> { self.about.iter().find(|about| about.id == id && about.r#type == r#type) }

    fn pick_featured(&self) -> Option<TitleRef> {
        let mut title = match self.kept.first().filter(|_| !self.picks_new()) {
            Some(first) => HomeKept { title: first.clone(), about: None }.next(),
            None => TitleRef::from(self.posters().find(|poster| !self.has_no_picture(poster)).or_else(|| self.posters().next())?),
        };
        title.background = self.about(&title.r#type, &title.id).and_then(|about| about.background.clone());
        Some(title)
    }

    /// Known for sure, so that the first poster isn't passed over while its answer is on the way.
    fn has_no_picture(&self, poster: &Poster) -> bool {
        self.about(&poster.r#type, &poster.id).is_some_and(|about| match about.state {
            LoadState::Ready => about.background.is_none(),
            LoadState::Empty | LoadState::Failed => true,
            LoadState::Waiting | LoadState::Loading => false,
        })
    }

    // For the screen

    /// The rows that the Top 10 takes the place of: what is most popular, once for films and once for series.
    pub fn ranked(rows: &[Row]) -> Vec<&str> {
        HomeKind::ALL.iter().filter_map(|kind| {
            rows.iter().find(|row| row.r#type == kind.raw() && (row.items.is_empty() || row.items.len() >= 10) && row.is_popular()).map(|row| row.id.as_str())
        }).collect()
    }

    /// Where the core has the next rows below this one that nobody has asked for yet, in the order in which they are on the page.
    /// - `id`: `None` for those at the top.
    /// - `count`: how many rows to look at, usually 2.
    pub fn ahead(id: Option<&str>, rows: &[Row], count: usize) -> Vec<usize> {
        let first = id.map_or(0, |id| rows.iter().position(|row| row.id == id).map_or(rows.len(), |place| place + 1));
        rows[first..].iter().take(count).filter(|row| row.is_waiting).filter_map(|row| row.place).collect()
    }

    /// The featured title doesn't come first below itself again, unless it has a number there.
    pub fn rows_below(&self) -> Vec<Row> {
        let mut rows = self.rows.clone();
        let Some(featured) = self.featured.as_ref().filter(|_| self.picks_new()) else { return rows };
        let Some(first) = rows.iter().position(|row| Some(&row.id) == self.lead.as_ref()).filter(|first| rows[*first].items.len() > 1) else { return rows };
        if HomeShown::ranked(&self.rows).contains(&self.rows[first].id.as_str()) { return rows }
        let items = &mut rows[first].items;
        if items.iter().any(|poster| featured.is(poster)) { *items = Arc::new(items.iter().filter(|poster| !featured.is(poster)).cloned().collect()) }
        rows
    }

    pub fn kept_cards(&self) -> Vec<HomeKept> {
        self.kept.iter().map(|title| HomeKept { title: title.clone(), about: self.about(&title.r#type, &title.id).cloned() }).collect()
    }

    pub fn featured_card(&self) -> Option<HomeFeatured> {
        let title = self.featured.clone()?;
        let kept = self.kept.iter().find(|kept| kept.id == title.id && kept.r#type == title.r#type).map(|kept| HomeKept { title: kept.clone(), about: None });
        Some(HomeFeatured { about: self.about(&title.r#type, &title.id).cloned(), title, kept })
    }

    /// What one can turn to beside the featured title. Each is only there once everything about it is, so that it never comes in empty.
    /// Nothing of this is saved by itself, as it follows from the rows and from what is known of their titles.
    pub fn other_cards(&self) -> Vec<HomeFeatured> {
        let Some(featured) = &self.featured else { return Vec::new() };
        self.posters().filter(|poster| poster.id != featured.id).filter_map(|poster| {
            let about = self.about(&poster.r#type, &poster.id).filter(|about| about.state == LoadState::Ready)?;
            let mut title = TitleRef::from(poster);
            title.background = Some(about.background.clone()?);
            Some(HomeFeatured { title, about: Some(about.clone()), kept: None })
        }).collect()
    }

    // Saving

    /// Without what only counts for this launch.
    pub fn lasting(&self) -> HomeShown {
        HomeShown {
            rows: self.rows.iter().filter(|row| !row.items.is_empty()).map(Row::plain).collect(), lead: None,
            about: self.about.iter().filter(|about| about.state == LoadState::Ready).cloned().collect(), ..self.clone()
        }
    }

    /// `None` for a file that is missing, damaged or from another version.
    pub fn read(file: &Path) -> Option<HomeShown> {
        serde_json::from_slice(&std::fs::read(file).ok()?).ok().filter(|saved: &HomeShown| saved.version == HomeShown::CURRENT)
    }

    /// Takes a moment, so it doesn't belong on the window's thread.
    pub fn write(&self, file: &Path) -> std::io::Result<()> { places::write_whole(file, &serde_json::to_vec(self)?) }

    /// Tells accounts apart without writing down whose it is.
    pub fn owner_of(email: Option<&str>) -> String {
        let hash = email
            .unwrap_or_default()
            .to_lowercase()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
        format!("account-{hash:x}")
    }
}

fn rows(now: &HomeNow, before: &[Row]) -> Vec<Row> {
    if now.board.is_empty() {
        if !now.gives_rows { return Vec::new() }
        return before.iter().filter(|row| !row.items.is_empty()).map(Row::plain).collect();
    }
    let mut known: FxHashMap<&str, &Arc<Vec<Poster>>> = FxHashMap::default();
    for row in before { known.entry(&row.id).or_insert(&row.items); }
    let names: Vec<String> = now.board.iter().map(|row| row.name.trim().to_lowercase()).collect();
    let mut kinds: FxHashMap<&str, FxHashSet<&str>> = FxHashMap::default();
    for (name, row) in names.iter().zip(now.board.iter()) { kinds.entry(name).or_default().insert(&row.r#type); }
    now.board.iter().enumerate().filter_map(|(place, row)| {
        let items = match row.state {
            LoadState::Waiting | LoadState::Loading => known.get(row.id.as_str()).map(|items| (*items).clone()).unwrap_or_default(),
            LoadState::Failed => known.get(row.id.as_str()).filter(|items| !items.is_empty()).map(|items| (*items).clone())?,
            LoadState::Ready | LoadState::Empty => Some(unique(&row.items)).filter(|items| !items.is_empty())?,
        };
        let name = HomeWords::row(&row.name, &row.r#type, kinds.get(names[place].as_str()).is_some_and(|kinds| kinds.len() > 1));
        Some(Row { id: row.id.clone(), name, r#type: row.r#type.clone(), items, place: Some(place), is_waiting: row.state == LoadState::Waiting })
    }).collect()
}

/// A row that had nothing else goes. One that is empty because it still loads stays.
fn without(unwanted: &FxHashSet<String>, mut rows: Vec<Row>) -> Vec<Row> {
    if unwanted.is_empty() { return rows }
    rows.retain_mut(|row| {
        if !row.items.iter().any(|poster| unwanted.contains(&poster.id)) { return true }
        row.items = Arc::new(row.items.iter().filter(|poster| !unwanted.contains(&poster.id)).cloned().collect());
        !row.items.is_empty()
    });
    rows
}

/// Add-ons sometimes name a title twice in a row.
fn unique(items: &Arc<Vec<Poster>>) -> Arc<Vec<Poster>> {
    let mut seen: FxHashSet<&str> = FxHashSet::with_capacity_and_hasher(items.len(), Default::default());
    if items.iter().all(|poster| seen.insert(&poster.id)) { return items.clone() }
    seen.clear();
    Arc::new(items.iter().filter(|poster| seen.insert(&poster.id)).cloned().collect())
}

fn about(title: &Described, now: &[About], before: &[Arc<About>]) -> Option<Arc<About>> {
    let live = now.iter().find(|about| is_same(title, &about.r#type, &about.id));
    let old = before.iter().find(|about| is_same(title, &about.r#type, &about.id) && about.state == LoadState::Ready);
    if let Some(live) = live.filter(|live| live.state == LoadState::Ready) {
        let mut live = live.clone();
        if live.video.is_none() { live.video = old.and_then(|old| old.video.clone()).filter(|video| Some(&video.id) == title.video.as_ref()) }
        return Some(Arc::new(live));
    }
    let Some(old) = old else { return live.map(|live| Arc::new(live.clone())) };
    match live {
        Some(live) if live.in_library != old.in_library => Some(Arc::new(About { in_library: live.in_library, ..About::clone(old) })),
        _ => Some(old.clone()),
    }
}
