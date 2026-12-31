//! The add-ons that are there, and those that could be.

use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Addon<'a> {
    /// The address it was added from. It can hold a key, so it is never logged.
    pub(super) url: &'a Url,
    pub(super) name: &'a str,
    pub(super) version: String,
    pub(super) description: Option<&'a str>,
    pub(super) logo: Option<&'a Url>,
    pub(super) types: &'a [String],
    /// Comes with the account and can't be removed.
    pub(super) fixed: bool,
    /// Has settings on a page of its own.
    pub(super) configurable: bool,
    /// Does nothing until those settings are filled in.
    pub(super) must_configure: bool,
    pub(super) gives: Vec<Gift>,
    /// Every account begins with it.
    pub(super) official: bool,
    /// What it calls itself. Two with other settings have the same.
    pub(super) manifest_id: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Gift {
    Rows,
    Details,
    Sources,
    Subtitles,
}

pub(super) fn gives(about: &Manifest) -> Vec<Gift> {
    let offers = |name: &str| about.resources.iter().any(|resource| resource.name() == name);
    // As the board counts them: a catalogue that has to be asked something is no row, such as one
    // that only answers searches.
    let has_rows = about.catalogs.iter().any(|catalog| catalog.is_extra_supported(&[]));
    let gifts = [
        (has_rows, Gift::Rows),
        (offers(META_RESOURCE_NAME), Gift::Details),
        (offers(STREAM_RESOURCE_NAME), Gift::Sources),
        (offers(SUBTITLES_RESOURCE_NAME), Gift::Subtitles),
    ];
    gifts.into_iter().filter(|(given, _)| *given).map(|(_, gift)| gift).collect()
}

impl<'a> From<&'a Descriptor> for Addon<'a> {
    fn from(addon: &'a Descriptor) -> Self {
        let about = &addon.manifest;
        Addon {
            url: &addon.transport_url,
            name: &about.name,
            version: about.version.to_string(),
            description: about.description.as_deref(),
            logo: about.logo.as_ref(),
            types: &about.types,
            fixed: addon.flags.protected,
            configurable: about.behavior_hints.configurable,
            must_configure: about.behavior_hints.configuration_required,
            gives: gives(about),
            official: OFFICIAL_ADDONS.iter().any(|one| one.transport_url == addon.transport_url),
            manifest_id: &about.id,
        }
    }
}

pub(crate) fn addon_at<'a>(ctx: &'a Ctx, url: &Url) -> Option<&'a Descriptor> {
    ctx.profile.addons.iter().find(|addon| addon.transport_url == *url)
}

/// Every account has one for a server that PPlay doesn't have. It stays there, for the apps that do.
pub(super) fn addons(app: &App) -> Vec<Addon<'_>> {
    let is_local =
        |addon: &&Descriptor| addon.transport_url.origin() == STREAMING_SERVER_URL.origin();
    app.ctx.profile.addons.iter().filter(|addon| !is_local(addon)).map(Addon::from).collect()
}

/// An add-on looked up by its address, before it is added.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AddonFound<'a> {
    pub(super) url: &'a Url,
    pub(super) state: State,
    pub(super) problem: Option<String>,
    pub(super) addon: Option<Addon<'a>>,
    pub(super) installed: bool,
}

pub(super) fn addon_found(app: &App) -> Option<AddonFound<'_>> {
    let url = &app.addon.selected.as_ref()?.transport_url;
    let content = app.addon.remote_addon.as_ref().map(|addon| &addon.content);
    let (state, problem) = match content {
        None | Some(Loadable::Loading) => (State::Loading, None),
        Some(Loadable::Ready(_)) => (State::Ready, None),
        Some(Loadable::Err(error)) => (State::Failed, Some(explain(error))),
    };
    Some(AddonFound {
        url,
        state,
        problem,
        addon: content.and_then(|content| content.ready()).map(Addon::from),
        installed: addon_at(&app.ctx, url).is_some(),
    })
}

/// Add-ons that can be added, one list at a time.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Shop<'a> {
    pub(super) lists: Vec<Choice<'a>>,
    pub(super) state: State,
    pub(super) problem: Option<String>,
    pub(super) items: Vec<ShopItem<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ShopItem<'a> {
    pub(super) addon: Addon<'a>,
    pub(super) installed: bool,
}

/// The longest list there is, and what it holds of every type.
pub(super) const COMMUNITY: &str = "community";
pub(super) const EVERY_TYPE: &str = "all";

/// The lists of add-ons that the viewer's own add-ons have. One is mostly there once for each type,
/// and then only the one with every type counts.
pub(super) fn shelves(app: &App) -> Vec<(&str, &Descriptor, ResourceRequest)> {
    let lists = app
        .ctx
        .profile
        .addons
        .iter()
        .flat_map(|addon| addon.manifest.addon_catalogs.iter().map(move |list| (addon, list)));
    let mut lists: Vec<_> = lists.filter(|(_, list)| list.is_extra_supported(&[])).collect();
    lists.sort_by_key(|(_, list)| (list.id != COMMUNITY, list.r#type != EVERY_TYPE));
    let mut seen = HashSet::new();
    lists.retain(|(addon, list)| seen.insert((&addon.transport_url, &list.id)));
    let shelves = lists.into_iter().map(|(addon, list)| {
        let path = ResourcePath::without_extra(ADDONS_RESOURCE_NAME, &list.r#type, &list.id);
        let request = ResourceRequest { base: addon.transport_url.clone(), path };
        (list.name.as_deref().unwrap_or(&list.id), addon, request)
    });
    shelves.collect()
}

pub(crate) fn find_shelf(app: &App, id: Option<&str>) -> Option<ResourceRequest> {
    let mut shelves = shelves(app).into_iter().map(|(_, _, request)| request);
    shelves.find(|request| id.is_none_or(|id| choice_id(request) == id))
}

pub(super) fn shop(app: &App) -> Option<Shop<'_>> {
    let selected = &app.shop.selected.as_ref()?.request;
    let lists = shelves(app).into_iter().map(|(name, addon, request)| Choice {
        id: choice_id(&request),
        name,
        addon: Some(addon.manifest.name.as_str()),
        selected: request == *selected,
    });
    let pages = &app.shop.catalog;
    let (state, problem) = pages.first().map_or((State::Empty, None), |it| state(&it.content));
    let mut seen = HashSet::new();
    let items = pages.iter().filter_map(|page| ready(&page.content)).flatten();
    let items = items.filter(|addon| {
        !addon.manifest.behavior_hints.adult
            && can_be_asked(&addon.transport_url)
            && addon.transport_url.origin() != STREAMING_SERVER_URL.origin()
            && seen.insert(&addon.transport_url)
    });
    let items = items.map(|addon| ShopItem {
        addon: addon.into(),
        installed: addon_at(&app.ctx, &addon.transport_url).is_some(),
    });
    Some(Shop { lists: lists.collect(), state, problem, items: items.collect() })
}
