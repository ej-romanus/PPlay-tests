//! The answers are what an add-on really sent for Terrace House, where the next episode came from another series.

use super::source_help::*;
use crate::core::{LoadState, Source, SourceKind, Sources};
use crate::shell::TitleRef;
use crate::title::*;
use rustc_hash::FxHashSet;

const BATCH: &str = "0123456789abcdef0123456789abcdef01234567";
const NEXT_DOOR: &str = "Terrace House: Boys × Girls Next Door";
type Ids = FxHashSet<String>;

/// - `hash`: "" for a source that doesn't say which torrent it is from.
fn file(name: &str, megabytes: f64, hash: &str, kind: SourceKind) -> Source {
    Source {
        hashes: if hash.is_empty() { vec![] } else { vec![hash.into()] },
        ..source("Home Cloud\n1080p").about(&format!("Terrace House (2012-2020) [1080p][WEBRip][AV1][Multi-Subs][Batch]\nFolder/{name}\n👤 5 💾 {megabytes} MB"))
            .file(name)
            .kind(kind).id(name)
    }
}
fn torrent(name: &str, megabytes: f64, hash: &str) -> Source { file(name, megabytes, hash, SourceKind::Torrent) }

fn first(hash: &str, kind: SourceKind) -> Vec<Source> {
    [("Terrace House - Aloha State - S02E01.mkv", 434.77), ("Terrace House - Boys x Girls Next Door - S02E01.mkv", 303.48),
     ("Terrace House - Boys and Girls in the City - S01E14.mkv", 363.05), ("Terrace House - Tokyo 2019-2020 - S02E14.mkv", 472.75)]
        .map(|(name, megabytes)| file(name, megabytes, hash, kind)).into()
}
fn names() -> Vec<String> { first(BATCH, SourceKind::Torrent).into_iter().map(|file| file.id).collect() }

fn episode(name: &str, season: i64, episode: i64) -> WantedFile { WantedFile::new(name, Some(season), Some(episode), None) }
fn film(name: &str, year: Option<i64>) -> WantedFile { WantedFile::new(name, None, None, year) }
fn next_door() -> WantedFile { episode(NEXT_DOOR, 2, 1) }

fn strays_from(names: &[impl AsRef<str>], film: &WantedFile, hash: &str) -> Ids {
    StrayFiles::ids(&sources(&names.iter().map(|name| torrent(name.as_ref(), 400.0, hash)).collect::<Vec<_>>()), film)
}
fn strays(names: &[impl AsRef<str>], film: &WantedFile) -> Ids { strays_from(names, film, BATCH) }
fn set(names: &[impl AsRef<str>]) -> Ids { names.iter().map(|name| name.as_ref().to_owned()).collect() }

fn ranked(sources: &Sources, taste: &SourceTaste) -> Vec<String> {
    SourceChooser::ranked(sources, &best(), taste, &Ids::default()).iter().map(|choice| choice.id().to_owned()).collect()
}

#[test]
fn plays_the_series_that_was_asked_for() {
    for (aim, hash) in SourceAim::ALL.iter().flat_map(|aim| [(*aim, BATCH), (*aim, "")]) {
        let taste = SourceTaste { film: Some(next_door()), ..SourceTaste::new(aim) };
        for kind in [SourceKind::Torrent, SourceKind::Link] {
            let items = sources(&first(hash, kind));
            assert_eq!(ranked(&items, &taste), ["Terrace House - Boys x Girls Next Door - S02E01.mkv"]);
            // The largest file is Tokyo's, and that is what played.
            assert_eq!(ranked(&items, &SourceTaste::new(SourceAim::Quality))[0], "Terrace House - Tokyo 2019-2020 - S02E14.mkv");
            // The others can still be picked by hand.
            let list = SourceChooser::listed(&items, &best(), &taste);
            assert!(list.all.iter().map(|choice| choice.is_stray).eq([false, true, true, true]) && list.quality.is_none());
        }
    }
}

#[test]
fn stays_with_the_series_and_not_only_with_the_torrent() {
    // The core takes the first file of the same torrent for the next episode.
    let mut all = first(BATCH, SourceKind::Torrent);
    all.push(Source { hashes: vec!["b".into()], ..source("Home Cloud\n4K").file("Terrace.House.Boys.x.Girls.Next.Door.S02E01.2160p.mkv")
        .kind(SourceKind::Torrent).id("other") });
    let taste = SourceTaste { keeps_last: true, film: Some(next_door()), ..SourceTaste::new(SourceAim::Quality) };
    assert_eq!(ranked(&sources_with(&all, Some(&all[0].id), LoadState::Ready), &taste), [all[1].id.as_str(), "other"]);
    assert_eq!(ranked(&sources(&all), &taste)[0], "other");
}

#[test]
fn every_series_of_the_batch_finds_its_own() {
    let names = names();
    for (series, season, number, own) in [("Terrace House: Aloha State", 2, 1, 0), ("Terrace House: Boys & Girls in the City", 1, 14, 2),
        ("Terrace House: Tokyo 2019-2020", 2, 14, 3)] {
        let others: Vec<&String> = names.iter().enumerate().filter(|(at, _)| *at != own).map(|(_, name)| name).collect();
        assert_eq!(strays(&names, &episode(series, season, number)), set(&others));
    }
    // The same season, and only the number tells.
    assert_eq!(strays(&["Dust Choir - S01E14.mkv", "Dust Choir - S02E01.mkv"], &episode("Dust Choir", 2, 1)), set(&["Dust Choir - S01E14.mkv"]));
    // The name of one series can be the beginning of another's.
    assert_eq!(strays(&["Star Trek Discovery S01E01.mkv", "Star Trek S01E01.mkv"], &episode("Star Trek", 1, 1)), set(&["Star Trek Discovery S01E01.mkv"]));
}

#[test]
fn the_same_series_is_known_elsewhere_too() {
    let (other, stranger) = ("Terrace.House.Aloha.State.S02E01.1080p.NF.WEB-DL.mkv", "the.house.next.door.s02e102.1080p.web.h264.mkv");
    let mut all = first(BATCH, SourceKind::Torrent);
    all.extend([torrent(other, 900.0, "c"), torrent(stranger, 1800.0, "d")]);
    let found = StrayFiles::ids(&sources(&all), &next_door());
    assert!(found.len() == 5 && found.contains(other) && found.contains(stranger));
}

#[test]
fn what_fits_as_well_as_anything_is_left_alone() {
    let film_ = episode("My Hero Academia", 2, 1);
    // Another language, another way of counting, and names that say nothing.
    assert!(strays(&["Boku no Hero Academia S02E01.mkv"], &film_).is_empty());
    assert!(strays_from(&["Boku no Hero Academia - S01E14.mkv"], &film_, "").is_empty());
    let two = [torrent("Boku no Hero Academia S02E01 1080p.mkv", 900.0, "a"), torrent("My.Hero.Academia.S02E01.720p.mkv", 300.0, "b")];
    assert!(StrayFiles::ids(&sources(&two), &film_).is_empty());
    assert!(strays(&["Shingeki no Kyojin - S01E01.mkv", "Attack on Titan - S01E01.mkv"], &episode("Attack on Titan", 1, 1)).is_empty());
    assert!(strays(&["[Group] Dust Choir - 05.mkv", "05.mkv", "Dust Choir S01E05v2.mkv"], &episode("Dust Choir", 1, 5)).is_empty());
    // Two copies of one episode, and one file for two.
    assert!(strays(&["[A] Dust Choir (Dub) - S01E02.mkv", "Dust Choir - S01E01-E02.mkv", "dust.choir.1x02.avi"], &episode("Dust Choir", 1, 2)).is_empty());
    // A film has no episodes.
    assert!(strays(&names(), &film(NEXT_DOOR, None)).is_empty());
}

#[test]
fn another_film_with_the_same_name() {
    let strays = |names: &[&str], name: &str, year: Option<i64>| strays(names, &film(name, year));
    let dune = ["Dune.Part.One.2021.2160p.REMUX.mkv", "Dune.2021.1080p.WEB-DL.mkv", "Dune.1984.2160p.REMUX.mkv", "Dune.Part.Two.2024.2160p.REMUX.mkv",
        "Dune.2160p.mkv"];
    assert_eq!(strays(&dune, "Dune", Some(2021)), set(&dune[2..4]));
    assert_eq!(strays(&dune, "Dune", Some(1984)), set(&[dune[0], dune[1], dune[3]]));
    assert!(strays(&dune, "Dune: Part Two", Some(2024)) == set(&dune[..3]) && strays(&dune, "Dune", None).is_empty());
    assert_eq!(strays(&["Kill.Bill.Vol.1.2003.mkv", "Kill.Bill.Vol.2.2004.mkv"], "Kill Bill: Vol. 1", Some(2003)), set(&["Kill.Bill.Vol.2.2004.mkv"]));
    let hallows = ["Harry.Potter.and.the.Deathly.Hallows.Part.1.2010.mkv", "Harry.Potter.and.the.Deathly.Hallows.Part.2.2011.mkv"];
    assert_eq!(strays(&hallows, "Harry Potter and the Deathly Hallows: Part 2", Some(2011)), set(&hallows[..1]));
    // A number in the title, a collection, a festival's year, and a name in other letters.
    assert_eq!(strays(&["Blade.Runner.2049.2017.2160p.mkv", "Blade.Runner.2049.2160p.mkv", "Blade.Runner.1982.2160p.mkv"], "Blade Runner 2049", Some(2017)),
               set(&["Blade.Runner.1982.2160p.mkv"]));
    assert!(strays(&["2012.2009.1080p.mkv", "2012.1080p.mkv"], "2012", Some(2009)).is_empty());
    assert!(strays(&["Dust.Choir.2001.mkv", "Dust.Choir.Trilogy.2001-2003.mkv", "Оппенгеймер.1999.mkv"], "Dust Choir", Some(2001)).is_empty());
    assert!(strays(&["Dust.Choir.2023.mkv", "Dust.Choir.2024.mkv"], "Dust Choir", Some(2024)).is_empty());
    // Rather another year than nothing.
    assert!(strays(&["Dust.Choir.1978.mkv", "Dust.Choir.1999.mkv"], "Dust Choir", Some(2022)).is_empty());
    let all: Vec<Source> = dune.iter().map(|name| torrent(name, 9000.0, BATCH)).collect();
    let list = SourceChooser::listed(&sources(&all), &best(), &SourceTaste { film: Some(film("Dune", Some(2021))), ..SourceTaste::new(SourceAim::Quality) });
    let mut years: Vec<Option<i64>> = list.all.iter().filter(|choice| choice.is_stray).map(|choice| choice.stray_year).collect();
    years.sort_unstable();
    assert_eq!(years, [Some(1984), Some(2024)]);
}

#[test]
fn the_season_before_is_not_counted_from_the_first() {
    let (names, film) = (["Severance.S01E01.1080p.REMUX.mkv", "Severance.S02E01.1080p.WEB-DL.mkv"], episode("Severance", 2, 1));
    let found = |names: &[&str]| StrayFiles::ids(&sources(&names.iter().map(|name| torrent(name, 900.0, name)).collect::<Vec<_>>()), &film);
    assert_eq!(found(&names), set(&names[..1]));
    assert!(found(&names[..1]).is_empty());
    // This can be the fifteenth of them all.
    assert!(found(&["Severance.S01E15.mkv", "Severance.S02E01.mkv"]).is_empty());
}

#[test]
fn reads_the_number_from_the_episodes_id() {
    let dust = TitleRef::new("movie", "tt9", "Dust Choir");
    assert_eq!(WantedFile::of(&dust, None, Some("2021")).year, Some(2021));
    assert!(WantedFile::of(&dust, None, None).year.is_none() && WantedFile::of(&dust, None, None).is_film);
    let title = TitleRef::new("series", "tt2562280", NEXT_DOOR);
    assert_eq!(WantedFile::of(&title, Some("tt2562280:2:1"), None), next_door());
    assert_eq!(WantedFile::of(&title, Some("kitsu:7442:5"), None), WantedFile::new(NEXT_DOOR, None, Some(5), None));
    assert_eq!(WantedFile::of(&title, Some("tvdb:264450:2:1"), None), next_door());
    assert!(WantedFile::of(&title, None, None).episode.is_none() && WantedFile::of(&title, Some("own-id"), None).episode.is_none());
    assert!(WantedFile::of(&dust, Some("tt9"), None).episode.is_none());
}

#[test]
fn hundreds_of_sources_take_no_time() {
    let many: Vec<Source> = (0..600)
        .map(|number| torrent(&format!("Dust.Choir.S01E02.1080p.WEB-DL.DDP5.1.H.264-GROUP{number}.mkv"), 900.0, &number.to_string())).collect();
    let (many, start) = (sources(&many), std::time::Instant::now());
    assert!(StrayFiles::ids(&many, &episode("Dust Choir", 1, 2)).is_empty());
    let time = start.elapsed();
    println!("600 files took {time:?}");
    assert!(time.as_millis() < 100, "{time:?}");
}
