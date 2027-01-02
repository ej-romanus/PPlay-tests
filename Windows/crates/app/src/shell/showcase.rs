//! Opens one page at the start, to look at it without touching anything: `-show appearance`, `-show search/night`, `-show title/movie/tt1254207`,
//! `-show list/9100`. `-panel picture` opens that panel once a film plays, and `-pause YES` pauses it. `-down 4000` moves down the page by that
//! much, a screen at a time. See `scripts/demo` and `desktop/demo_pictures.rs`.

use crate::prelude::*;

#[track_caller]
pub fn showcase(page: El) -> El {
    page.task(|| async { if let Some(page) = Settings::text("show") { show(&page).await } })
}

pub async fn show(page: &str) {
    while Core::shared().phase.peek() != Phase::Ready || !Demo::shared().has_viewer.peek() { millis(30).await }
    let places = Places::shared();
    // Ids can have slashes in them.
    let parts: Vec<&str> = page.splitn(3, '/').collect();
    let part = |at: usize| parts.get(at).copied().unwrap_or_default();
    match part(0) {
        "home" => places.choose_only(None),
        "series" => places.choose_only(Some(HomeKind::Series)),
        "films" => places.choose_only(Some(HomeKind::Films)),
        "library" => places.show(Place::Library),
        "past" => places.open_past(),
        // `year/2` shows the third page of it. The demo's titles were watched up to yesterday.
        "year" => places.open_year(pplay_base::dates::Calendar::viewers().year(Date::now())),
        // With "-queue YES" there is something in it, also on Home and in the player.
        "queue" => places.open_queue(),
        "person" if parts.len() > 2 => places.open_person(Person { id: part(1).into(), name: part(2).replace('_', " "), picture: None, about: Some("Made-up actor and director (born 1984)".into()) }),
        "list" if parts.len() > 1 => { places.show(Place::Search); places.push(PageStep::List(TitleList { path: format!("lists/{}", part(1)), ..TitleList::default() })) }
        "search" if parts.len() > 1 => places.search(&parts[1..].join("/").replace('_', " ")),
        "search" => places.show(Place::Search),
        // Home without a connection, with something on the device.
        "offline" => { seconds(1.0).await; Core::shared().pretend_offline() }
        "discover" => places.open_discover(None),
        "calendar" => places.show(Place::Calendar),
        "downloads" => places.open(SettingsStep::Downloads),
        "settings" => { places.settings.set(vec![]); places.show(Place::Settings) }
        "anime" => open_below(SettingsStep::Subtitles, SettingsStep::AnimeSubtitles),
        "letters" => open_below(SettingsStep::Subtitles, SettingsStep::Letters),
        "shop" => { places.open(SettingsStep::Addons); places.addons.set(vec![SettingsStep::Shop]) }
        "title" if parts.len() > 2 => places.open_title(TitleRef::new(part(1), part(2), "")),
        // The best source of a film, or of the first episode that is left of a series.
        "play" if parts.len() > 2 => Stage::shared().play(&named(TitleRef::new(part(1), part(2), "")).await, PlayWishes::default(), Core::shared()),
        "add" => places.add_addon(None),
        "deck" => places.open_deck(),
        name => if let Some(step) = step(name) { places.open(step) } else { log::warn!("there is no page “{name}”") },
    }
}

/// With its name, as a page would hand it on.
async fn named(title: TitleRef) -> TitleRef {
    let core = Core::shared();
    core.send(CoreCommand::OpenTitle { r#type: title.r#type.clone(), id: title.id.clone(), video: None });
    loop {
        let name = core.title.peek_with(|open| open.as_ref().filter(|open| open.id == title.id).and_then(|open| open.details.as_ref()).map(|details| details.name.clone()));
        if let Some(name) = name { return TitleRef { name, ..title } }
        millis(30).await;
    }
}

fn open_below(first: SettingsStep, then: SettingsStep) { let places = Places::shared(); places.open(first); places.settings.update(|steps| steps.push(then)) }

fn step(name: &str) -> Option<SettingsStep> {
    Some(match name {
        "appearance" => SettingsStep::Appearance, "playback" => SettingsStep::Playback, "buttons" => SettingsStep::Buttons, "languages" => SettingsStep::Languages,
        "picture" => SettingsStep::Picture, "sound" => SettingsStep::Sound, "subtitles" => SettingsStep::Subtitles, "addons" => SettingsStep::Addons,
        "account" => SettingsStep::Account, "letterboxd" => SettingsStep::Letterboxd, "letterboxdfilms" => SettingsStep::LetterboxdFilms, "homerows" => SettingsStep::HomeRows,
        "copy" => SettingsStep::Copy, "tips" => SettingsStep::Tips, "version" => SettingsStep::Version, "share" => SettingsStep::Share, "ratings" => SettingsStep::Ratings,
        "notices" => SettingsStep::Notices, "widgets" => SettingsStep::Widgets, "shaders" => SettingsStep::Shaders, "hdrframes" => SettingsStep::HdrFrames,
        "link" => SettingsStep::Link, "acknowledgements" => SettingsStep::Acknowledgements,
        _ => return None,
    })
}
