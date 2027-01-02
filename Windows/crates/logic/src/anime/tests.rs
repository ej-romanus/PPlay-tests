use super::*;
use crate::core::{Details, Episode, LoadState, Source, Sources, Title};
use crate::title::tests::source_help::*;
use crate::title::{Season, SourceAim, SourceChoice, SourceChooser, SourceTaste, TitleWords};
use pplay_base::exec::run_until;
use pplay_base::{AppLanguage, Date};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

const ONE: &str = r#"{"anilist": 16498, "myanimelist": 16498, "kitsu": 7442, "imdb": "tt2560140", "media": "TV", "thetvdb-season": 1}"#;

fn seasons() -> String {
    format!(r#"[{ONE}, {{"anilist": 20958, "myanimelist": 25777, "kitsu": 8671, "imdb": "tt2560140", "media": "TV", "thetvdb-season": 2}},
        {{"anilist": 99147, "kitsu": 13569, "imdb": "tt2560140", "media": "TV", "thetvdb-season": 3}},
        {{"anilist": 104578, "kitsu": 41982, "imdb": "tt2560140", "media": "TV", "thetvdb-season": 3}},
        {{"anilist": null, "kitsu": 1, "imdb": "tt2560140", "media": "SPECIAL", "thetvdb-season": 0}}]"#)
}

/// Shaped as open-source clients of SeaDex read it. The names are invented.
const RELEASES: &str = r#"
    {"items": [
      {"alID": 16498, "expand": {"trs": [
        {"infoHash": "0123456789ABCDEF0123456789abcdef01234567", "releaseGroup": "Paper Lantern", "isBest": true, "tags": ["Dual Audio"],
         "files": [{"length": 4831838208, "name": "Season 1/[Paper Lantern] Wall - 01 (BD 1080p HEVC FLAC) [1A2B3C4D].mkv"},
                   {"length": 9000, "name": "Season 1/notes.txt"}]},
        {"infoHash": "<redacted>", "releaseGroup": "KITE", "isBest": false, "tags": [],
         "files": [{"length": 1503238553, "name": "Wall.S01E01.1080p.BluRay.x265-KITE.mkv"}]},
        {"infoHash": "<redacted>", "releaseGroup": "Ruined", "isBest": true, "tags": ["Broken"], "files": []}]}},
      {"alID": 20958, "expand": {"trs": [
        {"infoHash": "ffffffffffffffffffffffffffffffffffffffff", "releaseGroup": "Second", "isBest": true, "tags": null,
         "files": [{"length": 734003200, "name": "[Second] Wall S2 - 01 (WEB 720p).mkv"}]}]}},
      {"alID": 5, "expand": {}}, 7]}"#;

/// Stands in for the two public lists. It counts what it is asked.
struct Lists { asked: RefCell<Vec<String>>, status: Cell<u16>, now: Cell<Date>, folder: PathBuf }

impl Lists {
    fn new() -> Rc<Lists> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!("pplay-anime-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        Rc::new(Lists { asked: RefCell::default(), status: Cell::new(200), now: Cell::new(Date::from_1970(1_800_000_000.0)), folder })
    }

    fn fetch(self: &Rc<Lists>) -> Fetch {
        let asked = self.clone();
        Rc::new(move |address| {
            asked.asked.borrow_mut().push(address.to_string());
            let text = if address.host_str() != Some("arm.haglund.dev") {
                RELEASES.to_owned()
            } else if address.as_str().contains("tt2560140") {
                seasons()
            } else if address.path().ends_with("/ids") {
                ONE.to_owned()
            } else {
                "null".to_owned()
            };
            let status = asked.status.get();
            Box::pin(async move { Some((status, text.into_bytes())) })
        })
    }

    fn clock(self: &Rc<Lists>) -> Now { let lists = self.clone(); Rc::new(move || lists.now.get()) }
    fn index(self: &Rc<Lists>) -> AnimeIndex { AnimeIndex::with(self.folder.join("index.json"), self.fetch(), self.clock()) }
    fn library(self: &Rc<Lists>) -> ReleaseLibrary { ReleaseLibrary::with(self.index(), self.folder.join("releases.json"), self.fetch(), self.clock()) }

    fn counts(self: &Rc<Lists>) -> AnimeCounts { AnimeCounts::with(self.folder.join("counts.json"), self.index()) }
    fn count(&self) -> usize { self.asked.borrow().len() }
}

impl Drop for Lists { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.folder); } }

fn texts(all: &[&str]) -> Vec<String> { all.iter().map(|one| (*one).to_owned()).collect() }

fn is_anime(index: &AnimeIndex, video: &'static str, genres: &[&str]) -> bool {
    let (index, genres) = (index.clone(), texts(genres));
    run_until(async move { index.is_anime(video, &genres).await })
}

fn entries(index: &AnimeIndex, video: &'static str) -> Option<Vec<AnimeEntry>> {
    let index = index.clone();
    run_until(async move { index.entries(video, &texts(&["Animation"])).await })
}

fn store(index: &AnimeIndex) { let index = index.clone(); run_until(async move { index.flush().await }) }

#[test]
fn reads_the_ids_that_sites_use() {
    let said = |id: &str| AnimeNumber::of(id).map(|number| format!("{} {}", number.key(), number.season.map_or("-".to_owned(), |season| season.to_string())));
    for (id, expected) in [
        ("tt2560140:3:5", "imdb:tt2560140 3"),
        ("tt5311514", "imdb:tt5311514 -"),
        ("tt2560140:0:1", "imdb:tt2560140 0"),
        ("tmdb:1429:2:5", "tmdb:1429 2"),
        ("kitsu:7442:5", "kitsu:7442 -"),
        ("kitsu:7442", "kitsu:7442 -"),
        ("mal:16498:12", "mal:16498 -"),
    ] {
        assert_eq!(said(id).as_deref(), Some(expected));
    }
    for odd in ["", "tt", "ttx1", "tt١٢٣", "kitsu:", "kitsu", "imdb:12", "yt_id:abc:1", "kitsu:12a", "tt12/..", "home:12:1"] {
        assert_eq!(AnimeNumber::of(odd), None)
    }
}

#[test]
fn ids_of_sites_for_anime_speak_for_themselves() {
    let lists = Lists::new();
    assert!(is_anime(&lists.index(), "kitsu:7442:5", &[]));
    assert!(is_anime(&lists.index(), "mal:16498:5", &["Drama"]));
    assert!(!is_anime(&lists.index(), "home:3:1", &["Animation"]));
    assert_eq!(lists.count(), 0);
}

#[test]
fn only_drawn_titles_are_asked_about() {
    let lists = Lists::new();
    let index = lists.index();
    assert!(!is_anime(&index, "tt2560140:1:1", &["Drama"]));
    assert!(!is_anime(&index, "tt2560140:1:1", &[]));
    assert_eq!(lists.count(), 0);
    assert!(is_anime(&index, "tt2560140:1:1", &["Action", "Animation"]));
    assert!(is_anime(&index, "tt2560140:4:9", &["animation"]));
    assert_eq!(*lists.asked.borrow(), ["https://arm.haglund.dev/api/v2/imdb?id=tt2560140&include=anilist,myanimelist,kitsu,imdb,media,thetvdb-season"]);
    // A cartoon that isn't anime.
    assert!(!is_anime(&index, "tt0114709", &["Animation"]));
    assert_eq!(entries(&index, "tt0114709"), Some(Vec::new()));
    assert_eq!(lists.count(), 2);
}

#[test]
fn answers_stay_for_a_week_and_offline() {
    let lists = Lists::new();
    let first = lists.index();
    assert!(is_anime(&first, "tt2560140:1:1", &["Animation"]));
    store(&first);
    lists.status.set(503);
    // From the device, also without the genres.
    assert!(is_anime(&lists.index(), "tt2560140:1:2", &[]));
    assert_eq!(lists.count(), 1);
    lists.now.set(lists.now.get() + 8.0 * 24.0 * 3600.0);
    let index = lists.index();
    assert!(is_anime(&index, "tt2560140:1:2", &["Animation"]));
    assert!(is_anime(&index, "tt2560140:1:3", &["Animation"]));
    assert_eq!(lists.count(), 2); // it had trouble, so it is left alone for a while
    assert_eq!(entries(&index, "tt1:1:1"), None);
    assert_eq!(lists.count(), 2);
    lists.now.set(lists.now.get() + 3600.0);
    lists.status.set(200);
    assert_eq!(entries(&index, "tt1:1:1"), Some(Vec::new()));
}

#[test]
fn reads_every_season_and_one_entry() {
    let all = AnimeIndex::read(seasons().as_bytes()).unwrap();
    assert_eq!(all.len(), 5);
    let (imdb, media) = (Some("tt2560140".to_owned()), |media: &str| Some(media.to_owned()));
    assert_eq!(all[0], AnimeEntry { anilist: Some(16498), mal: Some(16498), kitsu: Some(7442), imdb: imdb.clone(), media: media("TV"), season: Some(1) });
    assert_eq!(all[4], AnimeEntry { kitsu: Some(1), imdb, media: media("SPECIAL"), ..AnimeEntry::default() });
    assert_eq!(AnimeIndex::read(ONE.as_bytes()).map(|all| all.len()), Some(1));
    assert_eq!(AnimeIndex::read(b"null"), Some(Vec::new()));
    assert_eq!(AnimeIndex::read(b"<html>"), None);
}

#[test]
fn a_season_in_two_parts_has_two_entries() {
    let seasons = AnimeIndex::read(seasons().as_bytes()).unwrap();
    let near = |id: &str, entries: &[AnimeEntry]| {
        let mut near: Vec<i64> = ReleaseLibrary::near(entries, &AnimeNumber::of(id).unwrap()).into_iter().collect();
        near.sort_unstable();
        near
    };
    assert_eq!(near("tt2560140:3:15", &seasons), [99147, 104578]);
    assert!(near("tt2560140:9:1", &seasons).is_empty());
    assert!(near("tt2560140", &seasons).is_empty()); // not one of them is a film
    assert_eq!(near("tt2560140:9:1", &seasons[..1]), [16498]); // one long run
    assert_eq!(near("kitsu:7442:3", &seasons[..1]), [16498]);
}

// What comes after one

/// Kitsu's answer about what comes after 7442, and nothing after 8671.
fn sequel(lists: &Rc<Lists>) -> AnimeSequel {
    let fetch: Fetch = Rc::new(|address| {
        let text = match (address.host_str(), address.as_str()) {
            (Some("kitsu.io"), address) if address.contains("/7442/") => r#"{"data": [{"id": "1", "type": "mediaRelationships"}], "included": [
                {"id": "7999", "type": "anime", "attributes": {"subtype": "movie"}}, {"id": "8671", "type": "anime", "attributes": {"subtype": "TV"}}]}"#,
            (Some("kitsu.io"), _) => r#"{"data": []}"#,
            (_, address) if address.contains("source=kitsu&id=8671") || address.contains("source=myanimelist&id=25777") => {
                r#"{"anilist": 20958, "myanimelist": 25777, "kitsu": 8671}"#
            }
            _ => ONE,
        };
        Box::pin(async move { Some((200, text.as_bytes().to_vec())) })
    });
    AnimeSequel::with(lists.folder.join("sequels.json"), fetch.clone(), AnimeIndex::with(lists.folder.join("index.json"), fetch, lists.clock()), lists.clock())
}

#[test]
fn finds_the_next_season_on_the_same_site() {
    let lists = Lists::new();
    let sequel = sequel(&lists);
    let after = |id: &'static str| { let sequel = sequel.clone(); run_until(async move { sequel.after(id).await }) };
    assert_eq!(after("kitsu:7442").as_deref(), Some("kitsu:8671"), "not the film between them");
    assert_eq!(after("mal:16498").as_deref(), Some("mal:25777"));
    assert_eq!(after("anilist:16498").as_deref(), Some("anilist:20958"));
    assert_eq!(after("mal:25777"), None);
    assert_eq!(after("tt2560140"), None, "all seasons are in one series there");
}

#[test]
fn odd_answers_are_no_answer() {
    assert_eq!(AnimeSequel::read(b"[]"), None);
    assert_eq!(AnimeSequel::read(br#"{"errors": []}"#), None);
    assert_eq!(AnimeSequel::read(br#"{"data": [], "included": [{"id": "x", "type": "anime", "attributes": {"subtype": "TV"}}]}"#), Some(0));
}

// What is recommended

fn advice(library: &ReleaseLibrary, video: &'static str, genre: &str) -> Option<ReleaseAdvice> {
    let (library, genres) = (library.clone(), texts(&[genre]));
    run_until(async move { library.advice(video, &genres).await })
}

fn copy(file: &str, about: &str, size: i64, hashes: &[&str]) -> Source {
    Source { name: Some("Cloud".into()), hashes: texts(hashes), ..bare() }.file(file).about(about).size(size)
}

#[test]
fn reads_what_is_listed() {
    let releases = AnimeRelease::read(RELEASES.as_bytes()).unwrap();
    assert_eq!(releases.iter().map(|one| (&*one.group, one.is_best)).collect::<Vec<_>>(),
        [("Paper Lantern", true), ("KITE", false), ("Second", true)]); // the broken one is left out
    assert_eq!(releases[0].hash.as_deref(), Some("0123456789abcdef0123456789abcdef01234567"));
    assert_eq!(releases[1].hash, None);
    assert_eq!(releases[0].files, [ReleaseFile { name: "[Paper Lantern] Wall - 01 (BD 1080p HEVC FLAC) [1A2B3C4D].mkv".into(), size: 4_831_838_208 }]);
    assert_eq!(AnimeRelease::read(br#"{"items": []}"#), Some(vec![]));
    for odd in ["", "[]", "null", r#"{"message": "Something went wrong."}"#] { assert_eq!(AnimeRelease::read(odd.as_bytes()), None) }
}

#[test]
fn recognises_a_copy_by_its_hash_file_size_or_maker() {
    let lists = Lists::new();
    let advice = advice(&lists.library(), "tt2560140:1:1", "Animation").unwrap();
    let hashed = |hashes: &[&str]| advice.rank_of(&copy("", "", 0, hashes));
    let named = |file: &str| advice.rank_of(&copy(file, "", 0, &[]));
    assert_eq!(hashed(&["aa", "0123456789abcdef0123456789abcdef01234567"]), Some(Rank::Best));
    assert_eq!(hashed(&["ffffffffffffffffffffffffffffffffffffffff"]), Some(Rank::Best));
    assert_eq!(named("Wall.S01E01.1080p.BluRay.x265-KITE.mkv"), Some(Rank::Good));
    let about = "Wall S1\n📄 [Paper Lantern] Wall - 01 (BD 1080p HEVC FLAC) [1A2B3C4D].mkv\n💾 4.5 GB";
    assert_eq!(advice.rank_of(&copy("", about, 0, &[])), Some(Rank::Best));
    assert_eq!(advice.rank_of(&copy("01.mkv", "", 1_503_238_553, &[])), Some(Rank::Good));
    // Another episode, that SeaDex's list of files doesn't have.
    assert_eq!(named("[Paper Lantern] Wall - 02 (BD 1080p HEVC FLAC) [99999999].mkv"), Some(Rank::Best));
    assert_eq!(named("Wall.S01E07.1080p.BluRay.x265-KITE.mkv"), Some(Rank::Good));
    // The same people, but another copy.
    assert_eq!(named("[Paper Lantern] Wall - 02 (BD 720p).mkv"), None);
    assert_eq!(named("Wall.S01E07.1080p.WEB-DL.x265-KITE.mkv"), None);
    // The best of the second season says nothing about this one.
    assert_eq!(named("[Second] Wall - 02 (WEB 720p).mkv"), None);
    assert_eq!(named("Wall.S01E01.1080p.BluRay.x265-KITEFLY.mkv"), None);
    assert_eq!(advice.rank_of(&copy("Wall.S01E01.1080p.WEB.x264-Other.mkv", "Something", 1000, &[])), None);
}

#[test]
fn asks_once_for_all_seasons_of_a_series() {
    let lists = Lists::new();
    let library = lists.library();
    for video in ["tt2560140:3:1", "tt2560140:3:2", "tt2560140:1:1"] { assert!(advice(&library, video, "Animation").is_some()) }
    assert_eq!(lists.count(), 2);
    let address = crate::core::Url::parse(&lists.asked.borrow()[1]).unwrap();
    assert!(address.host_str() == Some("seadex.moe") && address.path() == "/api/collections/entries/records");
    let said = |name: &str| address.query_pairs().find(|(one, _)| one == name).map(|(_, value)| value.into_owned());
    // The season that is wanted comes first.
    assert_eq!(said("filter").unwrap(), "alID=99147||alID=104578||alID=16498||alID=20958");
    assert_eq!(said("expand").unwrap(), "trs");
}

#[test]
fn says_nothing_about_what_isnt_anime_or_when_the_site_is_down() {
    let lists = Lists::new();
    assert!(advice(&lists.library(), "tt0111161", "Drama").is_none());
    assert!(advice(&lists.library(), "home:1", "Animation").is_none());
    assert_eq!(lists.count(), 0);
    assert!(advice(&lists.library(), "tt0114709", "Animation").is_none());
    assert_eq!(lists.count(), 1);
    lists.status.set(500);
    assert!(advice(&lists.library(), "tt2560140:1:1", "Animation").is_none());
}

#[test]
fn the_screens_hear_of_it_once() {
    let lists = Lists::new();
    let advice = Rc::new(AnimeAdvice::with(lists.library()));
    let ask = || { let advice = advice.clone(); run_until(async move { advice.ask("tt2560140:1:1", &texts(&["Animation"])).await }) };
    assert!(advice.known(Some("tt2560140:1:1")).is_none());
    assert!(ask());
    assert!(advice.known(Some("tt2560140:1:1")).is_some());
    assert!(!ask());
    assert!(advice.known(None).is_none());
}

// How that orders the sources

fn wall(id: &str) -> Source {
    let (file, size) = match id {
        "large" => ("Wall.S01E01.2160p.AI.Upscaled.HDR10.HEVC-Loud.mkv", 20),
        "good" => ("Wall.S01E01.1080p.BluRay.x265-KITE.mkv", 3),
        "plain" => ("Wall.S01E01.1080p.WEB.x264-Other.mkv", 2),
        _ => ("[Paper Lantern] Wall - 01 (BD 1080p HEVC FLAC) [1A2B3C4D].mkv", 4),
    };
    copy(file, "", size << 30, &[]).id(id)
}

fn wanted(aim: SourceAim, is_advised: bool) -> SourceTaste {
    let releases = AnimeRelease::read(RELEASES.as_bytes()).unwrap();
    SourceTaste { advice: ReleaseAdvice::new(&releases, &FxHashSet::from_iter([16498])).filter(|_| is_advised), ..SourceTaste::new(aim) }
}

fn ranked(sources: &Sources, taste: &SourceTaste) -> Vec<SourceChoice> { SourceChooser::ranked(sources, &best(), taste, &FxHashSet::default()) }
fn first(sources: &Sources, taste: &SourceTaste) -> String { ranked(sources, taste)[0].id().to_owned() }

#[test]
fn what_is_recommended_leads_best_quality() {
    AppLanguage::set("en");
    let items = sources(&["large", "plain", "good", "best"].map(wall));
    let order = |aim, is_advised| ranked(&items, &wanted(aim, is_advised)).iter().map(|one| one.id().to_owned()).collect::<Vec<_>>();
    assert_eq!(order(SourceAim::Quality, false), ["best", "good", "plain", "large"]);
    assert_eq!(order(SourceAim::Quality, true), ["best", "good", "plain", "large"]);
    assert_eq!(order(SourceAim::Compatibility, true), order(SourceAim::Compatibility, false));
    let list = SourceChooser::listed(&items, &best(), &wanted(SourceAim::Quality, true));
    assert_eq!(list.picks(SourceAim::Quality).first(), Some(&"best"));
    let names: Vec<Option<String>> = list.all.iter().map(|one| one.advice.map(Rank::name)).collect();
    assert_eq!(names, [Some("Best on SeaDex".to_owned()), Some("Listed on SeaDex".to_owned()), None, None]);
}

#[test]
fn the_last_source_and_what_plays_at_all_come_first() {
    let taste = SourceTaste { keeps_last: true, ..wanted(SourceAim::Quality, true) };
    assert_eq!(first(&sources_with(&["best", "plain"].map(wall), Some("plain"), LoadState::Ready), &taste), "plain");
    let waiting = Source { name: Some("[RD download] Cloud".into()), ..wall("best") };
    assert_eq!(first(&sources(&[waiting, wall("plain")]), &taste), "plain");
}

#[test]
fn the_best_copy_isnt_waited_past() {
    let taste = wanted(SourceAim::Quality, true);
    let asking = |ids: [&str; 2]| sources_with(&ids.map(wall), None, LoadState::Loading);
    let all = asking(["best", "large"]);
    assert!(SourceChooser::is_settled(&all, &ranked(&all, &taste)[0], &taste));
    let other = asking(["large", "good"]);
    let next = ranked(&other, &taste).remove(0);
    assert!(next.id() == "good" && !SourceChooser::is_settled(&other, &next, &taste));
}

#[test]
fn an_old_copy_without_a_hardware_decoder_may_lead() {
    let old = copy("Wall.S01E03.1080p.BluRay.Hi10P.x264-KITE.mkv", "", 3 << 30, &[]).id("old");
    let items = sources(&[wall("plain"), old]);
    let choice = ranked(&items, &wanted(SourceAim::Quality, true)).remove(0);
    assert!(choice.facts.is_heavy && choice.id() == "old");
    assert_eq!(first(&items, &wanted(SourceAim::Quality, false)), "plain");
}

// Both numbers of an episode

fn episodes(season: i64, numbers: std::ops::RangeInclusive<i64>) -> Vec<Episode> {
    numbers.map(|number| Episode { id: format!("tt2560140:{season}:{number}"), title: format!("Wall {number}"), season: Some(season), episode: Some(number),
                                   released: Some(Date::from_1970(0.0)), ..Episode::default() }).collect()
}

fn title(videos: Vec<Episode>, genre: &str, id: &str) -> Title {
    Title {
        id: id.into(),
        r#type: "series".into(),
        details: Some(Details { name: "Wall".into(), genres: vec![genre.into()], videos, ..Details::default() }),
        ..Title::default()
    }
}

fn learn(counts: &Rc<AnimeCounts>, title: &Title) -> bool {
    let (counts, title) = (counts.clone(), title.clone());
    run_until(async move { counts.learn(&title).await })
}

#[test]
fn seasons_are_counted_in_one_go() {
    let before = |seasons: &[(i64, std::ops::RangeInclusive<i64>)]| {
        AnimeCounts::before(&seasons.iter().flat_map(|(season, numbers)| episodes(*season, numbers.clone())).collect::<Vec<_>>())
    };
    assert_eq!(before(&[(0, 1..=7), (3, 1..=12), (1, 1..=24), (2, 1..=23)]), BTreeMap::from([(2, 24), (3, 47)]));
    assert!(before(&[(1, 1..=24)]).is_empty());
    // The add-on goes on counting by itself, and starts again after that.
    assert!(before(&[(1, 1..=12), (2, 13..=24)]).is_empty());
    assert_eq!(before(&[(1, 1..=12), (2, 13..=24), (3, 1..=3)]), BTreeMap::from([(3, 24)]));
    // Nobody knows how long the second one was.
    assert!(before(&[(1, 1..=12), (3, 1..=3)]).is_empty());
}

#[test]
fn anime_shows_both_numbers() {
    AppLanguage::set("en");
    let lists = Lists::new();
    let (counts, new) = (Rc::new(lists.counts()), title([episodes(0, 1..=1), episodes(1, 1..=24), episodes(2, 1..=23)].concat(), "Animation", "tt2560140"));
    assert_eq!(counts.counted(new.clone()), new);
    assert!(learn(&counts, &new));
    assert!(!learn(&counts, &new)); // nothing new
    let details = counts.counted(new).details.unwrap();
    let seasons = Season::all(&details.videos);
    assert_eq!(seasons.iter().map(Season::full_name).collect::<Vec<_>>(), ["Season 1", "Season 2 (25 to 47)", "Specials"]);
    let short = Season { number: Some(5), episodes: vec![Episode { season: Some(5), episode: Some(1), overall: Some(60), ..Episode::default() }] };
    assert!(short.range().as_deref() == Some("60 overall") && short.full_name() == "Season 5 (60 overall)");
    assert_eq!(TitleWords::facts(&details, true), ["Animation", "2 seasons", "47 episodes"]);
    let videos = details.videos;
    let label = |id: &str| videos.iter().find(|episode| episode.id == id).map(Episode::label);
    assert_eq!(label("tt2560140:2:1").as_deref(), Some("S2 E1 (25), Wall 1"));
    assert_eq!(label("tt2560140:1:1").as_deref(), Some("S1 E1, Wall 1"));
    // Elsewhere too, and after a restart.
    let stored = counts.clone();
    run_until(async move { stored.flush().await });
    let later = lists.counts();
    assert_eq!(later.number("tt2560140", Some(2), Some(23)).as_deref(), Some("S2 E23 (47)"));
    assert_eq!(later.number("tt2560140", Some(1), Some(2)).as_deref(), Some("S1 E2"));
    assert_eq!(later.number("tt2560140", None, Some(2)), None);
}

#[test]
fn other_series_keep_one_number() {
    let counts = Rc::new(Lists::new().counts());
    let videos = [episodes(1, 1..=3), episodes(2, 1..=3)].concat();
    let drama = title(videos.clone(), "Drama", "tt2560140");
    assert!(!learn(&counts, &drama));
    // A cartoon that isn't anime.
    let cartoon = videos.into_iter().map(|episode| Episode { id: episode.id.replace("tt2560140", "tt0114709"), ..episode }).collect();
    assert!(!learn(&counts, &title(cartoon, "Animation", "tt0114709")));
    assert_eq!(counts.counted(drama.clone()), drama);
}
