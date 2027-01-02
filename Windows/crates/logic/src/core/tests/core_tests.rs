use super::world::*;
use crate::core::*;
use crate::queue::FilmQueue;
use crate::home::{Deck, DeckPage, DeckSide, HomeShelf, ShelfState};
use crate::library::Keeping;
use crate::player::{PlaybackSettings, PlayerReport};
use crate::shell::TitleRef;
use crate::torrents::TorrentFile;
use pplay_base::exec::{millis, run_until};
use pplay_base::signal::Effect;
use pplay_base::{Date, channel, spawn};
use rustc_hash::FxHashSet;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn url(address: &str) -> Option<Url> {
    Url::parse(address).ok()
}
fn ids(titles: &[KeptTitle]) -> Vec<&str> {
    titles.iter().map(|title| title.id.as_str()).collect()
}
fn is(found: &FxHashSet<String>, expected: &[&str]) -> bool {
    found.len() == expected.len() && expected.iter().all(|id| found.contains(*id))
}
fn moved(to: f64) -> PlayerReport {
    PlayerReport::Moved { to, of: 5400.0 }
}
fn seven() -> Poster {
    Poster { id: "tt7".into(), r#type: "movie".into(), name: "Seven".into(), poster: url("https://films.example/7.jpg"), ..Poster::default() }
}
fn listed_poster(poster: &Poster) -> Listed {
    listed(&TitleRef::from(poster), poster.shape)
}

// Accounts

#[test]
fn a_new_account_is_made_and_can_go_with_trakt() {
    with_core(async |core, world| {
        assert_eq!(core.account.peek().trakt_page, None);
        core.send(CoreCommand::SignUp { email: "viewer@example.com".into(), password: "new".into() });
        core.settle().await;
        assert_eq!(core.account.peek().state, AccountState::SignedIn);
        assert_eq!(core.account.peek().trakt_page, url("https://www.strem.io/trakt/auth/user"));
        assert!(!core.account.peek().has_trakt);

        world.set_trakt(true);
        core.send(CoreCommand::AskAboutTrakt {});
        core.settle().await;
        assert!(core.account.peek().has_trakt);
        core.send(CoreCommand::LeaveTrakt {});
        core.settle().await;
        assert!(!core.account.peek().has_trakt);
    });
}

#[test]
fn signing_in_brings_addons_and_library() {
    with_core(async |core, world| {
        assert_eq!(core.account.peek(), Account::default());
        assert!(!core.addons.peek().is_empty()); // the standard ones
        sign_in(core).await;
        assert_eq!(
            core.account.peek(),
            Account {
                state: AccountState::SignedIn,
                email: Some("viewer@example.com".into()),
                trakt_page: url("https://www.strem.io/trakt/auth/user"),
                ..Account::default()
            }
        );
        assert_eq!(core.addons.peek().iter().map(|addon| addon.name.as_str()).collect::<Vec<_>>(), ["Films"]);
        assert_eq!(core.addons.peek()[0].gives, [Gift::Rows, Gift::Details, Gift::Sources]);
        let kept = core.continue_watching.peek()[0].clone();
        assert!(is(&core.seen.peek(), &["f2"]));
        assert_eq!((kept.name.as_str(), kept.progress, kept.left), ("Film f2", 0.5, Some(60.0)));
        core.send(CoreCommand::OpenLibrary { r#type: Some("movie".into()), sort: Some(LibrarySort::Name.into()) });
        core.settle().await;
        let library = core.library.peek();
        assert_eq!(ids(&library.items), ["f2"]);
        assert_eq!((library.r#type.as_deref(), library.sort), (Some("movie"), Some(LibrarySort::Name)));
        assert_eq!(library.sorts.len(), LibrarySort::ALL.len());
        assert_eq!(world.times_forgotten(), 0);
        core.send(CoreCommand::SignOut {});
        core.settle().await;
        assert_eq!(core.account.peek().state, AccountState::Guest);
        assert_eq!(world.times_forgotten(), 1);
        assert!(core.continue_watching.peek().is_empty());
        assert_eq!(core.ended_email.peek(), None, "it was by hand");
    });
}

#[test]
fn a_wrong_password_is_explained() {
    with_core(async |core, _| {
        core.send(CoreCommand::SignIn { email: "viewer@example.com".into(), password: "wrong".into() });
        core.settle().await;
        assert_eq!(core.account.peek().state, AccountState::Guest);
        let notice = core.notice(NoticeKind::SignInFailed).unwrap();
        assert_eq!(notice, CoreNotice { kind: NoticeKind::SignInFailed, message: "Wrong password".into(), reason: Some(Reason::WrongPassword) });
        assert_eq!(notice.why_not_signed_in(false), "That password isn’t right.");
    });
}

#[test]
fn what_a_guest_kept_is_offered_to_the_account() {
    with_core(async |core, _| {
        core.run(CoreCommand::KeepTitle { title: listed_poster(&seven()) }).await.unwrap();
        core.settle().await;
        sign_in(core).await;
        assert!(core.account.peek().luggage.is_some_and(|luggage| luggage.titles == 1) && is(&core.saved.peek(), &["f2"]));
        core.send(CoreCommand::BringLuggage {});
        core.settle().await;
        assert!(core.account.peek().luggage.is_none() && is(&core.saved.peek(), &["f2", "tt7"]));
    });
}

#[test]
fn a_code_shows_where_to_approve_it() {
    with_core(async |core, _| {
        core.send(CoreCommand::RequestCode {});
        core.settle().await;
        assert_eq!(
            core.sign_in_code.peek(),
            Some(SignInCode { state: LoadState::Ready, code: Some("ABCD".into()), link: url("https://link.example/?code=ABCD") })
        );
        core.send(CoreCommand::CancelCode {});
        core.settle().await;
        assert_eq!(core.sign_in_code.peek(), None);
    });
}

#[test]
fn requests_carry_what_the_service_needs() {
    with_core(async |core, world| {
        sign_in(core).await;
        let requests = world.requests();
        let login = requests.iter().find(|request| request.url.path().ends_with("login")).unwrap();
        assert_eq!(login.method, "POST");
        assert!(login.headers.iter().any(|(name, value)| name.eq_ignore_ascii_case("content-type") && value == "application/json"));
        core.send(CoreCommand::OpenBoard {});
        core.send(CoreCommand::ShowRows { from: 0, to: 0 });
        core.settle().await;
        let requests = world.requests();
        let catalog = requests.iter().find(|request| request.url.host_str() == Some("films.example")).unwrap();
        assert!(catalog.method == "GET" && catalog.body.is_empty());
    });
}

#[test]
fn the_account_is_still_there_after_a_restart() {
    let (_turn, folder, world) = (turn(), Folder::new(), Arc::new(FakeWorld::default()));
    for launch in 1..=2 {
        let core = with_key(&folder, &world, || Ok(None));
        run_until(async move {
            start(core).await;
            if launch == 1 { sign_in(core).await }
            assert_eq!(core.account.peek().state, AccountState::SignedIn);
            assert_eq!(ids(&core.continue_watching.peek()), ["f2"]);
            core.stop().await;
        });
    }
}

/// Every file of a core that somebody signed in to, put together.
fn files(key: Option<Vec<u8>>) -> Vec<u8> {
    let (folder, world) = (Folder::new(), Arc::new(FakeWorld::default()));
    let core = with_key(&folder, &world, move || Ok(key.clone()));
    run_until(async move { start(core).await; sign_in(core).await; core.stop().await });
    std::fs::read_dir(&folder.0).unwrap().flat_map(|file| std::fs::read(file.unwrap().path()).unwrap()).collect()
}

#[test]
fn the_files_say_nothing_without_their_key() {
    let _turn = turn();
    let has = |all: &[u8], secret: &str| all.windows(secret.len()).any(|part| part == secret.as_bytes());
    let (open, sealed) = (files(None), files(Some(vec![1; 32])));
    for secret in [r#""auth":{"key":"key""#, "films.example", "Film f2"] { assert!(has(&open, secret) && !has(&sealed, secret), "{secret}") }
}

/// Such as while Windows can't open the seal yet. Nothing may be taken for damaged then.
#[test]
fn without_an_answer_about_the_key_it_waits() {
    let (_turn, folder, world, is_locked) = (turn(), Folder::new(), Arc::new(FakeWorld::default()), Arc::new(AtomicBool::new(false)));
    let core = || {
        let is_locked = is_locked.clone();
        with_key(&folder, &world, move || if is_locked.load(Ordering::SeqCst) { Err("locked".into()) } else { Ok(Some(vec![1; 32])) })
    };
    let first = core();
    run_until(async move { start(first).await; sign_in(first).await; first.stop().await });
    is_locked.store(true, Ordering::SeqCst);
    let second = core();
    run_until(start(second));
    assert_ne!(second.phase.peek(), Phase::Ready);
    is_locked.store(false, Ordering::SeqCst);
    run_until(start(second));
    assert_eq!(second.phase.peek(), Phase::Ready);
    assert_eq!(second.account.peek().state, AccountState::SignedIn);
    run_until(second.stop());
}

// The library

/// From a poster's menu, which knows no more than the list it is in.
#[test]
fn a_poster_goes_into_the_library_without_its_details() {
    with_core(async |core, _| {
        sign_in(core).await;
        assert!(is(&core.saved.peek(), &["f2"]) && core.watched.peek().is_empty() && core.gives_sources());
        core.run(CoreCommand::MarkFilms { titles: vec![listed_poster(&seven())], watched: true }).await.unwrap();
        core.settle().await;
        assert!(is(&core.watched.peek(), &["tt7"]) && is(&core.saved.peek(), &["f2"]) && is(&core.seen.peek(), &["f2", "tt7"]));
        core.run(CoreCommand::KeepTitle { title: listed_poster(&seven()) }).await.unwrap();
        core.send(CoreCommand::OpenLibrary { r#type: None, sort: Some(LibrarySort::Name.into()) });
        core.settle().await;
        assert!(is(&core.saved.peek(), &["f2", "tt7"]));
        let kept = core.library.peek().items.iter().find(|title| title.id == "tt7").unwrap().clone();
        assert!(kept.name == "Seven" && kept.poster == seven().poster && kept.is_seen() && !kept.is_begun());
        // What is there and was never begun waits.
        core.run(CoreCommand::KeepTitle { title: listed(&TitleRef::new("movie", "tt8", "Eight"), PosterShape::Poster) }).await.unwrap();
        core.settle().await;
        assert!(core.to_watch.peek()[0].id == "tt8" && !ids(&core.to_watch.peek()).contains(&"tt7"));
        for id in ["tt8", "tt7"] { core.send(CoreCommand::RemoveFromLibrary { id: Some(id.into()) }) }
        core.settle().await;
        assert!(is(&core.saved.peek(), &["f2"]));
    });
}

/// It isn't announced, so whoever wants it reads it.
#[test]
fn what_was_watched_is_read_when_it_is_wanted() {
    with_core(async |core, _| {
        assert!(core.past().await.unwrap().titles.is_empty());
        sign_in(core).await;
        core.run(CoreCommand::MarkFilms { titles: vec![listed(&TitleRef::new("movie", "tt7", "Seven"), PosterShape::Poster)], watched: true }).await.unwrap();
        let past = core.past().await.unwrap();
        assert!(past.films == 1 && past.series == 0 && past.titles.len() == 1);
        assert!(past.titles[0].title.id == "tt7" && past.titles[0].title.watched);
        assert_eq!(core.known().await.unwrap().len(), 2);
    });
}

// What happens in the background

/// A film can lie over the page that would say it.
#[test]
fn what_matters_waits_until_it_was_read() {
    let core = with_key(&Folder::new(), &Arc::new(FakeWorld::default()), || Ok(None));
    let say = |kind: NoticeKind, message: &str| core.receive(CoreNotice { kind, message: message.into(), reason: None });
    let kinds = || core.notices.peek().iter().map(|notice| notice.kind).collect::<Vec<_>>();
    say(NoticeKind::AddonsNotSent, "");
    say(NoticeKind::NotStored, "Full");
    say(NoticeKind::ProgressNotSent, "");
    say(NoticeKind::LibraryNotLoaded, "");
    say(NoticeKind::SignInFailed, "Wrong password");
    assert_eq!(kinds(), [NoticeKind::NotStored, NoticeKind::AddonsNotSent, NoticeKind::SignInFailed]);
    // The sign-in page only takes its own.
    core.drop_notice(NoticeKind::SignInFailed);
    assert_eq!(kinds(), [NoticeKind::NotStored, NoticeKind::AddonsNotSent]);
    // The last one of a kind says what holds now.
    say(NoticeKind::Other, "One");
    say(NoticeKind::Other, "Another");
    assert_eq!(core.notices.peek().iter().map(|notice| notice.message.as_str()).collect::<Vec<_>>(), ["Full", "", "Another"]);

    core.drop_notice(NoticeKind::NotStored);
    say(NoticeKind::NotStored, "Still full");
    assert_eq!(core.notice(NoticeKind::NotStored), None, "It was said a moment ago");
    *core.now.borrow_mut() = Rc::new(|| Date::now() + 2.0 * 3600.0);
    say(NoticeKind::NotStored, "Still full");
    assert_eq!(core.notices.peek()[0].message, "Still full");
}

/// It goes into a log that people send on.
#[test]
fn what_cant_be_read_is_named_without_what_stands_there() {
    #[derive(serde::Deserialize)]
    #[expect(dead_code, reason = "only read")]
    struct Row { items: Vec<Item> }
    #[derive(serde::Deserialize)]
    #[expect(dead_code, reason = "only read")]
    struct Item { length: i64 }
    let place = |json: &str| place_of_error::<Vec<Row>>(json.as_bytes());
    assert_eq!(place(r#"[{"items": [{"length": 1}, {"length": "Kestrel Station"}]}]"#), "no i64 at 0.items.1.length");
    assert_eq!(place(r#"[{"items": [{"size": "Kestrel Station"}]}]"#), "no length at 0.items.0");
}

#[test]
fn a_long_film_is_followed_by_a_refresh() {
    with_core(async |core, world| {
        sign_in(core).await;
        let asked = || world.requests().iter().filter(|request| request.url.path().ends_with("addonCollectionGet")).count();
        core.refresh();
        core.settle().await;
        let before = asked();
        *core.now.borrow_mut() = Rc::new(|| Date::now() + 30.0);
        core.returned();
        core.settle().await;
        assert_eq!(asked(), before);
        *core.now.borrow_mut() = Rc::new(|| Date::now() + 2.0 * 3600.0);
        core.returned();
        core.settle().await;
        assert_eq!(asked(), before + 1);
    });
}

#[test]
fn what_stays_the_same_is_not_drawn_again() {
    with_core(async |core, world| {
        sign_in(core).await;
        let drawn = Rc::new(Cell::new(0));
        let count = drawn.clone();
        let _page = Effect::new(move || {
            let _ = (core.account.get(), core.addons.get(), core.library.get(), core.continue_watching.get(), core.board.get(), core.playback.get());
            count.set(count.get() + 1);
        });
        let before = world.requests().len();
        core.refresh();
        core.settle().await;
        assert!(world.requests().len() > before);
        assert_eq!(drawn.get(), 1);
    });
}

// Lists

#[test]
fn rows_load_when_they_are_shown() {
    with_core(async |core, _| {
        sign_in(core).await;
        core.send(CoreCommand::OpenBoard {});
        core.settle().await;
        assert_eq!(core.board.peek().iter().map(|row| row.state).collect::<Vec<_>>(), [LoadState::Waiting]);
        core.send(CoreCommand::ShowRows { from: 0, to: 0 });
        core.settle().await;
        let row = core.board.peek()[0].clone();
        assert_eq!((row.id.as_str(), row.items.len()), ("example.films/movie/top", 1));
        assert_eq!((row.items[0].name.as_str(), &row.items[0].poster), ("Film f1", &url("https://films.example/f1.jpg")));
        assert_eq!(row.items[0].genres, ["Drama"]);
    });
}

#[test]
fn titles_are_described_without_opening_them() {
    with_core(async |core, _| {
        sign_in(core).await;
        core.send(CoreCommand::Describe {
            titles: vec![described("series", "s1", Some("s1:1:1")), described("movie", "f1", None), described("movie", "gone", None)],
        });
        core.settle().await;
        let about = core.about.peek();
        assert_eq!(
            about.iter().map(|about| (about.id.as_str(), about.state)).collect::<Vec<_>>(),
            [("s1", LoadState::Ready), ("f1", LoadState::Ready), ("gone", LoadState::Failed)]
        );
        assert_eq!(core.title.peek(), None);
        assert_eq!(about[0].seasons, Some(1));
        assert_eq!(
            about[0].video,
            Some(AboutVideo {
                id: "s1:1:1".into(),
                title: "Pilot".into(),
                season: Some(1),
                episode: Some(1),
                thumbnail: url("https://films.example/s1-1.jpg")
            })
        );
        assert!(about[1].background == url("https://films.example/f1-wide.jpg") && about[1].video.is_none());

        let add = |id: Option<&str>| core.run(CoreCommand::AddToLibrary { id: id.map(str::to_owned) });
        add(Some("f1")).await.unwrap();
        core.settle().await;
        assert_eq!(core.about.peek().iter().map(|about| about.in_library).collect::<Vec<_>>(), [false, true, false]);
        assert!(add(Some("gone")).await.is_err());
        assert!(add(None).await.is_err());
    });
}

#[test]
fn titles_are_found() {
    with_core(async |core, _| {
        sign_in(core).await;
        core.send(CoreCommand::Search { text: "film".into() });
        core.settle().await;
        let search = core.search.peek().unwrap();
        assert_eq!((search.text.as_str(), search.state, search.rows.len()), ("film", LoadState::Ready, 1));
        assert_eq!((search.rows[0].id.as_str(), search.rows[0].items[0].id.as_str()), ("example.films/movie/top", "f1"));
        core.send(CoreCommand::CloseSearch {});

        core.send(CoreCommand::OpenDiscover { choice: None });
        core.settle().await;
        assert_eq!(core.search.peek(), None);
        let discover = core.discover.peek().unwrap();
        assert_eq!(discover.types.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["movie"]);
        assert_eq!(discover.catalogues.iter().map(|one| one.addon.as_deref()).collect::<Vec<_>>(), [Some("Films")]);
        assert!(discover.items.len() == 1 && discover.items[0].id == "f1" && discover.has_more);
        let genres = &discover.filters[0];
        assert_eq!(genres.options.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["", "Drama"]);
        core.send(CoreCommand::OpenDiscover { choice: Some(genres.options[1].id.clone()) });
        core.settle().await;
        assert_eq!(core.discover.peek().unwrap().filters[0].options.iter().map(|one| one.selected).collect::<Vec<_>>(), [false, true]);
        core.send(CoreCommand::CloseDiscover {});

        core.send(CoreCommand::OpenCalendar { year: Some(2020), month: Some(1) });
        core.settle().await;
        assert_eq!(core.discover.peek(), None);
        let month = core.calendar.peek().unwrap();
        assert_eq!((month.year, month.month), (2020, 1));
        assert_eq!((month.episodes[0].title.as_str(), month.episodes[0].episode_name.as_deref()), ("f2", Some("Pilot")));
        assert_eq!(month.episodes[0].released, Date::from_1970(1_577_836_800.0));
        core.send(CoreCommand::CloseCalendar {});
        core.settle().await;
        assert_eq!(core.calendar.peek(), None);
    });
}

#[test]
fn a_series_has_dated_episodes() {
    with_core(async |core, _| {
        sign_in(core).await;
        open(core, "series", "s1").await;
        let episode = || core.title.peek().unwrap().details.as_ref().unwrap().videos[0].clone();
        assert_eq!(episode().number().as_deref(), Some("S1 E1"));
        assert_eq!(episode().released, Some(Date::from_1970(1_577_836_800.0)));
        core.send(CoreCommand::SetWatched { watched: true, video: Some(episode().id), season: None });
        core.settle().await;
        assert!(episode().watched);
    });
}

// Playing

#[test]
fn a_download_comes_in_and_keeps_its_place() {
    with_core(async |core, _| {
        sign_in(core).await;
        open(core, "movie", "f1").await;
        let source = source("Link", core);
        let found = core.resolve(&source.id).await.unwrap();
        assert_eq!(core.playback.peek(), None);
        assert_eq!((found.file.as_deref(), found.size), (Some("f1.mkv"), Some(5_000_000_000)));
        assert_eq!(found.playback.url, url("https://cdn.example/f1.mkv"));
        assert_eq!(found.playback.subtitles.len(), 1);
        assert!(core.run(CoreCommand::Resolve { source: "gone".into() }).await.is_err());

        core.send(CoreCommand::CloseTitle {});
        core.settle().await;
        core.run(CoreCommand::PlaySaved { source: source.id, saved: found.saved.clone() }).await.unwrap();
        assert_eq!(core.playback.peek().unwrap().url, found.playback.url);
        core.send(CoreCommand::ClosePlayer {});
    });
}

#[test]
fn a_source_plays_and_its_place_reaches_the_account() {
    with_core(async |core, world| {
        sign_in(core).await;
        open(core, "movie", "f1").await;
        let title = core.title.peek().unwrap();
        let details = title.details.as_ref().unwrap();
        assert_eq!((details.rating.as_deref(), details.left), (Some("8.1"), None));
        assert_eq!(details.trailer, url("https://www.youtube.com/watch?v=trailer1"));
        let link = source("Link", core);
        assert_eq!((link.file.as_deref(), link.size), (Some("f1.mkv"), Some(5_000_000_000)));
        let watching = Watching::start(&link, None, core).await.unwrap().unwrap();
        core.settle().await;
        let item = &watching.item;
        assert_eq!((Some(item.url.clone()), item.title.as_str()), (url("https://cdn.example/f1.mkv"), "Film f1"));
        assert_eq!(item.headers.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect::<Vec<_>>(), [("Referer", "https://films.example")]);
        assert_eq!(item.subtitles.iter().map(|one| one.language.as_str()).collect::<Vec<_>>(), ["eng"]);
        watching.report(moved(0.0));
        watching.report(moved(1800.0));
        watching.report(PlayerReport::Paused(true));
        core.settle().await;
        assert_eq!(world.place("f1"), Some(1_800_000));
        watching.report(PlayerReport::Paused(false));
        watching.report(moved(1801.0));
        watching.close();
        core.settle().await;
        assert_eq!(world.place("f1"), Some(1_801_000));
        assert_eq!(core.playback.peek(), None);
        assert_eq!(ids(&core.continue_watching.peek()), ["f1", "f2"]);

        let again = Watching::start(&link, None, core).await.unwrap().unwrap();
        assert_eq!(again.item.start, 1801.0 - PlaybackSettings::goes_back() as f64);
        again.close();
    });
}

#[test]
fn a_torrent_goes_to_the_player_by_its_hash() {
    with_core(async |core, _| {
        let watching = watch("Torrent", core).await;
        let magnet = watching.item.magnet.as_ref().unwrap();
        assert_eq!((magnet.hash(), magnet.file), ("0123456789abcdef0123456789abcdef01234567", Some(2)));
        assert_eq!(magnet.trackers, ["udp://tracker.example:80"]);
        assert!(watching.item.keeps_title);
        let site = source("Site", core);
        assert_eq!((site.kind, &site.page), (SourceKind::Page, &url("https://site.example/watch")));
        assert!(Watching::start(&site, None, core).await.is_err());
    });
}

#[test]
fn another_video_of_a_torrent_does_not_count() {
    with_core(async |core, world| {
        let watching = watch("Torrent", core).await;
        let video = |index: i64| TorrentFile { index, name: format!("{index}.mkv"), path: format!("{index}.mkv"), length: 1 };
        // Not the number that the add-on gave, but what the player found.
        watching.plays(&video(4));
        watching.report(moved(600.0));
        watching.plays(&video(3));
        watching.report(moved(100.0));
        core.settle().await;
        assert_eq!(core.playback.peek(), None);
        assert_eq!(world.place("f1"), Some(600_000));
        watching.plays(&video(4));
        watching.report(moved(604.0));
        core.settle().await;
        assert!(core.playback.peek().is_some());
        // Players tell their place several times a second.
        watching.report(moved(605.0));
        watching.close();
        core.settle().await;
        assert_eq!(world.place("f1"), Some(605_000));
    });
}

#[test]
fn a_film_can_be_played_again_after_its_end() {
    with_core(async |core, world| {
        let watching = watch("Link", core).await;
        watching.report(moved(0.0));
        // The core takes nothing for finished that hasn't played at all.
        watching.report(moved(1.0));
        watching.report(moved(5399.0));
        watching.report(PlayerReport::Ended);
        core.settle().await;
        assert_eq!(core.playback.peek(), None);
        assert_eq!(world.place("f1"), Some(0));
        watching.report(moved(10.0));
        watching.report(PlayerReport::Paused(true));
        core.settle().await;
        assert!(core.playback.peek().is_some());
        assert_eq!(world.place("f1"), Some(10_000));
        watching.close();
    });
}

/// The film can be in the small window while another title is open.
#[test]
fn a_source_that_is_gone_leaves_the_film_going() {
    with_core(async |core, world| {
        let watching = watch("Link", core).await;
        watching.report(moved(0.0));
        watching.report(moved(1.0));
        core.send(CoreCommand::CloseTitle {});
        assert!(Watching::start(&Source { id: "gone".into(), ..Source::default() }, None, core).await.is_err());
        watching.report(moved(1200.0));
        watching.report(moved(1201.0));
        watching.close();
        core.settle().await;
        assert_eq!(world.place("f1"), Some(1_201_000));
    });
}

#[test]
fn leaving_during_the_credits_finishes_the_film() {
    with_core(async |core, world| {
        let watching = watch("Link", core).await;
        assert!(Watching::current().is_some_and(|current| Rc::ptr_eq(&current, &watching)));
        watching.report(moved(3000.0));
        watching.report(moved(3001.0));
        watching.report(PlayerReport::Paused(true));
        watching.left();
        core.settle().await;
        assert!(core.playback.peek().is_some());
        watching.report(moved(5000.0));
        watching.left();
        watching.report(moved(5000.0));
        core.settle().await;
        assert_eq!(core.playback.peek(), None);
        assert_eq!(world.place("f1"), Some(0));
        // Back in the app, the rest of the credits play.
        watching.report(PlayerReport::Paused(false));
        watching.report(moved(5001.0));
        core.settle().await;
        assert!(core.playback.peek().is_some());
        watching.close();
    });
}

#[test]
fn only_one_source_starts_at_a_time() {
    with_core(async |core, _| {
        watch("Link", core).await.close();
        let link = source("Link", core);
        let (sender, mut started) = channel();
        for _ in 0..2 {
            let (link, sender) = (link.clone(), sender.clone());
            spawn(async move {
                let watching = Watching::start(&link, None, core).await.unwrap();
                sender.send(watching.is_some());
                if let Some(watching) = watching { watching.close() }
            });
        }
        drop(sender);
        let (one, two) = (started.next().await.unwrap(), started.next().await.unwrap());
        assert!(one != two);
    });
}

// Add-ons

#[test]
fn an_addon_is_found_before_it_is_added() {
    with_core(async |core, _| {
        core.send(CoreCommand::FindAddon { url: "films.example".into() });
        core.settle().await;
        let found = core.addon_found.peek().unwrap();
        assert!(found.state == LoadState::Ready && found.addon.is_some_and(|addon| addon.name == "Films") && !found.installed);
        core.send(CoreCommand::InstallAddon {});
        core.settle().await;
        assert!(core.addon_found.peek().unwrap().installed);
        assert_eq!(core.addons.peek().last().unwrap().name, "Films");
        assert!(core.run(CoreCommand::FindAddon { url: "hello".into() }).await.is_err());
    });
}

#[test]
fn addons_come_from_a_list() {
    with_core(async |core, _| {
        sign_in(core).await;
        core.run(CoreCommand::OpenShop { list: None }).await.unwrap();
        core.settle().await;
        let shop = core.shop.peek().unwrap();
        assert_eq!(shop.state, LoadState::Ready);
        assert_eq!(shop.items.iter().map(|item| (item.addon.name.as_str(), item.installed)).collect::<Vec<_>>(), [("Films", true), ("Others", false)]);
        assert!(shop.lists.len() == 1 && shop.lists[0].name == "community" && shop.lists[0].selected);
        core.run(CoreCommand::OpenShop { list: Some(shop.lists[0].id.clone()) }).await.unwrap();
        assert!(core.run(CoreCommand::OpenShop { list: Some("gone".into()) }).await.is_err());
        core.send(CoreCommand::CloseShop {});
        core.settle().await;
        assert_eq!(core.shop.peek(), None);
    });
}

#[test]
fn a_bad_picture_address_loses_only_the_picture() {
    for text in [
        r#"{"id": "1", "title": "A", "thumbnail": "", "watched": false, "upcoming": false}"#,
        r#"{"id": "1", "title": "A", "thumbnail": null, "watched": false, "upcoming": false}"#,
        r#"{"id": "1", "title": "A", "watched": false, "upcoming": false}"#,
    ] {
        let shown: Episode = serde_json::from_str(text).unwrap();
        assert!(shown.thumbnail.is_none() && shown.title == "A");
    }
}

// What Home and the library make of it

#[test]
fn home_stays_as_it_is_under_a_film() {
    with_core(async |core, _| {
        let folder = Folder::new();
        let shelf: &HomeShelf = Box::leak(Box::new(HomeShelf::with(folder.0.join("Home.json"))));
        shelf.follow(core);
        shelf.cover(true);
        sign_in(core).await;
        // It looks a moment after something changed.
        millis(200).await;
        assert_eq!(ids(&core.continue_watching.peek()), ["f2"]);
        assert!(shelf.part(None).kept.peek().is_empty());
        shelf.cover(false);
        assert_eq!(shelf.part(None).kept.peek().iter().map(|kept| kept.title.id.clone()).collect::<Vec<_>>(), ["f2"]);
        // The next launch opens with it.
        millis(1500).await;
        let next = HomeShelf::with(folder.0.join("Home.json"));
        assert_eq!(next.part(None).kept.peek()[0].title, shelf.part(None).kept.peek()[0].title);
        assert_eq!(next.state.peek(), ShelfState::Showing);
    })
}

#[test]
fn what_a_menu_did_can_be_taken_back() {
    with_core(async |core, _| {
        sign_in(core).await;
        let keeping = Keeping::shared();
        keeping.keep(listed_poster(&seven()), None, Duration::ZERO, None, core);
        core.settle().await;
        assert!(core.saved.peek().contains("tt7"));
        keeping.undo(core);
        core.settle().await;
        assert!(!core.saved.peek().contains("tt7") && keeping.note.peek().now().is_none());

        let queue: &FilmQueue = Box::leak(Box::default());
        let film = |id: &str| TitleRef::new("movie", id, id);
        keeping.queue(vec![film("1"), film("2"), film("3")], queue, core);
        keeping.unqueue(&["1", "3"].map(str::to_owned).into_iter().collect(), queue, core);
        assert_eq!(*queue.films(), [film("2")]);
        keeping.undo(core);
        assert_eq!(*queue.films(), [film("1"), film("2"), film("3")]);

        // Out of sight at once, and really gone only when something else happens.
        keeping.unlist(core.continue_watching.peek()[0].listed(), core);
        assert!(is(&keeping.forgetting.peek(), &["f2"]));
        core.settle().await;
        assert_eq!(ids(&core.continue_watching.peek()), ["f2"]);
        keeping.settle(core);
        core.settle().await;
        assert!(core.continue_watching.peek().is_empty() && keeping.forgetting.peek().is_empty());
    })
}

#[test]
fn a_card_that_was_kept_can_come_back() {
    with_core(async |core, _| {
        sign_in(core).await;
        let page = DeckPage::new(core);
        page.deck.set(Deck::new((0..5).map(|place| Poster { id: format!("tt{place}7"), ..seven() }).collect()));
        assert!(page.take(DeckSide::Right) && !page.take(DeckSide::Left));
        core.settle().await;
        assert!(core.saved.peek().contains("tt07") && !core.saved.peek().contains("tt17"));
        assert_eq!(page.flying.peek().len(), 2);
        millis(400).await;
        assert!(page.flying.peek().is_empty());
        page.undo();
        page.undo();
        core.settle().await;
        assert!(!core.saved.peek().contains("tt07"));
        assert_eq!(page.back.peek().map(|back| (back.title.id, back.side)), Some(("tt07".into(), DeckSide::Right)));
        assert_eq!(page.deck.peek().left().len(), 5);
    })
}
