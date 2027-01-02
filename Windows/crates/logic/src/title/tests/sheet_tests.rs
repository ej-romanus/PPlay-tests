//! The list of sources as the viewer uses it, on sources that are made up.

use super::source_help::*;
use crate::core::tests::world::{open, sign_in, with_core};
use crate::core::{Core, LoadState, Source, SourceKind, Sources, Title};
use crate::shell::{FilmAbout, TitleRef};
use crate::title::*;
use pplay_base::exec::millis;
use pplay_base::{Settings, clock};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

fn film() -> TitleRef { TitleRef::new("movie", "tt1", "Kestrel Station") }

fn copy(id: &str, height: i64, size: f64) -> Source { source("Cloud").file(&format!("Kestrel.Station.2020.{height}p.WEB.x264-{id}.mkv")).size(gigabytes(size))
    .id(id) }

fn all(items: &[Source], last: Option<&str>, state: LoadState) -> Sources { Sources { video: "tt1".into(), ..sources_with(items, last, state) } }

/// Its page had it opened already, so nobody asks the core for it.
fn begun(core: &'static Core) -> &'static Core {
    core.title.put(Some(Arc::new(Title { id: "tt1".into(), r#type: "movie".into(), ..Title::default() })));
    core.sources.put(Some(Arc::new(all(&[], None, LoadState::Loading))));
    core
}

async fn give(core: &'static Core, sources: Sources) {
    core.sources.put(Some(Arc::new(sources)));
    millis(40).await;
}

fn start() -> SheetStart {
    SheetStart { title: film(), about: FilmAbout { title: "Kestrel Station".into(), ..FilmAbout::default() }, can_download: true, can_add_addons: true,
        ..SheetStart::default() }
}

fn ids(sheet: &SourceSheet) -> Vec<String> { sheet.rows().iter().map(|one| one.id().to_owned()).collect() }

#[test]
fn what_play_takes_leads_the_list() {
    with_core(async |core, _| {
        let sheet = SourceSheet::new(begun(core), start(), || false);
        assert!(sheet.is_new && Settings::int("SourceHintTimes") == Some(1));
        give(core, all(&[copy("a", 720, 1.0), copy("b", 1080, 4.0), copy("c", 1080, 2.0)], None, LoadState::Ready)).await;
        assert!(sheet.is_done() && sheet.count().as_deref() == Some("3 sources") && sheet.subject() == "Kestrel Station");
        let taken = sheet.taken().unwrap();
        let rows = sheet.rows();
        assert!(rows.len() == 3 && rows[0].id() == taken);
        assert!(sheet.marks(&rows[0], Some(&taken)).contains(&"Play takes this one".to_owned()));
        // Each of them stands there once.
        let mut once = ids(&sheet);
        once.sort();
        assert_eq!(once, ["a", "b", "c"]);
        // Whoever takes the best wants the best the next time too.
        let keeps = |choice| match sheet.tap(choice) { Some(SheetAct::Play { keeps, .. }) => keeps, other => panic!("{other:?}") };
        assert!(!keeps(&rows[0]) && keeps(rows.iter().find(|row| row.id() == "a").unwrap()));
        let best = sheet.listed.peek().picks(SourceAim::saved())[0].to_owned();
        assert_eq!(best, rows[0].id());
        // In one of its parts nothing leads.
        let (part, _, _) = sheet.parts().into_iter().find(|(part, _, is_off)| *part != SourcePart::All && !is_off).unwrap();
        sheet.choose_part(part);
        assert!(sheet.leading().is_empty());
        sheet.show_all();
        assert!(!sheet.leading().is_empty());
    });
}

#[test]
fn what_comes_late_goes_to_the_end_and_a_tap_waits_for_a_new_first_row() {
    with_core(async |core, _| {
        let sheet = SourceSheet::new(begun(core), start(), || true);
        give(core, all(&[copy("a", 720, 1.0), copy("c", 720, 1.5)], None, LoadState::Loading)).await;
        assert!(sheet.plays_download.peek() && sheet.taken().is_none(), "Play goes for the download");
        let old = sheet.rows();
        clock::turn(Duration::from_secs(3));
        give(core, all(&[copy("a", 720, 1.0), copy("c", 720, 1.5), copy("d", 480, 0.5), copy("b", 1080, 4.0)], None, LoadState::Ready)).await;
        // The best of them came, so another one stands where the finger is.
        assert!(sheet.tap(&old[0]).is_none());
        clock::turn(Duration::from_millis(500));
        assert!(sheet.tap(&old[0]).is_some());
        let sorted: Vec<String> = { sheet.sort_again(); ids(&sheet) };
        assert!(sorted.len() == 4 && sheet.new_above().is_none() && sheet.top.peek() == 1);
    });
}

#[test]
fn a_page_opens_and_a_source_has_a_menu() {
    with_core(async |core, _| {
        let sheet = SourceSheet::new(begun(core), start(), || false);
        let page = Source { page: crate::core::Url::parse("https://site.example/watch").ok(), ..source("Site").kind(SourceKind::Page).id("p") };
        give(core, all(&[copy("a", 720, 1.0), page], None, LoadState::Ready)).await;
        let listed = sheet.shown.peek_with(|shown| shown.all().to_vec());
        let choice = |id: &str| listed.iter().find(|one| one.id() == id).unwrap();
        assert!(matches!(sheet.pick(choice("p"), None), Some(SheetAct::Open(_))) && sheet.menu(choice("p"), false).is_empty());
        let menu = sheet.menu(choice("a"), true);
        assert!(menu.contains(&SheetLine::Play("Play".into())) && menu.last() == Some(&SheetLine::Download("Download this one instead".into())));
        assert!(menu.iter().any(|line| matches!(line, SheetLine::File(file) if file.contains("720p"))));
    });
}

#[test]
fn nothing_has_reasons() {
    with_core(async |core, _| {
        let sheet = SourceSheet::new(begun(core), start(), || false);
        let title = || sheet.nothing().unwrap().words.title;
        give(core, all(&[], None, LoadState::Failed)).await;
        assert_eq!((title(), sheet.silent(), sheet.count()), ("Your add-ons didn’t answer".into(), vec!["Home Cloud didn’t answer".to_owned()], None));
        core.is_offline.set(true);
        assert_eq!(title(), "You’re offline");
        core.is_offline.set(false);
        give(core, all(&[], None, LoadState::Empty)).await;
        // The made-up add-on isn't there yet, and what everyone begins with has little.
        assert_eq!(title(), if core.may_have_much() { "No add-on has this one yet" } else { "No add-on has sources yet" });
        give(core, all(&[], None, LoadState::Loading)).await;
        assert!(sheet.nothing().is_none());
    });
}

#[test]
fn the_list_and_the_page_read_the_cores_own_sources() {
    with_core(async |core, _| {
        sign_in(core).await;
        let title = TitleRef::new("movie", "f1", "Film f1");
        let sheet = SourceSheet::new(core, SheetStart { title: title.clone(), ..start() }, || false);
        // Nobody had opened it, so the list did.
        core.settle().await;
        millis(40).await;
        assert!(core.title.peek().is_some_and(|open| open.id == "f1") && sheet.shown.peek_with(|shown| shown.all().len()) == 3);
        let sources = Rc::new(TitleSources::default());
        let _reader = SourcesReader::new(core, title.clone(), || Some("f1".into()), || false, sources.clone());
        millis(40).await;
        assert!(matches!(sources.step.peek(), SourceStep::Found(_)) && sources.best().is_some() && !sources.is_hopeless());
        // Asked once more, the list empties and fills again.
        sheet.ask_again();
        assert!(sheet.read.peek().is_none());
        core.settle().await;
        millis(200).await;
        core.settle().await;
        millis(40).await;
        assert!(sheet.read.peek().is_some());
        // Another title is none of its business.
        open(core, "movie", "f3").await;
        millis(40).await;
        assert_eq!(core.title.peek().unwrap().id, "f1", "it asks for its own once more");
    });
}
