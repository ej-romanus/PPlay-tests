//! Add-ons and the account's service send what they like. Whatever that is, the app may not stop: in the app, the core has no way
//! to go on after a mistake of its own.

mod fake;

use std::sync::Mutex;

use fake::{films, finder, guide, kept, more, Nonsense, Test, PASSWORD};
use pplay_core::View;
use serde_json::{json, Value};

static MISTAKES: Mutex<Vec<String>> = Mutex::new(vec![]);

/// Everything the app can show, asked for as it does. Whatever was refused doesn't matter.
fn walk(seed: u64) {
    let mut dice = Nonsense(seed, 1);
    let test = Test::start();
    {
        let mut world = test.fake.world();
        world.addons = vec![films(), more(), finder(), guide()];
        for (id, kind, video) in
            [("f1", "movie", "f1"), ("s1", "series", "s1:1:1"), ("s2", "series", "s2:1:9")]
        {
            world.library.insert(id.into(), kept(id, kind, id, video, 60_000, 1_200_000));
        }
    }
    let look = |test: &Test| {
        for view in View::ALL {
            let view: Value = serde_json::from_slice(&test.core.view(view)).expect("JSON");
            sizes_are_possible(&view);
        }
    };
    let send = |command: Value| {
        _ = test.try_send(command);
        test.settle();
        look(&test);
    };
    let sign_in = json!({ "signIn": { "email": "viewer@example.com", "password": PASSWORD } });
    // Hardly anyone gets past a sign-in that goes wrong, so mostly it doesn't.
    if !seed.is_multiple_of(5) {
        send(sign_in.clone());
    }
    test.fake.world().nonsense = Some(Nonsense(seed, [12, 60, 300][seed as usize % 3]));
    send(if !seed.is_multiple_of(5) { json!({ "refresh": {} }) } else { sign_in });
    send(json!({ "openBoard": {} }));
    send(json!({ "showRows": { "from": 0, "to": 9 } }));
    send(json!({ "openLibrary": {} }));
    send(json!({ "openCalendar": { "year": 2020, "month": 1 } }));
    send(json!({ "openDiscover": {} }));
    send(json!({ "moreOfDiscover": {} }));
    send(json!({ "search": { "text": "é" } }));
    send(
        json!({ "describe": { "titles": [{ "type": "movie", "id": "f1" }, { "type": "series", "id": "s1" }] } }),
    );
    send(json!({ "follow": { "type": "series", "id": "s1" } }));
    for (kind, id, video) in [("movie", "f1", Value::Null), ("series", "s1", json!("s1:1:1"))] {
        send(json!({ "openTitle": { "type": kind, "id": id, "video": video } }));
        send(json!({ "addToLibrary": {} }));
        let sources: Value = serde_json::from_slice(&test.core.view(View::Sources)).unwrap();
        let groups = sources["groups"].as_array().into_iter().flatten();
        let ids: Vec<Value> = groups
            .flat_map(|group| group["items"].as_array().into_iter().flatten())
            .map(|item| item["id"].clone())
            .collect();
        for source in ids.iter().take(4) {
            send(json!({ "resolve": { "source": source } }));
            send(json!({ "play": { "source": source } }));
            send(json!({ "renew": { "source": source } }));
            let positions = [600.0, 0.0, -1.0, 1e300, 5400.0];
            let position = positions[dice.below(5) as usize];
            send(json!({ "paused": { "paused": false } }));
            send(
                json!({ "played": { "position": position, "length": positions[dice.below(5) as usize] } }),
            );
            send(json!({ "skipped": { "position": position, "length": 5400.0 } }));
            send(json!({ "ended": {} }));
            send(json!({ "closePlayer": {} }));
        }
        send(json!({ "setWatched": { "watched": true } }));
        send(json!({ "setWatched": { "watched": false, "season": 1 } }));
        send(json!({ "watchedUpTo": { "video": "s1:1:2" } }));
    }
    send(json!({ "findAddon": { "url": "https://finder.example/manifest.json" } }));
    send(json!({ "installAddon": {} }));
    send(json!({ "openShop": {} }));
    send(json!({ "refresh": {} }));
    // What was kept of all this has to be readable too.
    let test = test.restart();
    _ = test.try_send(json!({ "openBoard": {} }));
    test.settle();
    look(&test);
}

/// The app adds them up in 64 bits, which would stop it if they didn't fit.
fn sizes_are_possible(view: &Value) {
    match view {
        Value::Array(items) => items.iter().for_each(sizes_are_possible),
        Value::Object(fields) => {
            if let Some(size) = fields.get("size").filter(|size| size.is_number()) {
                assert!(size.as_u64().is_some_and(|size| size < 1 << 50), "a size of {size}");
            }
            fields.values().for_each(sizes_are_possible);
        }
        _ => {}
    }
}

#[test]
fn whatever_servers_answer_the_app_goes_on() {
    std::panic::set_hook(Box::new(|mistake| {
        MISTAKES.lock().unwrap().push(mistake.to_string());
    }));
    // More on request: NONSENSE=5000 cargo test --test nonsense
    let from = |name: &str, usual| {
        std::env::var(name).ok().and_then(|text| text.parse().ok()).unwrap_or(usual)
    };
    let first = from("NONSENSE_FROM", 0);
    let mut failed = vec![];
    for seed in first..first + from("NONSENSE", 60) {
        let ended = std::panic::catch_unwind(|| walk(seed)).is_err();
        let mistakes = std::mem::take(&mut *MISTAKES.lock().unwrap());
        if ended || !mistakes.is_empty() {
            failed.push(format!("{seed}: {}", mistakes.first().cloned().unwrap_or_default()));
        }
    }
    _ = std::panic::take_hook();
    assert!(failed.is_empty(), "{} of them went wrong:\n{}", failed.len(), failed.join("\n"));
}
