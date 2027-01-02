//! Of Tests/PlayerLogicTests.swift, TorrentTests.swift, SealTests.swift, SavedDataTests.swift and MacTests.swift what is about links and files.

use super::*;
use crate::core::Url;
use crate::torrents::{Magnet, TorrentFile};
use pplay_base::seal::{Problem, Seal};
use pplay_base::{AppLanguage, Settings};
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

const HASH: &str = "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c";

fn url(name: &str) -> Url { Url::parse(&format!("https://example.com/{name}.mkv")).unwrap() }
fn open() -> RecentLinks { RecentLinks::with(|| Ok(Seal::new(None))) }
fn sealed(by: u8) -> RecentLinks { RecentLinks::with(move || Ok(Seal::new(Some(&[by; 32])))) }
fn names(links: &RecentLinks) -> Vec<String> {
    links.links().iter().map(|link| link.url.path_segments().unwrap().next_back().unwrap().trim_end_matches(".mkv").to_owned()).collect()
}
fn torrent_file(index: i64, name: &str) -> TorrentFile { TorrentFile { index, name: name.into(), path: name.into(), length: 1 } }
fn magnet(text: &str) -> Magnet { Magnet::read(text).unwrap() }

// Links

#[test]
fn remembers_the_place_across_launches() {
    Settings::alone();
    let first = open();
    assert_eq!(first.open(&url("a")).start, 0.0);
    first.progress(&url("a"), 300.0, 1000.0);
    assert_eq!(open().open(&url("a")).start, 300.0);
}

#[test]
fn newest_first_without_repeats_and_limited() {
    Settings::alone();
    let recents = open();
    for number in 0..40 { recents.open(&url(&number.to_string())); }
    recents.open(&url("39"));
    recents.open(&url("20"));
    let names = names(&recents);
    assert!(names.len() == RecentLinks::LIMIT && names[0] == "20");
    assert_eq!(names.iter().collect::<HashSet<_>>().len(), RecentLinks::LIMIT);
    recents.remove(&url("20"));
    assert_eq!(recents.links().len(), RecentLinks::LIMIT - 1);
    recents.clear();
    assert!(open().links().is_empty());
}

#[test]
fn survives_damaged_data() {
    Settings::alone();
    Settings::set("RecentLinks", b"nonsense".to_vec());
    assert!(open().links().is_empty());
}

#[test]
fn links_opened_lately_survive_an_update() {
    Settings::alone();
    let links = open();
    for name in ["a", "b", "c"] { links.open(&url(name)); }
    let mut list: Vec<serde_json::Value> = Settings::json("RecentLinks").unwrap();
    for link in &mut list { link.as_object_mut().unwrap().remove("duration"); }
    list[1]["url"] = 7.into();
    Settings::set_json("RecentLinks", &list);
    assert_eq!(names(&open()), ["c", "a"], "only the damaged one is gone");
}

// Torrents

#[test]
fn keeps_one_entry_for_the_same_files() {
    Settings::alone();
    AppLanguage::set("en");
    let recents = open();
    let item = recents.open_magnet(magnet(&format!("magnet:?xt=urn:btih:{HASH}&dn=Show&tr=udp://a.example")));
    assert_eq!(item.title, "Show");
    recents.plays(&torrent_file(1, "Show.E2.mkv"), &item.url);
    recents.progress(&item.url, 300.0, 1000.0);
    let again = recents.open_magnet(magnet(&format!("magnet:?xt=urn:btih:{}&tr=udp://b.example", HASH.to_uppercase())));
    assert_eq!(recents.links().len(), 1);
    assert!(again.start == 300.0 && again.title == "Show E2");
    let magnet = again.magnet.unwrap();
    assert_eq!(magnet.file, Some(1));
    assert_eq!(magnet.trackers, ["udp://b.example", "udp://a.example"]);
}

#[test]
fn another_file_starts_from_the_beginning() {
    Settings::alone();
    let (recents, first, second) = (open(), torrent_file(0, "Show.E1.mkv"), torrent_file(1, "Show.E2.mkv"));
    let url = recents.open_magnet(magnet(HASH)).url;
    recents.plays(&first, &url);
    recents.progress(&url, 300.0, 1000.0);
    recents.plays(&first, &url);
    assert_eq!(recents.links()[0].position, 300.0);
    recents.plays(&second, &url);
    assert_eq!(recents.links()[0].position, 0.0);
    recents.progress(&url, 400.0, 1000.0);
    assert_eq!(recents.open_magnet(magnet(&format!("magnet:?xt=urn:btih:{HASH}&so=0"))).start, 0.0);
}

#[test]
fn survives_the_next_launch() {
    Settings::alone();
    let magnet = magnet(&format!("magnet:?xt=urn:btih:{HASH}&tr=udp://a.example"));
    open().open_magnet(magnet.clone());
    let link = open().links()[0].clone();
    assert!(link.magnet == Some(magnet) && link.url.scheme() == "magnet");
}

// The seal

#[test]
fn links_opened_lately_are_sealed_and_those_from_before_stay() {
    Settings::alone();
    let link = |name: &str| Url::parse(&format!("https://cdn.example/MYKEY/{name}.mkv")).unwrap();
    let before = open();
    for name in ["a", "b"] { before.open(&link(name)); }
    before.progress(&link("b"), 300.0, 1000.0);
    assert!(Settings::data("RecentLinks").is_some());

    let now = sealed(1);
    assert_eq!(now.links(), before.links());
    assert!(Settings::data("RecentLinks").is_none());
    assert_eq!(now.open(&link("b")).start, 300.0);
    let closed = Settings::data("RecentLinksSealed").unwrap();
    assert!(!closed.windows(5).any(|part| part == b"MYKEY"));
    assert_eq!(sealed(1).links(), now.links());

    // They lay open again for a while.
    open().open(&link("c"));
    assert_eq!(names(&sealed(1)), ["c", "b", "a"]);
    assert!(sealed(2).links().is_empty());
}

#[test]
fn links_opened_while_the_key_cannot_be_read_replace_nothing() {
    Settings::alone();
    sealed(1).open(&url("a"));
    let is_locked = Rc::new(Cell::new(true));
    let locked = is_locked.clone();
    let links = RecentLinks::with(move || {
        if locked.get() { Err(Problem { is_for_good: false, words: "closed".into() }) } else { Ok(Seal::new(Some(&[1; 32]))) }
    });
    links.open(&url("b"));
    assert_eq!(names(&sealed(1)), ["a"]);
    is_locked.set(false);
    links.open(&url("b"));
    assert_eq!(names(&sealed(1)), ["b", "a"]);
}

// Files

#[test]
fn a_file_brings_the_subtitles_beside_it() {
    let folder = std::env::temp_dir().join(format!("pplay-file-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for name in ["The.Film.mkv", "The.Film.srt", "The.Film.de.srt", "The.Film.forced.ass", "The.Film 2.srt", "Other.srt", "The.Film.txt"] {
        std::fs::write(folder.join(name), b"").unwrap();
    }
    let item = FilmFile::item(&folder.join("The.Film.mkv"), 12.0).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(item.title == "The Film" && item.start == 12.0);
    assert_eq!(item.subtitles.iter().map(|one| one.title.as_str()).collect::<Vec<_>>(), ["The.Film.de.srt", "The.Film.forced.ass", "The.Film.srt"]);
    assert_eq!(item.subtitles.iter().map(|one| one.language.as_str()).collect::<Vec<_>>(), ["de", "", ""]);
}
