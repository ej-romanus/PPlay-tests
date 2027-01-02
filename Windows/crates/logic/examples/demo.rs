//! Signs in to the made-up account of scripts/demo and prints what Home and the library have, without any window:
//!
//! ```sh
//! python3 scripts/demo/server.py &
//! cd Windows && PPLAY_DEMO=http://127.0.0.1:7777 cargo run -p pplay-logic --example demo
//! ```

#[cfg(debug_assertions)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use pplay_base::exec::run_until;
    use pplay_base::{Settings, places};
    use pplay_logic::core::{Core, Demo};

    if Demo::server().is_none() { return Err("PPLAY_DEMO has to say where the demo server is".into()) }
    // Nothing of whoever runs this is read or changed.
    let folder = std::env::temp_dir().join(format!("pplay-demo-{}", std::process::id()));
    places::use_root(&folder);
    Settings::alone();
    let done = run_until(shown());
    run_until(Core::shared().stop());
    std::fs::remove_dir_all(&folder)?;
    done.map_err(Into::into)
}

/// The demo is only in builds that are for looking at things.
#[cfg(not(debug_assertions))]
fn main() { eprintln!("The demo isn't in a build for release") }

#[cfg(debug_assertions)]
async fn shown() -> Result<(), String> {
    use pplay_base::exec::millis;
    use pplay_logic::core::{AccountState, Core, CoreCommand, Demo, LibrarySort, LoadState, Phase};
    use pplay_logic::home::{HomeNow, HomeShown};
    use pplay_logic::library::{LibraryFilter, LibraryOrder, SearchNames};
    use rustc_hash::FxHashSet;
    use std::time::Instant;

    let (core, began) = (Core::shared(), Instant::now());
    core.start();
    while core.phase.peek() == Phase::Starting { millis(1).await }
    if let Phase::Failed(problem) = core.phase.peek() { return Err(problem) }
    println!("The core is ready after {} ms", began.elapsed().as_millis());
    for _ in 0..1000 {
        if Demo::shared().has_viewer.peek() { break }
        millis(10).await;
    }
    core.settle().await;
    let account = core.account.peek();
    if account.state != AccountState::SignedIn { return Err("Nobody could be signed in".into()) }
    println!("{} is signed in after {} ms, with {} add-ons", account.email.unwrap_or_default(), began.elapsed().as_millis(), core.addons.peek().len());

    core.send(CoreCommand::OpenBoard {});
    core.settle().await;
    let (forgetting, mut home) = (FxHashSet::default(), None);
    // As the page does it while someone goes down: each row brings in those that come after it.
    loop {
        let Some(now) = HomeNow::of(core, &forgetting) else { return Err("Home doesn't know whose it is".into()) };
        let shown = HomeShown::new(&now, home.as_ref());
        let ahead: Vec<usize> = shown.rows.iter().filter(|row| row.is_waiting).filter_map(|row| row.place)
            .filter(|place| now.board.get(*place).is_some_and(|row| row.state == LoadState::Waiting)).take(2).collect();
        let described = shown.wanted(&[]);
        home = Some(shown);
        if ahead.is_empty() {
            core.send(CoreCommand::Describe { titles: described });
            core.settle().await;
            break;
        }
        for place in ahead { core.send(CoreCommand::ShowRows { from: place, to: place }) }
        core.settle().await;
    }
    let Some(now) = HomeNow::of(core, &forgetting) else { return Err("Home doesn't know whose it is".into()) };
    let home = HomeShown::new(&now, home.as_ref());

    println!("\nHome, after {} ms", began.elapsed().as_millis());
    if let Some(card) = home.featured_card() {
        println!("  {} [{}] {}", card.title.name, card.play_label(), card.facts().join(", "));
    }
    println!("  Continue watching");
    for card in home.kept_cards() { println!("    {}: {}", card.title.name, card.detail().unwrap_or_default()) }
    for row in home.rows_below() {
        let names: Vec<&str> = row.items.iter().map(|poster| poster.name.as_str()).collect();
        println!("  {} ({}): {}", row.name, names.len(), names.join(", "));
    }

    core.send(CoreCommand::OpenLibrary { r#type: None, sort: Some(LibrarySort::LastWatched.into()) });
    core.send(CoreCommand::WholeLibrary {});
    core.settle().await;
    let library = core.library.peek();
    println!("\nLibrary ({})", library.items.len());
    for title in LibraryOrder::Name.sort(library.items.clone()).await.iter() { println!("  {} [{}] {}", title.name, title.seen().raw(), title.spoken_place()) }
    let filter = LibraryFilter { text: "the".into(), seen: None };
    let found =
        filter.of(&library.items, &LibraryFilter::names(library.items.iter().map(|title| title.name.clone()).collect(), SearchNames::default().into()).await);
    println!("\nWith \"the\" in its name: {}", found.iter().map(|title| title.name.as_str()).collect::<Vec<_>>().join(", "));
    Ok(())
}
