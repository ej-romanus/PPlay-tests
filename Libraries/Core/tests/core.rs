//! The core as the app uses it: commands in, views out.

mod fake;

use std::fs;

use fake::*;
use pplay_core::{Core, NoticeKind, Reason, View};
use serde_json::{json, Value};

// Account

#[test]
fn a_guest_starts_with_the_standard_addons() {
    let test = Test::start();
    assert_eq!(test.view(View::Account)["state"], "guest");
    assert!(test.names(View::Addons).contains(&"Cinemeta".to_owned()));
    test.send(json!({ "refresh": {} }));
    test.send(json!({ "sync": {} }));
    assert_eq!(test.notices(), []);
    assert!(test.fake.sent("api.strem.io").is_empty(), "a guest has nothing to ask the account");
}

#[test]
fn signing_in_loads_addons_and_library() {
    let test = Test::start();
    test.fake
        .world()
        .library
        .insert("f1".into(), kept("f1", "movie", "Film f1", "f1", 600_000, 5_400_000));
    test.try_send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }))
        .unwrap();
    test.settle();

    let account = test.view(View::Account);
    assert_eq!(
        account,
        json!({
            "state": "signedIn", "email": "viewer@example.com",
            "addonsFailed": false, "libraryFailed": false,
            "hasTrakt": false, "traktPage": "https://www.strem.io/trakt/auth/user",
            "luggage": null,
        })
    );
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    let watching = test.view(View::ContinueWatching);
    assert_eq!(watching[0]["id"], "f1");
    assert_eq!(watching[0]["video"], "f1");
    assert!((watching[0]["progress"].as_f64().unwrap() - 0.1111).abs() < 0.001);
    assert_eq!(watching[0]["left"], 4_800.0);
    assert_eq!(test.notices(), []);
    let changed = test.fake.world().changed;
    for view in [View::Account, View::Addons, View::ContinueWatching, View::Library] {
        assert_ne!(changed & view.bit(), 0, "{view:?}");
    }

    let test = test.restart();
    assert_eq!(test.view(View::Account)["state"], "signedIn");
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    assert_eq!(test.view(View::ContinueWatching)[0]["id"], "f1");
}

#[test]
fn a_wrong_password_is_explained() {
    let test = Test::start();
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": "wrong" } }));
    assert_eq!(test.view(View::Account)["state"], "guest");
    let notices = test.fake.world().notices.clone();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].kind, NoticeKind::SignInFailed);
    assert_eq!(notices[0].message, "Wrong password");
    assert_eq!(notices[0].reason, Some(Reason::WrongPassword));
}

#[test]
fn a_new_account_is_made_and_signed_in_to() {
    let test = Test::start();
    test.send(json!({ "signUp": { "email": "taken@example.com", "password": "new" } }));
    assert_eq!(test.view(View::Account)["state"], "guest");
    let notices = std::mem::take(&mut test.fake.world().notices);
    assert_eq!(notices[0].kind, NoticeKind::SignInFailed);
    assert_eq!(notices[0].message, "Email already registered");
    assert_eq!(notices[0].reason, Some(Reason::EmailTaken));

    test.send(json!({ "signUp": { "email": "viewer@example.com", "password": "new" } }));
    assert_eq!(test.view(View::Account)["state"], "signedIn");
    assert_eq!(test.notices(), []);
    let sent = test.fake.sent("api/register").pop().unwrap();
    assert_eq!(sent["email"], "viewer@example.com");
    assert_eq!(
        sent["gdpr_consent"],
        json!({ "tos": true, "privacy": true, "marketing": false, "from": "pplay" })
    );
}

#[test]
fn trakt_hears_what_plays_only_once_it_is_connected() {
    let test = Test::signed_in();
    let watch = || {
        test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
        test.send(json!({ "play": { "source": test.source("4K") } }));
        test.send(json!({ "paused": { "paused": false } }));
        test.send(json!({ "played": { "position": 60.0, "length": 5400.0 } }));
        test.send(json!({ "paused": { "paused": true } }));
        test.send(json!({ "paused": { "paused": false } }));
        test.send(json!({ "closePlayer": {} }));
    };
    watch();
    assert!(test.fake.sent("api/events").is_empty(), "nobody asked for it");
    assert_eq!(test.view(View::Account)["hasTrakt"], false);

    test.fake.world().trakt = true;
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.view(View::Account)["hasTrakt"], true);
    watch();
    let sent = test.fake.sent("api/events");
    let events: Vec<_> = sent.iter().flat_map(|body| body["events"].as_array().unwrap()).collect();
    let playing = events.iter().find(|event| event["eventName"] == "playerPlaying").unwrap();
    assert_eq!(playing["player"]["libItemID"], "f1");
    assert_eq!(playing["player"]["libItemType"], "movie");
    assert!(events.iter().any(|event| event["eventName"] == "traktPlaying"));
    let last = events.last().unwrap();
    assert_eq!(last["eventName"], "traktPaused");
    assert_eq!(last["player"]["libItemTimeOffset"], 60_000);
    assert_eq!(last["player"]["libItemTimeDuration"], 5_400_000);
    assert!(sent.iter().all(|body| body["authKey"] == KEY));
    assert_eq!(test.notices(), []);
}

/// Its connection runs out after months, the service can be away, and neither may be felt while watching.
#[test]
fn trakt_that_is_away_disturbs_nothing() {
    let test = Test::signed_in();
    test.fake.world().trakt = true;
    test.send(json!({ "refresh": {} }));
    let watch = |place: f64| {
        test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
        test.send(json!({ "play": { "source": test.source("4K") } }));
        test.send(json!({ "paused": { "paused": false } }));
        test.send(json!({ "played": { "position": place, "length": 5400.0 } }));
        test.send(json!({ "paused": { "paused": true } }));
        test.send(json!({ "closePlayer": {} }));
    };
    test.fake.world().broken = vec!["api/events"];
    watch(60.0);
    let tried = test.fake.sent("api/events").len();
    assert!(tried > 0);
    assert_eq!(test.notices(), []);
    assert_eq!(state_of(&test, "f1")["timeOffset"], 60_000, "the account still hears it");

    // What it missed isn't told later, when it would no longer be true.
    test.fake.world().broken.clear();
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.fake.sent("api/events").len(), tried);

    // The account says that the connection has run out.
    test.fake.world().trakt_age = 7_776_001;
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.view(View::Account)["hasTrakt"], false);
    watch(120.0);
    assert_eq!(test.fake.sent("api/events").len(), tried);
    assert_eq!(test.notices(), []);
}

#[test]
fn trakt_brings_its_lists_and_takes_them_along() {
    let test = Test::signed_in();
    test.send(json!({ "addTraktLists": {} }));
    assert_eq!(test.names(View::Addons), ["Films", "More"], "it isn't connected");

    test.fake.world().trakt = true;
    test.send(json!({ "askAboutTrakt": {} }));
    for _ in 0..2 {
        test.send(json!({ "addTraktLists": {} }));
        assert_eq!(test.names(View::Addons), ["Films", "More", "Trakt"]);
    }
    test.send(json!({ "leaveTrakt": {} }));
    assert_eq!(test.view(View::Account)["hasTrakt"], false);
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    assert_eq!(test.fake.sent("api/saveUser").pop().unwrap()["trakt"], Value::Null);
    assert_eq!(test.notices(), []);
}

#[test]
fn signing_in_without_a_connection_is_explained() {
    let test = Test::start();
    test.fake.world().broken = vec!["login"];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    assert_eq!(test.view(View::Account)["state"], "guest");
    let notices = test.fake.world().notices.clone();
    assert_eq!(notices[0].message, "The connection was lost");
    assert_eq!(notices[0].reason, Some(Reason::Unreached));
}

#[test]
fn a_session_that_was_ended_elsewhere_is_said_once() {
    let test = Test::signed_in();
    test.fake.world().ended = true;
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.view(View::Account)["state"], "guest");
    let notices = test.fake.world().notices.clone();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].kind, NoticeKind::SignedOut);
    assert_eq!(notices[0].message, "");
}

#[test]
fn a_code_signs_in_once_it_is_approved() {
    let test = Test::start();
    test.send(json!({ "requestCode": {} }));
    assert_eq!(
        test.view(View::SignInCode),
        json!({
            "state": "ready", "code": "ABCD", "link": "https://link.example/?code=ABCD",
        })
    );
    test.send(json!({ "checkCode": {} }));
    assert_eq!(test.view(View::Account)["state"], "guest");
    assert_eq!(test.view(View::SignInCode)["state"], "ready", "still waiting");

    test.fake.world().code_approved = true;
    test.send(json!({ "checkCode": {} }));
    assert_eq!(test.view(View::Account)["state"], "signedIn");
    assert_eq!(test.view(View::SignInCode), Value::Null);
}

// What a guest set up

/// With an add-on of their own, a film that they saved and one that they are in the middle of.
fn guest() -> Test {
    let test = Test::start();
    test.fake.world().addons = vec![films()];
    test.send(json!({ "findAddon": { "url": FILMS } }));
    test.send(json!({ "installAddon": {} }));
    test.send(json!({ "findAddon": { "url": MORE } }));
    test.send(json!({ "installAddon": {} }));
    let saved = json!({ "type": "movie", "id": "f2", "name": "Film f2", "poster": null });
    test.send(json!({ "keepTitle": { "title": saved } }));
    film(&test, "4K");
    test.send(json!({ "paused": { "paused": false } }));
    test.send(json!({ "played": { "position": 600.0, "length": 5400.0 } }));
    test.send(json!({ "closePlayer": {} }));
    test.send(json!({ "closeTitle": {} }));
    assert_eq!(test.view(View::ContinueWatching)[0]["id"], "f1");
    test
}

fn sign_in(test: &Test, password: &str) {
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": password } }));
}

fn offer(test: &Test) -> Value {
    test.view(View::Account)["luggage"].clone()
}

/// The add-ons that the account has, by name.
fn sent_addons(test: &Test) -> Vec<String> {
    let world = test.fake.world();
    let names = world.addons.iter().map(|addon| addon["manifest"]["name"].as_str().unwrap());
    names.map(str::to_owned).collect()
}

#[test]
fn a_new_account_begins_with_what_the_guest_had() {
    let test = guest();
    test.fake.world().addons = vec![local()];
    test.send(json!({ "signUp": { "email": "viewer@example.com", "password": "new" } }));
    assert_eq!(test.view(View::Account)["state"], "signedIn");
    assert_eq!(offer(&test), Value::Null, "nobody has to be asked");
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    assert_eq!(sent_addons(&test), ["Local Files", "Films", "More"]);
    let watching = test.view(View::ContinueWatching);
    assert_eq!(watching[0]["id"], "f1");
    assert!((watching[0]["progress"].as_f64().unwrap() - 0.1111).abs() < 0.001);
    assert!(test.view(View::Saved).as_array().unwrap().contains(&json!("f2")));
    {
        let world = test.fake.world();
        assert_eq!(world.library["f1"]["state"]["timeOffset"], 600_000);
        assert_eq!(world.library["f2"]["removed"], false);
    }
    assert_eq!(test.fake.sent("datastorePut").len(), 1, "all at once");
    assert_eq!(test.notices(), []);

    // Nothing of it comes once more.
    let sets = test.fake.sent("addonCollectionSet").len();
    let test = test.restart();
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.fake.sent("addonCollectionSet").len(), sets);
    assert!(test.kept().iter().all(|(name, _)| !name.contains("luggage")), "{:?}", test.kept());
}

#[test]
fn what_a_guest_had_comes_along_when_they_say_so() {
    let test = guest();
    let far = kept("f2", "movie", "Film f2", "f2", 1_200_000, 5_400_000);
    test.fake.world().library.insert("f2".into(), far);
    let mut long_ago = kept("f1", "movie", "Film f1", "f1", 60_000, 5_400_000);
    long_ago["state"]["timesWatched"] = json!(3);
    test.fake.world().library.insert("f1".into(), long_ago);
    sign_in(&test, PASSWORD);
    assert_eq!(test.names(View::Addons), ["Films"]);
    // The account has the saved film, and is further in it. The other one was watched later here.
    assert_eq!(offer(&test), json!({ "addons": 1, "titles": 1 }));

    // It waits for an answer, also over a new start.
    let test = test.restart();
    assert_eq!(offer(&test), Value::Null, "the account may have more by now");
    test.send(json!({ "refresh": {} }));
    assert_eq!(offer(&test), json!({ "addons": 1, "titles": 1 }));

    test.fake.world().changed = 0;
    test.send(json!({ "bringLuggage": {} }));
    assert_ne!(test.fake.world().changed & View::Account.bit(), 0);
    assert_eq!(offer(&test), Value::Null);
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    assert_eq!(sent_addons(&test), ["Films", "More"]);
    let world = test.fake.world();
    assert_eq!(world.library["f1"]["state"]["timeOffset"], 600_000);
    assert_eq!(world.library["f1"]["state"]["timesWatched"], 3, "what the account knows stays");
    assert_eq!(world.library["f2"]["state"]["timeOffset"], 1_200_000);
}

#[test]
fn what_a_guest_had_can_be_left_behind() {
    let test = guest();
    sign_in(&test, PASSWORD);
    assert_eq!(offer(&test), json!({ "addons": 1, "titles": 2 }));
    test.send(json!({ "leaveLuggage": {} }));
    assert_eq!(offer(&test), Value::Null);
    assert_eq!(test.names(View::Addons), ["Films"]);
    assert_eq!(test.view(View::ContinueWatching), json!([]));
    assert!(test.fake.sent("addonCollectionSet").is_empty());
    assert!(test.fake.sent("datastorePut").is_empty());
    let test = test.restart();
    test.send(json!({ "refresh": {} }));
    assert_eq!(offer(&test), Value::Null);
}

#[test]
fn a_guest_keeps_everything_when_signing_in_fails() {
    let test = guest();
    sign_in(&test, "wrong");
    assert_eq!(test.view(View::Account)["state"], "guest");
    assert_eq!(offer(&test), Value::Null);
    assert!(test.names(View::Addons).contains(&"More".to_owned()));
    assert_eq!(test.view(View::ContinueWatching)[0]["id"], "f1");

    // Signing out ends the question too.
    sign_in(&test, PASSWORD);
    assert_eq!(offer(&test), json!({ "addons": 1, "titles": 2 }));
    test.send(json!({ "signOut": {} }));
    assert_eq!(offer(&test), Value::Null);
    sign_in(&test, PASSWORD);
    assert_eq!(offer(&test), Value::Null);
}

#[test]
fn nothing_comes_along_before_the_account_is_here() {
    let test = guest();
    test.fake.world().addons = vec![films(), finder()];
    test.fake.world().broken = vec!["addonCollectionGet", "datastoreGet"];
    let account = json!({ "email": "viewer@example.com", "password": "new" });
    test.send(json!({ "signUp": account }));
    assert_eq!(test.view(View::Account)["addonsFailed"], true);
    assert!(test.fake.sent("addonCollectionSet").is_empty());
    assert!(test.fake.sent("datastorePut").is_empty());

    test.fake.world().broken.clear();
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.names(View::Addons), ["Films", "Finder", "More"]);
    assert_eq!(
        sent_addons(&test),
        ["Films", "Finder", "More"],
        "the account's own are still there"
    );
    assert_eq!(test.view(View::ContinueWatching)[0]["id"], "f1");
    assert_eq!(test.fake.world().library.len(), 2);
}

#[test]
fn a_code_asks_about_what_the_guest_had_too() {
    let test = guest();
    test.fake.world().code_approved = true;
    test.send(json!({ "requestCode": {} }));
    test.send(json!({ "checkCode": {} }));
    assert_eq!(test.view(View::Account)["state"], "signedIn");
    assert_eq!(offer(&test), json!({ "addons": 1, "titles": 2 }));
}

#[test]
fn a_guest_without_anything_is_asked_nothing() {
    let test = Test::signed_in();
    assert_eq!(offer(&test), Value::Null);
}

#[test]
fn what_did_not_load_is_never_shown_as_empty() {
    let test = Test::start();
    test.fake
        .world()
        .library
        .insert("f1".into(), kept("f1", "movie", "Film f1", "f1", 600_000, 5_400_000));
    test.fake.world().broken = vec!["addonCollectionGet", "datastoreGet"];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    let account = test.view(View::Account);
    assert_eq!(account["state"], "signedIn");
    assert_eq!(account["addonsFailed"], true);
    assert_eq!(account["libraryFailed"], true);
    assert_eq!(test.notices(), [NoticeKind::AddonsNotLoaded, NoticeKind::LibraryNotLoaded]);

    test.fake.world().broken.clear();
    test.send(json!({ "refresh": {} }));
    let account = test.view(View::Account);
    assert_eq!(account["addonsFailed"], false);
    assert_eq!(account["libraryFailed"], false);
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    assert_eq!(test.view(View::ContinueWatching)[0]["id"], "f1");
    assert_eq!(test.notices(), []);
}

#[test]
fn opening_a_title_does_not_hide_that_the_library_is_missing() {
    let test = Test::start();
    let film_f1 = kept("f1", "movie", "Film f1", "f1", 600_000, 5_400_000);
    test.fake.world().library.insert("f1".into(), film_f1);
    test.fake.world().broken = vec!["datastoreGet"];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test.fake.world().broken.clear();
    for _ in 0..2 {
        test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    }
    assert_eq!(test.view(View::Account)["libraryFailed"], true);
    test.send(json!({ "closeTitle": {} }));
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.view(View::Account)["libraryFailed"], false);
}

#[test]
fn half_a_library_is_not_a_whole_one() {
    let test = Test::signed_in();
    let film_f2 = kept("f2", "movie", "Film f2", "f2", 600_000, 5_400_000);
    test.fake.world().library.insert("f2".into(), film_f2);
    test.fake.world().broken = vec!["datastoreGet"];
    test.fake.world().changed = 0;
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.view(View::Account)["libraryFailed"], true);
    assert_ne!(test.fake.world().changed & View::Account.bit(), 0);
}

#[test]
fn what_another_device_played_comes_in_without_the_rest() {
    let test = Test::signed_in();
    let asked = |what| test.fake.sent(what).len();
    let addons = asked("addonCollectionGet");
    let film = kept("f2", "movie", "Film f2", "f2", 600_000, 5_400_000);
    test.fake.world().library.insert("f2".into(), film);
    test.send(json!({ "sync": {} }));
    assert_eq!(test.view(View::ContinueWatching)[0]["id"], "f2");
    assert_eq!(asked("addonCollectionGet"), addons, "the add-ons can wait");
    let whole = asked("datastoreGet");
    test.send(json!({ "sync": {} }));
    assert_eq!(asked("datastoreGet"), whole, "nothing is new");
    assert_eq!(test.notices(), []);
}

#[test]
fn being_offline_is_not_an_error_of_its_own() {
    let test = Test::signed_in();
    test.fake.world().broken = vec!["api.strem.io"];
    test.send(json!({ "refresh": {} }));
    assert!(!test.notices().contains(&NoticeKind::Other));
    test.send(json!({ "signOut": {} }));
    assert_eq!(test.view(View::Account)["state"], "guest");
    assert_eq!(test.notices(), []);
}

#[test]
fn what_is_kept_cannot_be_read_without_the_key() {
    let private = [KEY, "viewer@example.com", "Film f1"];
    let open = |test: &Test| {
        test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
        test.send(json!({ "addToLibrary": {} }));
        let kept = test.kept();
        private.map(|text| kept.iter().any(|(_, file)| file.contains(text)))
    };
    // It is really there, and with a key it isn't to be seen.
    assert_eq!(open(&Test::signed_in_without_a_key()), [true; 3]);
    let test = Test::signed_in();
    assert_eq!(open(&test), [false; 3]);
    assert_eq!(test.restart().view(View::Account)["state"], "signedIn");
}

#[test]
fn signing_out_leaves_nothing_behind() {
    let test = Test::signed_in_without_a_key();
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    test.send(json!({ "addToLibrary": {} }));
    test.send(json!({ "signOut": {} }));
    assert_eq!(test.view(View::Account)["state"], "guest");
    assert_eq!(test.fake.sent("/logout").len(), 1);
    for (name, text) in test.kept() {
        for private in [KEY, "viewer@example.com", "secret", "Film f1"] {
            assert!(!text.contains(private), "{private} is still in {name}");
        }
    }
}

// Lists

#[test]
fn board_rows_load_only_when_shown() {
    let test = Test::signed_in();
    test.send(json!({ "openBoard": {} }));
    let states = |board: &Value| -> Vec<String> {
        let rows = board.as_array().unwrap().iter();
        rows.map(|row| row["state"].as_str().unwrap().to_owned()).collect()
    };
    let board = test.view(View::Board);
    assert_eq!(states(&board), ["waiting", "waiting", "waiting"]);
    assert_eq!(board[0]["id"], "example.Films/movie/top", "an order kept by the app goes by it");
    assert_eq!(board[0]["name"], "Popular");
    assert_eq!(board[0]["type"], "movie");
    assert_eq!(board[0]["addon"], "Films");
    assert!(test.fake.sent("/catalog/").is_empty());

    test.send(json!({ "showRows": { "from": 0, "to": 0 } }));
    let board = test.view(View::Board);
    assert_eq!(states(&board), ["ready", "waiting", "waiting"]);
    assert_eq!(board[0]["items"].as_array().unwrap().len(), 40);
    assert_eq!(board[0]["items"][0]["name"], "Film f0");
    assert_eq!(board[0]["items"][0]["genres"], json!(["Drama", "Crime"]));

    test.send(json!({ "showRows": { "from": 0, "to": 2 } }));
    let board = test.view(View::Board);
    assert_eq!(states(&board), ["ready", "empty", "failed"]);
    assert_eq!(board[2]["problem"], "The server answered 404");
    assert_eq!(test.fake.sent("/catalog/movie/top").len(), 1, "a loaded row stays loaded");
}

#[test]
fn what_failed_loads_again() {
    let test = Test::signed_in();
    test.send(json!({ "openBoard": {} }));
    test.fake.world().broken = vec!["films.example"];
    test.send(json!({ "showRows": { "from": 0, "to": 0 } }));
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    assert_eq!(test.view(View::Board)[0]["state"], "failed");
    assert_eq!(test.view(View::Title)["state"], "failed");

    test.fake.world().broken = vec!["/stream/"];
    test.send(json!({ "refresh": {} }));
    let board = test.view(View::Board);
    assert_eq!((&board[0]["state"], &board[1]["state"]), (&json!("ready"), &json!("waiting")));
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.fake.sent("/catalog/movie/top").len(), 2, "good rows stay");
    let open = json!({ "openTitle": { "type": "movie", "id": "f1" } });
    test.send(open.clone());
    assert_eq!(test.view(View::Title)["state"], "ready");
    assert_eq!(test.view(View::Sources)["groups"][0]["state"], "failed");
    test.fake.world().broken.clear();
    test.send(open);
    assert_eq!(test.view(View::Sources)["groups"][0]["state"], "ready");
}

#[test]
fn an_addon_on_a_missing_server_is_not_listed_with_the_sources() {
    let test = Test::start();
    test.fake.world().addons = vec![local(), films()];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    film(&test, "4K");
    let sources = test.view(View::Sources);
    let groups = sources["groups"].as_array().unwrap().iter();
    assert_eq!(groups.map(|group| &group["addon"]).collect::<Vec<_>>(), ["Films"]);
}

#[test]
fn an_odd_address_in_the_account_does_not_crash() {
    let test = Test::start();
    let catalogs = json!([{ "type": "movie", "id": "odd", "name": "Odd" }]);
    let odd = addon("https://{user}.example/manifest.json", "Odd", json!(["catalog"]), catalogs);
    test.fake.world().addons.push(odd);
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test.send(json!({ "openBoard": {} }));
    test.send(json!({ "showRows": { "from": 0, "to": 3 } }));
    assert_eq!(test.view(View::Board)[3]["state"], "failed");
}

#[test]
fn the_library_filters_sorts_and_pages() {
    let test = Test::start();
    for number in 0..250 {
        let (id, kind) =
            (format!("t{number:03}"), if number % 2 == 0 { "movie" } else { "series" });
        let item = kept(&id, kind, &format!("Title {number:03}"), &id, 0, 0);
        test.fake.world().library.insert(id, item);
    }
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test.send(json!({ "openLibrary": { "type": "movie", "sort": "name" } }));
    let library = test.view(View::Library);
    assert_eq!(library["type"], "movie");
    assert_eq!(library["types"], json!([null, "movie", "series"]));
    assert_eq!(library["sort"], "name");
    assert_eq!(library["items"][0]["name"], "Title 000");
    assert_eq!(library["items"][1]["name"], "Title 002");
    let first = library["items"].as_array().unwrap().len();
    assert_eq!(library["more"], true);
    test.send(json!({ "moreOfLibrary": {} }));
    let library = test.view(View::Library);
    assert!(library["items"].as_array().unwrap().len() > first);
    assert_eq!(library["items"][0]["name"], "Title 000");

    let test = test.restart();
    test.send(json!({ "openLibrary": {} }));
    assert_eq!(test.view(View::Library)["types"], json!([null, "movie", "series"]));
}

#[test]
fn a_big_library_comes_whole_and_several_titles_change_at_once() {
    let test = Test::start();
    for number in 0..350 {
        let id = format!("t{number:04}");
        let at = if number < 30 { 600_000 } else { 0 };
        let item = kept(&id, "movie", &format!("Title {number:04}"), &id, at, 5_400_000);
        test.fake.world().library.insert(id, item);
    }
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    let shown = || test.view(View::Library)["items"].as_array().unwrap().len();
    test.send(json!({ "wholeLibrary": {} }));
    assert_eq!(shown(), 0, "nothing to go on with before the library is open");
    test.send(json!({ "openLibrary": { "type": "movie", "sort": "name" } }));
    test.send(json!({ "wholeLibrary": {} }));
    let library = test.view(View::Library);
    assert_eq!((shown(), &library["more"]), (350, &json!(false)));
    assert_eq!((&library["type"], &library["sort"]), (&json!("movie"), &json!("name")));

    let ids: Vec<_> = (0..30).map(|number| format!("t{number:04}")).collect();
    let titles: Vec<_> =
        ids.iter().map(|id| json!({ "type": "movie", "id": id, "name": id })).collect();
    test.send(json!({ "removeManyFromLibrary": { "ids": ids } }));
    assert_eq!(shown(), 320);
    test.send(json!({ "keepTitles": { "titles": titles } }));
    assert_eq!(shown(), 350);
    let known = test.view(View::Known);
    let back = known.as_array().unwrap().iter().find(|it| it["id"] == "t0007").unwrap();
    assert!((back["progress"].as_f64().unwrap() - 1.0 / 9.0).abs() < 0.001, "{back}");

    test.send(json!({ "markFilms": { "titles": titles, "watched": true } }));
    assert_eq!(test.view(View::Watched).as_array().unwrap().len(), 30);
    test.send(json!({ "markFilms": { "titles": titles[..10], "watched": false } }));
    assert_eq!(test.view(View::Watched).as_array().unwrap().len(), 20);
}

#[test]
fn the_library_knows_what_is_new_what_was_begun_and_when_it_was_added() {
    let test = Test::start();
    test.fake.world().addons = vec![films(), news()];
    let mut marked = kept("s2", "series", "Series s2", "s2:1:1", 0, 0);
    marked["state"]["watched"] = json!("s2:1:1:1:eJwDAAAAAAE=");
    // The add-on is only asked about the title that changed last.
    marked["_mtime"] = json!("2025-05-01T00:00:00Z");
    let mut finished = kept("f1", "movie", "Film f1", "f1", 0, 5_400_000);
    finished["state"]["timesWatched"] = json!(2);
    let untouched = kept("f2", "movie", "Film f2", "f2", 0, 0);
    // The core puts who hasn't started the next episode one millisecond into it.
    let next = kept("s1", "series", "Series s1", "s1:1:2", 1, 0);
    for item in [next, marked, finished, untouched] {
        let id = item["_id"].as_str().unwrap().to_owned();
        test.fake.world().library.insert(id, item);
    }
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test.send(json!({ "openLibrary": { "sort": "name" } }));
    let library = || test.view(View::Library)["items"].as_array().unwrap().clone();
    let of = |field: &str| -> Vec<_> { library().iter().map(|it| it[field].clone()).collect() };
    assert_eq!(of("id"), ["f1", "f2", "s1", "s2"]);
    assert_eq!(of("begun"), [false, false, true, true]);
    assert_eq!(of("times"), [2, 0, 0, 0]);
    assert_eq!(of("added")[0], 1_735_689_600);
    assert_eq!(of("newEpisodes"), [0, 0, 1, 0]);
    let known = test.view(View::Known);
    let series = known.as_array().unwrap().iter().find(|it| it["id"] == "s1").unwrap();
    assert_eq!(series["newEpisodes"], 1);

    test.fake.world().changed = 0;
    test.send(json!({ "forgetProgress": { "id": "s1" } }));
    assert_ne!(test.fake.world().changed & View::Library.bit(), 0);
    assert_eq!(of("newEpisodes"), [0, 0, 0, 0]);
}

// A title

#[test]
fn a_film_opens_with_its_sources() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    let title = test.view(View::Title);
    assert_eq!(title["state"], "ready");
    let details = &title["details"];
    assert_eq!(details["name"], "Film f1");
    assert_eq!(details["release"], "1968");
    assert_eq!(details["rating"], "8.1");
    assert_eq!(details["genres"], json!(["Drama"]));
    assert_eq!(details["countries"], json!(["South Korea", "France"]));
    assert_eq!(details["logo"], "https://films.example/f1-logo.png");
    assert_eq!(details["inLibrary"], false);
    assert_eq!(details["left"], Value::Null, "nobody has played it, so its length isn't known");
    assert_eq!(details["trailer"], "https://www.youtube.com/watch?v=trailer1");

    let sources = test.view(View::Sources);
    assert_eq!(sources["video"], "f1");
    let films = &sources["groups"][0];
    assert_eq!(films["addon"], "Films");
    let kinds: Vec<_> =
        films["items"].as_array().unwrap().iter().map(|item| &item["kind"]).collect();
    // The second link is the first one again, and appears once.
    assert_eq!(kinds, ["link", "torrent", "page", "page", "unsupported"]);
    assert_eq!(films["items"][0]["file"], "f1.mkv");
    assert_eq!(films["items"][0]["size"], 5_000_000_000_u64);
    assert_eq!(films["items"][2]["page"], "https://www.youtube.com/watch?v=abc123");
    // Of a torrent, and of a link to one that a service fetched.
    assert_eq!(films["items"][0]["hashes"], json!([]));
    let hash = json!(["0123456789abcdef0123456789abcdef01234567"]);
    assert_eq!(films["items"][1]["hashes"], hash);
    let more = &sources["groups"][1];
    assert_eq!(more["state"], "failed");
    assert_eq!(more["problem"], "The server answered 404");

    // Loading the title again gives the same source the same id.
    let before = test.source("4K");
    test.send(json!({ "closeTitle": {} }));
    assert_eq!(test.view(View::Title), Value::Null);
    assert_eq!(test.view(View::Sources), Value::Null);
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    assert_eq!(test.source("4K"), before);
}

#[test]
fn a_series_waits_for_an_episode() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "series", "id": "s1" } }));
    let videos = test.view(View::Title)["details"]["videos"].clone();
    assert_eq!(videos[0]["title"], "Episode 1");
    assert_eq!(videos[0]["upcoming"], false);
    assert_eq!(videos[2]["upcoming"], true);
    assert_eq!(test.view(View::Title)["details"]["trailer"], Value::Null);
    assert_eq!(test.view(View::Title)["details"]["countries"], json!([]));
    assert_eq!(test.view(View::Sources), Value::Null);

    test.send(json!({ "openTitle": { "type": "series", "id": "s1", "video": "s1:1:2" } }));
    let sources = test.view(View::Sources);
    assert_eq!(sources["video"], "s1:1:2");
    assert_eq!(sources["groups"][0]["items"][0]["name"], "HD");
    assert_eq!(
        sources["groups"][0]["items"][0]["hashes"],
        json!(["89abcdef0123456789abcdef0123456789abcdef"])
    );
}

#[test]
fn the_library_and_watched_marks_reach_the_account() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "series", "id": "s1" } }));
    test.send(json!({ "addToLibrary": {} }));
    assert_eq!(test.view(View::Title)["details"]["inLibrary"], true);
    assert_eq!(test.fake.world().library["s1"]["removed"], false);

    test.send(json!({ "setWatched": { "watched": true, "video": "s1:1:1" } }));
    let watched = |test: &Test, episode: usize| {
        test.view(View::Title)["details"]["videos"][episode]["watched"].clone()
    };
    assert_eq!(watched(&test, 0), true);
    assert_eq!(watched(&test, 1), false);
    test.send(json!({ "setWatched": { "watched": true, "season": 1 } }));
    assert_eq!(watched(&test, 1), true);
    test.send(json!({ "setWatched": { "watched": false, "video": "s1:1:1" } }));
    assert_eq!(watched(&test, 0), false);

    for all in [true, false] {
        test.send(json!({ "setWatched": { "watched": all } }));
        let title = test.view(View::Title);
        let videos = title["details"]["videos"].as_array().unwrap();
        for video in videos {
            let is_out = !video["upcoming"].as_bool().unwrap();
            assert_eq!(video["watched"], all && is_out, "{}", video["id"]);
        }
    }

    test.send(json!({ "watchedUpTo": { "video": "s1:1:2" } }));
    assert_eq!([watched(&test, 0), watched(&test, 1), watched(&test, 2)], [true, true, false]);
    // One that isn't out yet stays as it is.
    test.send(json!({ "setWatched": { "watched": false } }));
    test.send(json!({ "watchedUpTo": { "video": "s1:1:3" } }));
    assert_eq!([watched(&test, 0), watched(&test, 1), watched(&test, 2)], [true, true, false]);

    // Without an id, the one that is open.
    test.send(json!({ "removeFromLibrary": {} }));
    assert_eq!(test.view(View::Title)["details"]["inLibrary"], false);
    assert_eq!(test.fake.world().library["s1"]["removed"], true);
}

#[test]
fn what_is_left_is_known_once_the_length_is() {
    let test = Test::start();
    for (id, at, of) in [("f1", 600_000, 5_400_000), ("f2", 60_000, 0), ("f3", 130_000, 120_000)] {
        let item = kept(id, "movie", &format!("Film {id}"), id, at, of);
        test.fake.world().library.insert(id.into(), item);
    }
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test.send(json!({ "openLibrary": { "sort": "name" } }));
    let items = test.view(View::Library)["items"].clone();
    let left: Vec<_> = items.as_array().unwrap().iter().map(|item| &item["left"]).collect();
    assert_eq!(left, [&json!(4_800.0), &Value::Null, &json!(0.0)]);
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    assert_eq!(test.view(View::Title)["details"]["left"], 4_800.0);
}

#[test]
fn what_was_watched_or_begun_counts_as_seen() {
    let test = Test::start();
    assert_eq!(test.view(View::Seen), json!([]));
    let mut finished = kept("f2", "movie", "Film f2", "f2", 0, 5_400_000);
    finished["state"]["timesWatched"] = json!(2);
    finished["removed"] = json!(true);
    let begun = kept("f1", "movie", "Film f1", "f1", 600_000, 5_400_000);
    let only_saved = kept("f3", "movie", "Film f3", "f3", 0, 0);
    for (id, item) in [("f2", finished), ("f1", begun), ("f3", only_saved)] {
        test.fake.world().library.insert(id.into(), item);
    }
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    assert_eq!(View::from_number(15), Some(View::Seen));
    assert_eq!(test.view(View::Seen), json!(["f1", "f2"]));

    test.fake.world().changed = 0;
    test.send(json!({ "openTitle": { "type": "series", "id": "s1" } }));
    test.send(json!({ "setWatched": { "watched": true, "video": "s1:1:1" } }));
    assert_ne!(test.fake.world().changed & View::Seen.bit(), 0);
    assert_eq!(test.view(View::Seen), json!(["f1", "f2", "s1"]));
    let taste = &test.view(View::Past)["taste"];
    let marked = taste.as_array().unwrap().iter().find(|it| it["title"]["id"] == "s1").unwrap();
    assert_eq!((&marked["episodes"], &marked["seconds"]), (&json!(1), &json!(0.0)));
    // It isn't among what the page of what was watched counts.
    assert_eq!(test.view(View::Past)["series"], json!(0));
    // Taken back, it is as if it had never been.
    test.send(json!({ "setWatched": { "watched": false, "video": "s1:1:1" } }));
    assert_eq!(test.view(View::Seen), json!(["f1", "f2"]));
    test.send(json!({ "setWatched": { "watched": true } }));
    assert_eq!(test.view(View::Seen), json!(["f1", "f2", "s1"]));
}

#[test]
fn what_is_kept_and_not_begun_waits_with_the_newest_first() {
    let test = Test::start();
    assert_eq!(View::from_number(21), Some(View::ToWatch));
    assert_eq!(test.view(View::ToWatch), json!([]));
    let added = |id: &str, day: u32| {
        let mut item = kept(id, "movie", &format!("Film {id}"), id, 0, 0);
        item["_ctime"] = json!(format!("2026-12-{day:02}T10:00:00Z"));
        item
    };
    let (mut watched, mut gone, mut temporary) = (added("f3", 3), added("f4", 4), added("f6", 6));
    watched["state"]["timesWatched"] = json!(1);
    gone["removed"] = json!(true);
    temporary["temp"] = json!(true);
    let mut begun = kept("f5", "movie", "Film f5", "f5", 600_000, 5_400_000);
    begun["_ctime"] = json!("2026-12-05T10:00:00Z");
    let mut undated = added("f0", 1);
    undated["_ctime"] = json!(null);
    for item in [added("f1", 1), added("f2", 2), watched, gone, begun, temporary, undated] {
        let id = item["_id"].as_str().unwrap().to_owned();
        test.fake.world().library.insert(id, item);
    }
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    let ids = |view: Value| -> Vec<String> {
        let items = view.as_array().unwrap().iter();
        items.map(|item| item["id"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(ids(test.view(View::ToWatch)), ["f2", "f1", "f0"]);

    test.fake.world().changed = 0;
    let film = json!({ "type": "movie", "id": "tt7", "name": "Seven" });
    test.send(json!({ "keepTitle": { "title": film } }));
    assert_ne!(test.fake.world().changed & View::ToWatch.bit(), 0);
    assert_eq!(ids(test.view(View::ToWatch))[0], "tt7");
    test.send(json!({ "markFilms": { "titles": [film], "watched": true } }));
    assert_eq!(ids(test.view(View::ToWatch)), ["f2", "f1", "f0"]);
}

#[test]
fn what_was_watched_is_counted_with_the_last_one_first() {
    let test = Test::start();
    assert_eq!(View::from_number(22), Some(View::Past));
    assert_eq!(test.view(View::Past)["titles"], json!([]));
    let watched = |id: &str, r#type: &str, day: u32, minutes: u64, times: u32| {
        let mut item = kept(id, r#type, &format!("Title {id}"), id, 0, 0);
        item["state"]["lastWatched"] = json!(format!("2026-12-{day:02}T10:00:00Z"));
        item["state"]["overallTimeWatched"] = json!(minutes * 60_000);
        item["state"]["timesWatched"] = json!(times);
        item
    };
    // Someone who takes a title out of the library has still watched it.
    let mut gone = watched("f3", "movie", 5, 100, 1);
    gone["removed"] = json!(true);
    let items = [
        watched("f1", "movie", 3, 90, 1),
        watched("s1", "series", 1, 300, 6),
        watched("f2", "movie", 9, 10, 0),
        gone,
    ];
    for item in items {
        let id = item["_id"].as_str().unwrap().to_owned();
        test.fake.world().library.insert(id, item);
    }
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    let past = test.view(View::Past);
    assert_eq!((&past["films"], &past["series"]), (&json!(2), &json!(1)));
    assert_eq!(past["seconds"], json!(500.0 * 60.0));
    let ids = |list: &str| -> Vec<String> {
        let items = past[list].as_array().unwrap().iter();
        items.map(|item| item["title"]["id"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(ids("titles"), ["f3", "f1", "s1"]);
    assert_eq!(ids("taste"), ["f3", "f1", "s1"]);
    assert_eq!(ids("most"), ["s1", "f3", "f1"]);
    assert_eq!(past["titles"][0]["last"], json!(1_796_464_800));
    // A film that was only begun is known too.
    assert_eq!(View::from_number(23), Some(View::Known));
    let known = test.view(View::Known);
    let mut known: Vec<_> =
        known.as_array().unwrap().iter().map(|it| it["id"].as_str().unwrap()).collect();
    known.sort_unstable();
    assert_eq!(known, ["f1", "f2", "f3", "s1"]);
}

/// Such as one in a list that the app has from elsewhere.
#[test]
fn a_title_of_any_list_can_be_kept_and_marked() {
    let test = Test::signed_in();
    assert_eq!(View::from_number(19), Some(View::Saved));
    assert_eq!(View::from_number(20), Some(View::Watched));
    let film = json!({ "type": "movie", "id": "tt7", "name": "Seven", "poster": "https://pictures.example/7.jpg", "shape": "poster" });
    let series = json!({ "type": "series", "id": "tt8", "name": "Eight" });
    let has = |view: View, id: &str| test.view(view).as_array().unwrap().contains(&json!(id));

    test.fake.world().changed = 0;
    test.send(json!({ "markFilms": { "titles": [film], "watched": true } }));
    assert_ne!(test.fake.world().changed & View::Watched.bit(), 0);
    assert!(has(View::Watched, "tt7") && has(View::Seen, "tt7"));
    assert!(!has(View::Saved, "tt7"), "who has seen a film doesn't want to keep it by that");
    test.send(json!({ "keepTitle": { "title": film } }));
    test.send(json!({ "keepTitle": { "title": series } }));
    assert!(has(View::Saved, "tt7") && has(View::Saved, "tt8") && has(View::Watched, "tt7"));
    test.settle();
    let kept = test.fake.world().library["tt7"].clone();
    assert_eq!((&kept["name"], &kept["removed"]), (&json!("Seven"), &json!(false)));
    assert_eq!(kept["poster"], "https://pictures.example/7.jpg");
    assert_eq!(kept["behaviorHints"]["defaultVideoId"], "tt7");
    // Or its new episodes would never be told.
    assert_eq!(test.fake.world().library["tt8"]["behaviorHints"]["defaultVideoId"], Value::Null);

    test.send(json!({ "markFilms": { "titles": [film], "watched": false } }));
    test.send(json!({ "removeFromLibrary": { "id": "tt8" } }));
    assert!(!has(View::Watched, "tt7") && has(View::Saved, "tt7") && !has(View::Saved, "tt8"));
    assert_eq!(test.notices(), []);
}

// More about a few titles

fn states(about: &Value) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let titles = about.as_array().unwrap().iter();
    titles.map(|title| (text(&title["id"]), text(&title["state"]))).collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(id, state)| (id.to_string(), state.to_string())).collect()
}

#[test]
fn titles_are_described_in_the_order_they_were_asked_for() {
    let test = Test::signed_in();
    assert_eq!(test.view(View::About), json!([]));
    test.fake.world().changed = 0;
    test.send(json!({ "describe": { "titles": [
        { "type": "series", "id": "s2", "video": "s2:1:2" },
        { "type": "movie", "id": "f1", "video": "f1" },
        { "type": "movie", "id": "f2" },
        { "type": "tv", "id": "news" },
    ] } }));
    assert_ne!(test.fake.world().changed & View::About.bit(), 0);
    assert_eq!(View::from_number(10), Some(View::About));
    let about = test.view(View::About);
    let expected = [("s2", "ready"), ("f1", "ready"), ("f2", "failed"), ("news", "empty")];
    assert_eq!(states(&about), pairs(&expected));
    assert_eq!(about[0]["name"], "Series s2");
    assert_eq!(about[0]["seasons"], 2, "the specials are not a season");
    assert_eq!(
        about[0]["video"],
        json!({
            "id": "s2:1:2", "title": "Part 2", "season": 1, "episode": 2,
            "thumbnail": "https://films.example/s2-1-2.jpg",
        })
    );
    assert_eq!(
        about[1],
        json!({
            "id": "f1", "type": "movie", "state": "ready", "name": "Film f1", "poster": null,
            "background": "https://films.example/f1-wide.jpg",
            "logo": "https://films.example/f1-logo.png", "description": "A film.",
            "release": "1968", "runtime": "90 min", "rating": "8.1", "genres": ["Drama"],
            "seasons": null, "inLibrary": false, "video": null,
        })
    );
    assert_eq!((&about[2]["name"], &about[2]["genres"]), (&Value::Null, &json!([])));
    assert!(test.fake.sent("/stream/").is_empty(), "nobody asked for sources");
    assert_eq!(test.view(View::Title), Value::Null);
}

#[test]
fn describing_leaves_the_open_title_alone() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    let before = (test.view(View::Title), test.view(View::Sources));
    let titles = json!([{ "type": "series", "id": "s2" }, { "type": "movie", "id": "f1" }]);
    test.send(json!({ "describe": { "titles": titles } }));
    test.send(json!({ "describe": { "titles": [] } }));
    assert_eq!((test.view(View::Title), test.view(View::Sources)), before);
    assert_eq!(test.view(View::About), json!([]));
}

#[test]
fn the_series_that_follows_loads_beside_the_open_one() {
    let test = Test::signed_in();
    assert_eq!(View::from_number(16), Some(View::Following));
    assert_eq!(test.view(View::Following), Value::Null);
    test.send(json!({ "openTitle": { "type": "series", "id": "s1", "video": "s1:1:2" } }));
    let before = (test.view(View::Title), test.view(View::Sources), test.view(View::About));
    test.fake.world().changed = 0;
    test.send(json!({ "follow": { "type": "series", "id": "s2" } }));
    assert_ne!(test.fake.world().changed & View::Following.bit(), 0);
    let after = (test.view(View::Title), test.view(View::Sources), test.view(View::About));
    assert_eq!(after, before);
    let following = test.view(View::Following);
    assert_eq!((&following["id"], &following["state"]), (&json!("s2"), &json!("ready")));
    assert_eq!(following["details"]["name"], "Series s2");
    let videos = following["details"]["videos"].as_array().unwrap();
    let ids: Vec<_> = videos.iter().map(|video| video["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["s2:1:1", "s2:1:2", "s2:2:1", "s2:0:1"]);
    test.send(json!({ "follow": { "type": "series" } }));
    assert_eq!(test.view(View::Following), Value::Null);
}

#[test]
fn what_was_described_stays_and_the_rest_goes() {
    let test = Test::signed_in();
    let describe = |ids: &[(&str, &str, &str)]| {
        let titles =
            ids.iter().map(|(kind, id, video)| json!({ "type": kind, "id": id, "video": video }));
        json!({ "describe": { "titles": titles.collect::<Vec<_>>() } })
    };
    test.send(describe(&[("series", "s2", "s2:1:1"), ("movie", "f1", "f1")]));
    test.fake.world().slow = vec!["/meta/"];
    test.try_send(describe(&[("series", "s1", "s1:1:1"), ("series", "s2", "s2:2:1")])).unwrap();
    let about = test.view(View::About);
    assert_eq!(states(&about), pairs(&[("s1", "loading"), ("s2", "ready")]));
    assert_eq!(about[1]["video"]["season"], 2, "another episode of what is there");

    // The answer for s1 comes when nobody waits for it any more.
    test.try_send(describe(&[("series", "s2", "s2:2:1")])).unwrap();
    test.release();
    assert_eq!(states(&test.view(View::About)), pairs(&[("s2", "ready")]));
    assert_eq!(test.fake.sent("/meta/series/s2").len(), 1);
}

#[test]
fn the_first_addon_that_knows_a_title_describes_it() {
    let test = Test::start();
    test.fake.world().addons = vec![films(), guide()];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test.fake.world().slow = vec!["films.example/meta/"];
    let titles = json!([{ "type": "movie", "id": "f1" }, { "type": "movie", "id": "f2" }]);
    test.try_send(json!({ "describe": { "titles": titles } })).unwrap();
    test.release();
    assert_eq!(test.names(View::About), ["Film f1", "Guide to f2"]);

    // An add-on that goes takes its answers along.
    test.send(json!({ "removeAddon": { "url": FILMS } }));
    assert_eq!(test.names(View::About), ["Guide to f1", "Guide to f2"]);
    assert_eq!(test.fake.sent("guide.example/meta/").len(), 2);
}

#[test]
fn details_settle_once_the_first_addon_in_order_has_answered() {
    let test = Test::start();
    test.fake.world().addons = vec![films(), guide()];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test.fake.world().slow = vec!["films.example/meta/"];
    // The quick answer comes on a thread of its own, and there is no waiting for all of them.
    let shown = || {
        for _ in 0..500 {
            let title = test.view(View::Title);
            if title["state"] == "ready" {
                return (title["details"]["name"].clone(), title["settled"].clone());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no details");
    };
    test.try_send(json!({ "openTitle": { "type": "movie", "id": "f1" } })).unwrap();
    assert_eq!(shown(), (json!("Guide to f1"), json!(false)));
    test.release();
    assert_eq!(shown(), (json!("Film f1"), json!(true)));

    // The one that comes later in their order has nothing to say about it.
    test.fake.world().slow = vec!["guide.example/meta/"];
    test.send(json!({ "closeTitle": {} }));
    test.try_send(json!({ "openTitle": { "type": "movie", "id": "f1" } })).unwrap();
    assert_eq!(shown(), (json!("Film f1"), json!(true)));
    test.release();
}

#[test]
fn a_description_that_failed_loads_again() {
    let test = Test::signed_in();
    test.fake.world().broken = vec!["/meta/movie/f1"];
    let titles = json!([{ "type": "movie", "id": "f1" }, { "type": "series", "id": "s2" }]);
    let describe = json!({ "describe": { "titles": titles } });
    test.send(describe.clone());
    assert_eq!(states(&test.view(View::About)), pairs(&[("f1", "failed"), ("s2", "ready")]));
    test.fake.world().broken.clear();
    test.send(describe);
    assert_eq!(test.view(View::About)[0]["state"], "failed", "only a refresh tries again");
    test.send(json!({ "refresh": {} }));
    assert_eq!(states(&test.view(View::About)), pairs(&[("f1", "ready"), ("s2", "ready")]));
    test.send(json!({ "refresh": {} }));
    assert_eq!(test.fake.sent("/meta/movie/f1").len(), 2);
    assert_eq!(test.fake.sent("/meta/series/s2").len(), 1, "what is there stays");
}

#[test]
fn described_titles_go_in_and_out_of_the_library() {
    let test = Test::signed_in();
    let titles = json!([{ "type": "movie", "id": "also-f3" }, { "type": "series", "id": "s2" }]);
    test.send(json!({ "describe": { "titles": titles } }));
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    let in_library = |test: &Test| {
        let about = test.view(View::About);
        (about[0]["inLibrary"].clone(), about[1]["inLibrary"].clone())
    };
    test.fake.world().changed = 0;
    test.try_send(json!({ "addToLibrary": { "id": "s2" } })).unwrap();
    // Before the account has heard of it.
    assert_eq!(in_library(&test), (json!(false), json!(true)));
    assert_ne!(test.fake.world().changed & View::About.bit(), 0);
    test.settle();
    assert_eq!(test.fake.world().library["s2"]["removed"], false);
    assert_eq!(test.view(View::Title)["details"]["inLibrary"], false);

    // The library knows it by the id that the add-on gave it.
    test.send(json!({ "addToLibrary": { "id": "also-f3" } }));
    assert_eq!(in_library(&test), (json!(true), json!(true)));
    assert_eq!(test.fake.world().library["f3"]["removed"], false);
    test.send(json!({ "removeFromLibrary": { "id": "also-f3" } }));
    test.send(json!({ "removeFromLibrary": { "id": "s2" } }));
    assert_eq!(in_library(&test), (json!(false), json!(false)));
    assert_eq!(test.notices(), []);

    let refused = test.try_send(json!({ "addToLibrary": { "id": "gone" } }));
    assert_eq!(refused, Err("That is no longer on screen".to_owned()));
}

#[test]
fn only_so_many_titles_are_described() {
    let test = Test::signed_in();
    let title = |number: usize| json!({ "type": "movie", "id": format!("f{}", number / 2) });
    let titles: Vec<_> = (0..100).map(title).collect();
    test.send(json!({ "describe": { "titles": titles } }));
    let about = test.view(View::About);
    assert_eq!(about.as_array().unwrap().len(), 24);
    assert_eq!(about[23]["id"], "f23", "an id counts once");
    assert_eq!(test.fake.sent("/meta/").len(), 24);
}

// Add-ons

#[test]
fn an_addon_says_what_it_gives() {
    let test = Test::start();
    test.fake.world().addons = vec![films(), more(), guide()];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    let addons = test.view(View::Addons);
    assert_eq!(addons[0]["gives"], json!(["rows", "details", "sources"]));
    assert_eq!(addons[1]["gives"], json!(["sources", "subtitles"]));
    assert_eq!(addons[2]["gives"], json!(["details"]), "a search is not a row");
    assert_eq!(addons[0]["manifestId"], "example.Films");
    assert_eq!(addons[0]["official"], false);
}

#[test]
fn the_standard_addons_are_told_apart_and_one_is_of_no_use() {
    let test = Test::start();
    let addons = test.view(View::Addons);
    let addons = addons.as_array().unwrap();
    assert_eq!(addons.len(), 5);
    assert!(addons.iter().all(|addon| addon["official"] == true));
    assert!(addons.iter().all(|addon| !addon["url"].as_str().unwrap().contains("127.0.0.1")));

    // The account keeps it, for the apps that have such a server.
    test.fake.world().addons = vec![local(), films()];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    assert_eq!(test.names(View::Addons), ["Films"]);
    test.send(json!({ "findAddon": { "url": MORE } }));
    test.send(json!({ "installAddon": {} }));
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    assert_eq!(sent_addons(&test), ["Local Files", "Films", "More"]);
}

/// As the app does it when an add-on was set up again: the old one goes once the new one is there.
#[test]
fn an_addon_with_other_settings_takes_the_place_of_the_old_one() {
    let test = Test::signed_in();
    test.send(json!({ "findAddon": { "url": AGAIN } }));
    let found = test.view(View::AddonFound);
    assert_eq!(found["installed"], false);
    assert_eq!(found["addon"]["manifestId"], test.view(View::Addons)[1]["manifestId"]);
    test.send(json!({ "installAddon": {} }));
    assert_eq!(test.names(View::Addons), ["Films", "More", "More"]);
    test.send(json!({ "removeAddon": { "url": MORE } }));
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    assert_eq!(test.view(View::Addons)[1]["url"], AGAIN);
}

#[test]
fn an_addon_is_looked_up_added_and_removed() {
    let test = Test::signed_in();
    test.send(json!({ "removeAddon": { "url": MORE } }));
    assert_eq!(test.names(View::Addons), ["Films"]);

    test.send(
        json!({ "findAddon": { "url": "stremio://more.example/key%3Dsecret/manifest.json" } }),
    );
    let found = test.view(View::AddonFound);
    assert_eq!(found["state"], "ready");
    assert_eq!(found["installed"], false);
    assert_eq!(found["addon"]["name"], "More");
    test.send(json!({ "installAddon": {} }));
    assert_eq!(test.view(View::AddonFound)["installed"], true);
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
    assert_eq!(test.fake.world().addons.len(), 2, "the account has it too");

    test.send(json!({ "findAddon": { "url": "https://nothing.example" } }));
    assert_eq!(test.view(View::AddonFound)["state"], "failed");
    assert!(test.try_send(json!({ "installAddon": {} })).is_err());
    assert!(test.try_send(json!({ "findAddon": { "url": "hello" } })).is_err());
    test.send(json!({ "forgetAddon": {} }));
    assert_eq!(test.view(View::AddonFound), Value::Null);
}

#[test]
fn an_addon_added_offline_reaches_the_account_later() {
    let test = Test::signed_in();
    test.send(json!({ "removeAddon": { "url": MORE } }));
    test.fake.world().broken = vec!["addonCollectionSet"];
    test.send(json!({ "findAddon": { "url": MORE } }));
    test.send(json!({ "installAddon": {} }));
    assert_eq!(test.notices(), [NoticeKind::AddonsNotSent]);
    assert_eq!(test.names(View::Addons), ["Films", "More"]);

    // Not even a new start lets the account's list undo it.
    let test = test.restart();
    test.fake.world().broken.clear();
    for _ in 0..2 {
        test.send(json!({ "refresh": {} }));
        assert_eq!(test.names(View::Addons), ["Films", "More"]);
        assert_eq!(test.fake.world().addons.len(), 2, "the account has it now");
    }
    assert_eq!(test.fake.sent("addonCollectionSet").len(), 3, "sent once more, then no longer");
}

// Playback

fn film(test: &Test, source: &str) {
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    test.send(json!({ "play": { "source": test.source(source) } }));
}

#[test]
fn a_link_plays_with_its_headers_and_subtitles() {
    let test = Test::signed_in();
    film(&test, "4K");
    let playback = test.view(View::Playback);
    assert_eq!(playback["kind"], "link");
    // Straight to the file, not through the server that Stremio's own apps run.
    assert_eq!(playback["url"], "https://cdn.example/f1.mkv");
    assert_eq!(
        playback["headers"],
        json!([["Referer", "https://films.example"], ["User-Agent", "Films"]])
    );
    assert_eq!(playback["name"], "Film f1");
    assert_eq!(playback["start"], 0.0);
    let subtitles = playback["subtitles"].as_array().unwrap();
    let addresses: Vec<_> = subtitles.iter().map(|it| it["url"].as_str().unwrap()).collect();
    assert_eq!(addresses, ["https://cdn.example/f1.srt", "https://subs.example/1.srt"]);
    let addons: Vec<_> = subtitles.iter().map(|it| &it["addon"]).collect();
    assert_eq!(addons, [&Value::Null, &json!("More")], "the first came with the source");
    assert_eq!(playback["seeksSubtitles"], false);

    // Also for a source that says nothing about its file.
    test.send(json!({ "closePlayer": {} }));
    film(&test, "Torrent");
    assert_eq!(test.view(View::Playback)["subtitles"].as_array().unwrap().len(), 2);
}

#[test]
fn a_link_that_ran_out_is_asked_for_again() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    let source = test.source("4K");
    let renew = json!({ "renew": { "source": source } });
    assert!(test.try_send(renew.clone()).is_err(), "only what plays");
    assert_eq!(test.view(View::Renewed), Value::Null);
    test.send(json!({ "play": { "source": source } }));
    assert!(test.fake.world().afresh.is_empty());

    // Also once another title is open.
    test.send(json!({ "openTitle": { "type": "series", "id": "s1", "video": "s1:1:2" } }));
    let before = (test.view(View::Playback), test.view(View::Sources));
    test.fake.world().key = 2;
    test.fake.world().slow = vec!["/stream/movie/f1"];
    test.try_send(renew.clone()).unwrap();
    assert_eq!(View::from_number(17), Some(View::Renewed));
    let renewed = test.view(View::Renewed);
    assert_eq!((&renewed["source"], &renewed["state"]), (&json!(source), &json!("loading")));
    test.fake.world().changed = 0;
    test.release();
    assert_ne!(test.fake.world().changed & View::Renewed.bit(), 0);
    let renewed = test.view(View::Renewed);
    assert_eq!((&renewed["source"], &renewed["state"]), (&json!(source), &json!("ready")));
    assert_eq!(renewed["playback"]["url"], "https://cdn.example/2/f1.mkv");
    assert_eq!(renewed["playback"]["headers"][1], json!(["User-Agent", "Films"]));
    assert_eq!(test.fake.world().afresh, ["https://films.example/stream/movie/f1.json"]);
    assert_eq!((test.view(View::Playback), test.view(View::Sources)), before);

    test.fake.world().slow.clear();
    test.fake.world().broken = vec!["/stream/movie/f1"];
    test.send(renew);
    assert_eq!(test.view(View::Renewed)["state"], "empty");
}

#[test]
fn a_download_is_resolved_without_playing_and_plays_offline() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    let source = test.source("4K");
    test.send(json!({ "resolve": { "source": source } }));
    assert_eq!(test.view(View::Playback), Value::Null, "nothing plays");
    let found = test.view(View::Resolved);
    assert_eq!(found["url"], "https://cdn.example/f1.mkv");
    assert_eq!(found["size"], 5_000_000_000_u64);
    assert_eq!(found["source"], source.as_str());
    assert_eq!(found["name"], "Film f1");
    assert_eq!(found["subtitles"][0]["url"], "https://cdn.example/f1.srt");
    assert_eq!(
        found["moreSubtitles"],
        json!(["https://more.example/key%3Dsecret/subtitles/movie/f1.json"])
    );

    test.send(json!({ "addToLibrary": {} }));
    test.send(json!({ "closeTitle": {} }));
    let test = test.restart();
    test.fake.world().broken = vec!["/"];
    let play = json!({ "playSaved": { "source": source, "saved": found["saved"] } });
    test.send(play.clone());
    assert_eq!(test.view(View::Playback)["name"], "Film f1");
    test.send(json!({ "paused": { "paused": false } }));
    test.send(json!({ "played": { "position": 600.0, "length": 5400.0 } }));
    test.send(json!({ "closePlayer": {} }));
    test.send(play);
    assert_eq!(test.view(View::Playback)["start"], 600.0, "the place is kept without a connection");
}

#[test]
fn a_torrent_plays_from_its_hash() {
    let test = Test::signed_in();
    film(&test, "Torrent");
    let playback = test.view(View::Playback);
    assert_eq!(playback["kind"], "torrent");
    assert_eq!(playback["url"], Value::Null);
    assert_eq!(
        playback["torrent"],
        json!({
            "hash": "0123456789abcdef0123456789abcdef01234567", "file": 2,
            "trackers": ["udp://tracker.example:80"],
        })
    );
}

#[test]
fn sources_that_cannot_play_here_are_refused() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "movie", "id": "f1" } }));
    for name in ["Video", "Site", "Archive"] {
        assert!(test.try_send(json!({ "play": { "source": test.source(name) } })).is_err());
    }
    assert!(test.try_send(json!({ "play": { "source": "gone" } })).is_err());
    assert_eq!(test.view(View::Playback), Value::Null);
}

fn state_of(test: &Test, id: &str) -> Value {
    test.fake.world().library[id]["state"].clone()
}

#[test]
fn closing_the_player_saves_the_position() {
    let test = Test::signed_in();
    film(&test, "4K");
    test.send(json!({ "paused": { "paused": false } }));
    for position in [10.0, 20.0, 30.5] {
        test.send(json!({ "played": { "position": position, "length": 5400.0 } }));
    }
    test.send(json!({ "closePlayer": {} }));
    let state = state_of(&test, "f1");
    assert_eq!(state["timeOffset"], 30_500);
    assert_eq!(state["duration"], 5_400_000);
    assert_eq!(state["video_id"], "f1");
    assert_eq!(test.view(View::Playback), Value::Null);
    assert_eq!(test.view(View::ContinueWatching)[0]["id"], "f1");

    // The next time starts there, even after the app was closed.
    let test = test.restart();
    film(&test, "4K");
    assert_eq!(test.view(View::Playback)["start"], 30.5);
    assert_eq!(test.view(View::Sources)["last"], test.source("4K"));
}

#[test]
fn a_skip_is_not_time_watched() {
    let test = Test::signed_in();
    film(&test, "4K");
    test.send(json!({ "paused": { "paused": false } }));
    test.send(json!({ "played": { "position": 10.0, "length": 5400.0 } }));
    test.send(json!({ "skipped": { "position": 4000.0, "length": 5400.0 } }));
    test.send(json!({ "played": { "position": 4010.0, "length": 5400.0 } }));
    test.send(json!({ "closePlayer": {} }));
    let state = state_of(&test, "f1");
    assert_eq!(state["timeOffset"], 4_010_000);
    // The ten seconds after the skip. Those before it only started the count.
    assert_eq!(state["timeWatched"], 10_000);
    assert_eq!(state["timesWatched"], 0);
}

#[test]
fn finishing_an_episode_moves_to_the_next() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "series", "id": "s1", "video": "s1:1:1" } }));
    test.send(json!({ "play": { "source": test.source("HD") } }));
    let playback = test.view(View::Playback);
    assert_eq!(playback["episodeName"], "Episode 1");
    assert_eq!((&playback["season"], &playback["episode"]), (&json!(1), &json!(1)));
    test.send(json!({ "paused": { "paused": false } }));
    for position in (0..=1160).step_by(10) {
        test.try_send(json!({ "played": { "position": position as f64, "length": 1200.0 } }))
            .unwrap();
    }
    test.send(json!({ "closePlayer": {} }));
    let state = state_of(&test, "s1");
    assert_eq!(state["video_id"], "s1:1:2");
    let watching = test.view(View::ContinueWatching);
    assert_eq!((&watching[0]["season"], &watching[0]["episode"]), (&json!(1), &json!(2)));
    assert_eq!(watching[0]["left"], Value::Null, "the length was the other episode's");
    assert_eq!(test.view(View::Title)["details"]["videos"][0]["watched"], true);
    assert_eq!(test.view(View::Title)["details"]["progress"], 0.0, "it wasn't started");
}

#[test]
fn a_failed_source_keeps_the_old_position() {
    let test = Test::start();
    test.fake
        .world()
        .library
        .insert("f1".into(), kept("f1", "movie", "Film f1", "f1", 5_300_000, 5_400_000));
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    film(&test, "4K");
    test.send(json!({ "failed": {} }));
    test.send(json!({ "closePlayer": {} }));
    assert_eq!(state_of(&test, "f1")["timeOffset"], 5_300_000);
}

#[test]
fn a_film_left_in_the_credits_starts_again() {
    let test = Test::start();
    let film_f1 = kept("f1", "movie", "Film f1", "f1", 5_300_000, 5_400_000);
    test.fake.world().library.insert("f1".into(), film_f1);
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    film(&test, "4K");
    assert_eq!(test.view(View::Playback)["start"], 0.0);
    test.send(json!({ "played": { "position": 0.0, "length": 5400.0 } }));
    test.send(json!({ "paused": { "paused": false } }));
    test.send(json!({ "played": { "position": 30.0, "length": 5400.0 } }));
    test.send(json!({ "closePlayer": {} }));
    assert_eq!(state_of(&test, "f1")["timeOffset"], 30_000);
}

#[test]
fn a_film_plays_again_while_another_title_is_open() {
    let test = Test::start();
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    film(&test, "4K");
    let source = test.source("4K");
    test.send(json!({ "closePlayer": {} }));
    test.send(json!({ "openTitle": { "type": "series", "id": "s1", "video": "s1:1:1" } }));
    test.send(json!({ "play": { "source": source } }));
    test.send(json!({ "played": { "position": 0.0, "length": 5400.0 } }));
    test.send(json!({ "paused": { "paused": false } }));
    test.send(json!({ "played": { "position": 30.0, "length": 5400.0 } }));
    test.send(json!({ "closePlayer": {} }));
    assert_eq!(state_of(&test, "f1")["timeOffset"], 30_000);

    test.send(json!({ "signOut": {} }));
    assert!(test.try_send(json!({ "play": { "source": source } })).is_err());
}

#[test]
fn a_dead_source_keeps_the_place_in_the_other_episode() {
    let test = Test::start();
    let series = kept("s1", "series", "Series s1", "s1:1:2", 600_000, 1_200_000);
    test.fake.world().library.insert("s1".into(), series);
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    let open = || {
        test.send(json!({ "openTitle": { "type": "series", "id": "s1", "video": "s1:1:1" } }));
        test.send(json!({ "play": { "source": test.source("HD") } }));
    };
    open();
    test.send(json!({ "failed": {} }));
    test.send(json!({ "closePlayer": {} }));
    let state = state_of(&test, "s1");
    assert_eq!((&state["video_id"], &state["timeOffset"]), (&json!("s1:1:2"), &json!(600_000)));

    // Once it plays, that is where the viewer is.
    open();
    test.send(json!({ "played": { "position": 0.0, "length": 1200.0 } }));
    test.send(json!({ "paused": { "paused": false } }));
    test.send(json!({ "played": { "position": 5.0, "length": 1200.0 } }));
    test.send(json!({ "closePlayer": {} }));
    let state = state_of(&test, "s1");
    assert_eq!((&state["video_id"], &state["timeOffset"]), (&json!("s1:1:1"), &json!(5_000)));
}

#[test]
fn an_answer_does_not_undo_a_skip() {
    let test = Test::start();
    let film_f1 = kept("f1", "movie", "Film f1", "f1", 3_000_000, 5_400_000);
    test.fake.world().library.insert("f1".into(), film_f1);
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test.send(json!({ "openBoard": {} }));
    film(&test, "4K");
    test.send(json!({ "played": { "position": 3000.0, "length": 5400.0 } }));
    test.send(json!({ "paused": { "paused": false } }));
    for (row, position) in [(0, 4500.0), (1, 60.0)] {
        test.send(json!({ "skipped": { "position": position, "length": 5400.0 } }));
        test.send(json!({ "showRows": { "from": row, "to": row } }));
        test.send(json!({ "played": { "position": position + 5.0, "length": 5400.0 } }));
        assert_eq!(state_of(&test, "f1")["timeOffset"], position * 1000.0, "saved at once");
    }
    test.send(json!({ "closePlayer": {} }));
    let state = state_of(&test, "f1");
    assert_eq!(state["timeOffset"], 65_000);
    assert_eq!(state["timeWatched"], 3_010_000);
    assert_eq!(state["timesWatched"], 0);
}

#[test]
fn the_names_are_there_as_soon_as_it_plays() {
    let test = Test::signed_in();
    test.send(json!({ "openTitle": { "type": "series", "id": "s1", "video": "s1:1:2" } }));
    test.fake.world().broken = vec!["/meta/"];
    test.send(json!({ "play": { "source": test.source("HD") } }));
    let playback = test.view(View::Playback);
    assert_eq!(playback["name"], "Series s1");
    assert_eq!(playback["episodeName"], "Episode 2");
    assert_eq!((&playback["season"], &playback["episode"]), (&json!(1), &json!(2)));
}

#[test]
fn progress_made_offline_is_sent_later() {
    let test = Test::signed_in();
    film(&test, "4K");
    test.fake.world().broken = vec!["datastorePut"];
    test.send(json!({ "paused": { "paused": false } }));
    test.send(json!({ "played": { "position": 60.0, "length": 5400.0 } }));
    test.send(json!({ "closePlayer": {} }));
    assert!(test.notices().contains(&NoticeKind::ProgressNotSent));

    let test = test.restart();
    test.fake.world().broken.clear();
    test.send(json!({ "refresh": {} }));
    assert_eq!(state_of(&test, "f1")["timeOffset"], 60_000);
}

// Storage

#[test]
fn a_file_cut_short_does_not_stop_the_app() {
    let test = Test::signed_in();
    let path = test.folder.path().join("profile.json");
    let Test { fake, core, folder, _turn } = test;
    Core::stop(std::time::Duration::from_secs(5));
    drop(core);
    let whole = fs::read(&path).unwrap();
    fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    let test = Test { core: start(&folder, &fake).unwrap(), fake, folder, _turn };
    assert_eq!(test.view(View::Account)["state"], "guest");
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    assert_eq!(test.names(View::Addons), ["Films", "More"]);
}

#[test]
fn a_file_out_of_reach_stops_the_start_and_survives() {
    let test = Test::signed_in();
    let path = test.folder.path().join("profile.json");
    let Test { fake, core, folder, _turn } = test;
    Core::stop(std::time::Duration::from_secs(5));
    drop(core);
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(start(&folder, &fake).is_err());
    assert!(Core::running().is_none());

    fs::remove_dir(&path).unwrap();
    fs::write(&path, saved).unwrap();
    let test = Test { core: start(&folder, &fake).unwrap(), fake, folder, _turn };
    assert_eq!(test.view(View::Account)["state"], "signedIn");
}

// Finding something

fn with_finder() -> Test {
    let test = Test::start();
    test.fake.world().addons = vec![films(), finder(), guide()];
    let series = kept("s1", "series", "Series s1", "s1:1:1", 60_000, 1_200_000);
    test.fake.world().library.insert("s1".into(), series);
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    test
}

fn list<'a>(value: &'a Value, key: &str) -> Vec<&'a Value> {
    value.as_array().unwrap().iter().map(|item| &item[key]).collect()
}

#[test]
fn a_search_asks_every_addon_that_can() {
    let test = with_finder();
    assert_eq!(test.view(View::Search), Value::Null);
    test.fake.world().broken = vec!["guide.example/catalog"];
    test.send(json!({ "search": { "text": " film one " } }));
    let search = test.view(View::Search);
    assert_eq!((&search["text"], &search["state"]), (&json!("film one"), &json!("ready")));
    assert_eq!(
        list(&search["rows"], "id"),
        ["example.Finder/movie/all", "example.Guide/movie/find"]
    );
    assert_eq!(list(&search["rows"], "state"), ["ready", "failed"]);
    assert_eq!(list(&search["rows"][0]["items"], "id"), ["a1", "a2"]);
    assert!(test.fake.sent("films.example/catalog").is_empty());

    // What failed is tried again, and the rest is kept.
    test.fake.world().broken.clear();
    test.send(json!({ "refresh": {} }));
    assert_eq!(list(&test.view(View::Search)["rows"], "state"), ["ready"]);

    test.send(json!({ "search": { "text": "nothing" } }));
    let search = test.view(View::Search);
    assert_eq!((&search["state"], &search["rows"]), (&json!("empty"), &json!([])));

    // It only failed when nobody answered.
    test.fake.world().broken = vec!["guide.example/catalog"];
    test.send(json!({ "search": { "text": "nothing else" } }));
    let search = test.view(View::Search);
    assert_eq!((&search["state"], &search["problem"]), (&json!("empty"), &Value::Null));
    assert_eq!(list(&search["rows"], "state"), ["failed"]);
    test.fake.world().broken.push("finder.example/catalog");
    test.send(json!({ "search": { "text": "nothing at all" } }));
    assert_eq!(test.view(View::Search)["state"], "failed");
    test.send(json!({ "closeSearch": {} }));
    assert_eq!(test.view(View::Search), Value::Null);
}

#[test]
fn addons_can_be_found_in_a_list() {
    let test = Test::start();
    let mut shop = films();
    shop["manifest"]["addonCatalogs"] = json!([
        { "type": "movie", "id": "official", "name": "Official" },
        { "type": "movie", "id": "community", "name": "Community" },
        { "type": "all", "id": "community", "name": "Community" },
    ]);
    test.fake.world().addons = vec![shop, more()];
    test.send(json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } }));
    assert_eq!(View::from_number(18), Some(View::Shop));
    assert_eq!(test.view(View::Shop), Value::Null);
    test.send(json!({ "openShop": {} }));
    let shop = test.view(View::Shop);
    assert_eq!(list(&shop["lists"], "name"), ["Community", "Official"]);
    assert_eq!(list(&shop["lists"], "selected"), [true, false]);
    assert_eq!(shop["state"], "ready");
    let items = shop["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "each once, and none for adults or for a server that isn't there");
    assert_eq!(
        (&items[0]["addon"]["name"], &items[0]["installed"]),
        (&json!("More"), &json!(true))
    );
    assert_eq!(items[1]["addon"]["gives"], json!(["rows"]));
    assert_eq!(items[1]["installed"], false);

    test.send(json!({ "removeAddon": { "url": MORE } }));
    assert_eq!(test.view(View::Shop)["items"][0]["installed"], false);
    test.send(json!({ "openShop": { "list": shop["lists"][1]["id"] } }));
    let shop = test.view(View::Shop);
    assert_eq!(list(&shop["lists"], "selected"), [false, true]);
    assert_eq!(shop["items"][0]["addon"]["name"], "Films");
    assert!(test.try_send(json!({ "openShop": { "list": "gone" } })).is_err());
    test.send(json!({ "closeShop": {} }));
    assert_eq!(test.view(View::Shop), Value::Null);
}

#[test]
fn discover_goes_by_type_catalogue_and_filter() {
    let test = with_finder();
    assert_eq!(test.view(View::Discover), Value::Null);
    test.send(json!({ "openDiscover": {} }));
    let discover = test.view(View::Discover);
    assert_eq!(list(&discover["types"], "name"), ["movie", "series"]);
    assert_eq!(list(&discover["types"], "selected"), [true, false]);
    assert_eq!(list(&discover["catalogues"], "name"), ["Popular", "Broken", "Everything"]);
    assert_eq!(list(&discover["catalogues"], "addon"), ["Films", "Films", "Finder"]);
    assert_eq!(discover["items"].as_array().unwrap().len(), 100);
    assert_eq!(discover["hasMore"], false);

    test.send(json!({ "openDiscover": { "choice": discover["catalogues"][2]["id"] } }));
    let discover = test.view(View::Discover);
    assert_eq!(list(&discover["catalogues"], "selected"), [false, false, true]);
    assert_eq!(list(&discover["items"], "id"), ["a1", "a2"]);
    assert_eq!(discover["hasMore"], true);
    let genres = &discover["filters"][0];
    assert_eq!(genres["name"], "genre");
    assert_eq!(list(&genres["options"], "name"), ["", "Drama", "Comedy"]);

    test.send(json!({ "moreOfDiscover": {} }));
    let more = test.view(View::Discover);
    assert_eq!(list(&more["items"], "id"), ["a1", "a2", "a3"], "a title counts once");

    test.send(json!({ "openDiscover": { "choice": genres["options"][1]["id"] } }));
    let drama = test.view(View::Discover);
    assert_eq!(list(&drama["items"], "id"), ["a1"]);
    assert_eq!(list(&drama["filters"][0]["options"], "selected"), [false, true, false]);

    let problem = test.try_send(json!({ "openDiscover": { "choice": "gone" } }));
    assert!(problem.is_err());
    test.send(json!({ "closeDiscover": {} }));
    assert_eq!(test.view(View::Discover), Value::Null);
}

#[test]
fn a_row_opens_whole_in_discover() {
    let test = with_finder();
    test.send(json!({ "openBoard": {} }));
    test.send(json!({ "openDiscover": { "choice": "example.Finder/movie/all" } }));
    let discover = test.view(View::Discover);
    assert_eq!(list(&discover["catalogues"], "selected"), [false, false, true]);
    assert_eq!(list(&discover["items"], "id"), ["a1", "a2"]);
}

#[test]
fn the_calendar_has_the_episodes_of_a_month() {
    let test = with_finder();
    test.fake.world().broken = vec!["/soon/"];
    test.send(json!({ "openCalendar": { "year": 2021, "month": 1 } }));
    assert_eq!(test.view(View::Calendar)["state"], "failed");
    test.fake.world().broken.clear();
    test.send(json!({ "refresh": {} }));
    let calendar = test.view(View::Calendar);
    assert_eq!((&calendar["year"], &calendar["month"]), (&json!(2021), &json!(1)));
    assert_eq!(calendar["state"], "ready");
    assert_eq!(list(&calendar["episodes"], "id"), ["s1:1:2", "s1:1:3", "s1:1:4"], "by date");
    let episode = &calendar["episodes"][1];
    assert_eq!((&episode["title"], &episode["name"]), (&json!("s1"), &json!("Series s1")));
    assert_eq!((&episode["season"], &episode["episode"]), (&json!(1), &json!(3)));
    assert_eq!(episode["released"], 1_611_111_600);

    test.send(json!({ "openCalendar": {} }));
    assert_eq!(test.view(View::Calendar)["episodes"], json!([]));
    assert_eq!(test.fake.sent("/soon/").len(), 2, "one answer is enough for every month");
    assert!(test.try_send(json!({ "openCalendar": { "year": 2021, "month": 13 } })).is_err());
    test.send(json!({ "closeCalendar": {} }));
    assert_eq!(test.view(View::Calendar), Value::Null);
}
