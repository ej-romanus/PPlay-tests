//! The parts of stremio-core that PPlay shows. Each one costs a little time on every message,
//! so a part is added here when a screen needs it, not before.

use serde::{Deserialize, Serialize};
use stremio_core::constants::{LIBRARY_COLLECTION_NAME, META_RESOURCE_NAME};
use stremio_core::models::addon_details::AddonDetails;
use stremio_core::models::calendar::Calendar;
use stremio_core::models::catalog_with_filters::CatalogWithFilters;
use stremio_core::models::catalogs_with_extra::{self, CatalogsWithExtra};
use stremio_core::models::common::{resources_update, ResourceLoadable, ResourcesAction};
use stremio_core::models::continue_watching_preview::ContinueWatchingPreview;
use stremio_core::models::ctx::Ctx;
use stremio_core::models::library_with_filters::{LibraryWithFilters, NotRemovedFilter};
use stremio_core::models::link::Link;
use stremio_core::models::meta_details::MetaDetails;
use stremio_core::models::player::Player;
use stremio_core::runtime::msg::{Action, ActionLoad, Internal, Msg};
use stremio_core::runtime::{Effects, Env, UpdateWithCtx};
use stremio_core::types::addon::{AggrRequest, Descriptor, ExtraValue, ResourcePath};
use stremio_core::types::api::{DatastoreCommand, DatastoreRequest, LinkAuthKey};
use stremio_core::types::library::LibraryItem;
use stremio_core::types::resource::{MetaItem, MetaItemPreview};
use stremio_core::Model;

use crate::env::PPlayEnv;
use crate::view;

#[derive(Model, Clone)]
#[model(PPlayEnv)]
pub struct App {
    pub ctx: Ctx,
    pub link: Link<LinkAuthKey>,
    pub continue_watching: ContinueWatchingPreview,
    pub board: CatalogsWithExtra,
    pub library: LibraryWithFilters<NotRemovedFilter>,
    pub title: MetaDetails,
    pub addon: AddonDetails,
    pub player: Player,
    pub about: About,
    pub search: CatalogsWithExtra,
    pub discover: CatalogWithFilters<MetaItemPreview>,
    pub calendar: Calendar,
    /// The series that goes on where the open one ends. Only ever one title.
    pub following: About,
    /// Lists of add-ons that can be added.
    pub shop: CatalogWithFilters<Descriptor>,
    pub arrivals: Arrivals,
}

/// More about a few titles at once, next to the one that is open. The core has no model for that.
#[derive(Default, Clone)]
pub struct About {
    pub titles: Vec<AboutTitle>,
}

#[derive(Clone)]
pub struct AboutTitle {
    pub asked: Described,
    /// One for each add-on that offers details for it, in the viewer's order.
    pub answers: Vec<ResourceLoadable<MetaItem>>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Described {
    pub r#type: String,
    pub id: String,
    /// The film or episode to say something about as well.
    pub video: Option<String>,
}

/// Every title is a request to each add-on, and Home shows only a few of them large.
const MOST_TITLES: usize = 24;

const DESCRIBE: &str = "describe";

#[derive(Serialize, Deserialize)]
struct Ask {
    titles: Vec<Described>,
    /// Load what failed once more.
    again: bool,
}

impl About {
    /// The core's list of actions is closed, so this one travels as a catalogue's. Send it to
    /// `AppField::About` only.
    pub fn load(titles: Vec<Described>, again: bool) -> Action {
        let value = serde_json::to_string(&Ask { titles, again }).unwrap_or_default();
        let extra = vec![ExtraValue { name: DESCRIBE.to_owned(), value }];
        let selected = catalogs_with_extra::Selected { r#type: None, extra };
        Action::Load(ActionLoad::CatalogsWithExtra(selected))
    }

    fn asked(selected: &catalogs_with_extra::Selected) -> Option<Ask> {
        let extra = selected.extra.iter().find(|extra| extra.name == DESCRIBE)?;
        serde_json::from_str(&extra.value).ok()
    }

    /// Keeps the answers for the titles that stay. An id counts once, because answers go by it.
    fn replace(&mut self, titles: Vec<Described>) {
        let mut before = std::mem::take(&mut self.titles);
        for asked in titles {
            if self.titles.len() == MOST_TITLES {
                break;
            }
            if self.titles.iter().any(|title| title.asked.id == asked.id) {
                continue;
            }
            let same = |title: &AboutTitle| {
                title.asked.id == asked.id && title.asked.r#type == asked.r#type
            };
            let answers = match before.iter().position(same) {
                Some(place) => before.swap_remove(place).answers,
                None => vec![],
            };
            self.titles.push(AboutTitle { asked, answers });
        }
    }
}

impl AboutTitle {
    /// Asks the add-ons that haven't been asked, and drops the answers of those that are gone.
    fn load<E: Env + 'static>(&mut self, ctx: &Ctx) -> Effects {
        let Described { r#type, id, .. } = &self.asked;
        let path = ResourcePath::without_extra(META_RESOURCE_NAME, r#type, id);
        let request = AggrRequest::AllOfResource(path);
        let action = ResourcesAction::request(&request, &ctx.profile.addons);
        resources_update::<E, _>(&mut self.answers, action)
    }

    fn forget_failures(&mut self) {
        if self.answers.iter().any(|answer| view::ready(&answer.content).is_some()) {
            return;
        }
        for answer in &mut self.answers {
            if view::failed(&answer.content) {
                answer.content = None;
            }
        }
    }
}

impl<E: Env + 'static> UpdateWithCtx<E> for About {
    fn update(&mut self, msg: &Msg, ctx: &Ctx) -> Effects {
        let unchanged = Effects::default();
        match msg {
            Msg::Action(Action::Load(ActionLoad::CatalogsWithExtra(selected))) => {
                let Some(Ask { titles, again }) = About::asked(selected) else { return unchanged };
                self.replace(titles);
                if again {
                    self.titles.iter_mut().for_each(AboutTitle::forget_failures);
                }
                let loads = self.titles.iter_mut().map(|title| title.load::<E>(ctx));
                loads.fold(Effects::none(), Effects::join)
            }
            Msg::Internal(Internal::ProfileChanged) => {
                let loads = self.titles.iter_mut().map(|title| title.load::<E>(ctx));
                loads.fold(unchanged, Effects::join)
            }
            Msg::Internal(Internal::ResourceRequestResult(request, result))
                if request.path.resource == META_RESOURCE_NAME =>
            {
                let updates = self.titles.iter_mut().map(|title| {
                    let action = ResourcesAction::ResourceRequestResult { request, result };
                    resources_update::<E, _>(&mut title.answers, action)
                });
                updates.fold(unchanged, Effects::join)
            }
            _ => unchanged,
        }
    }
}

/// Lets titles into the library with the place in them, as if the account had sent them. The core only
/// has an action for a title that nobody has begun.
#[derive(Default, Clone)]
pub struct Arrivals;

const ARRIVE: &str = "arrive";

impl Arrivals {
    /// Travels as `About::load` does. Send it to `AppField::Arrivals` only.
    pub fn load(items: Vec<LibraryItem>) -> Action {
        let value = serde_json::to_string(&items).unwrap_or_default();
        let extra = vec![ExtraValue { name: ARRIVE.to_owned(), value }];
        let selected = catalogs_with_extra::Selected { r#type: None, extra };
        Action::Load(ActionLoad::CatalogsWithExtra(selected))
    }

    fn arrived(msg: &Msg) -> Option<Vec<LibraryItem>> {
        let Msg::Action(Action::Load(ActionLoad::CatalogsWithExtra(selected))) = msg else {
            return None;
        };
        let extra = selected.extra.iter().find(|extra| extra.name == ARRIVE)?;
        serde_json::from_str(&extra.value).ok()
    }
}

impl<E: Env + 'static> UpdateWithCtx<E> for Arrivals {
    fn update(&mut self, msg: &Msg, ctx: &Ctx) -> Effects {
        let (Some(items), Some(auth_key)) = (Arrivals::arrived(msg), ctx.profile.auth_key()) else {
            return Effects::none().unchanged();
        };
        let ids = items.iter().map(|item| item.id.clone()).collect();
        let request = DatastoreRequest {
            auth_key: auth_key.clone(),
            collection: LIBRARY_COLLECTION_NAME.to_owned(),
            command: DatastoreCommand::Get { ids, all: false },
        };
        Effects::msg(Msg::Internal(Internal::LibraryPullResult(request, Ok(items)))).unchanged()
    }
}
