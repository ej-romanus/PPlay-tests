use super::source_help::*;
use crate::core::{LoadState, Source, SourceKind, Sources};
use crate::player::Screen;
use crate::title::*;
use pplay_base::{Date, Settings};
use rustc_hash::FxHashSet;

fn taste() -> SourceTaste { SourceTaste::new(SourceAim::Quality) }

fn own_ids(choices: &[SourceChoice]) -> Vec<String> { choices.iter().map(|choice| choice.id().to_owned()).collect() }
fn ids_in<'a>(choices: &[&'a SourceChoice]) -> Vec<&'a str> { choices.iter().map(|choice| choice.id()).collect() }

fn ranked(items: &[Source], taste: &SourceTaste) -> Vec<String> { own_ids(&SourceChooser::ranked(&sources(items), &best(), taste, &FxHashSet::default())) }
fn first_of(items: &[Source]) -> SourceChoice { SourceChooser::ranked(&sources(items), &best(), &taste(), &FxHashSet::default()).remove(0) }
fn listed_all(items: &[Source]) -> Vec<SourceChoice> { SourceChooser::listed(&sources(items), &best(), &taste()).all }

fn order(items: &[Source]) -> Vec<String> { order_with(items, SourceAim::Quality, None, &best()) }
fn order_with(items: &[Source], aim: SourceAim, last: Option<&str>, screen: &Screen) -> Vec<String> {
    let taste = SourceTaste { keeps_last: true, ..SourceTaste::new(aim) };
    own_ids(&SourceChooser::ranked(&sources_with(items, last, LoadState::Ready), screen, &taste, &FxHashSet::default()))
}

fn film(name: &str, size: f64, addon: &str) -> SourceChoice {
    let source = source(addon).about(&format!("👤 {}", name.len())).file(name).size(gigabytes(size)).id(&format!("{addon}{name}{size}"));
    SourceChoice::new(source.clone(), read(source), addon)
}

fn grouped(choices: &[SourceChoice]) -> Sources {
    let mut addons: Vec<&str> = choices.iter().map(|choice| &*choice.addon).collect();
    addons.sort_unstable();
    addons.dedup();
    let items = |addon| choices.iter().filter(|choice| &*choice.addon == addon).map(|choice| Source::clone(&choice.source)).collect::<Vec<_>>();
    Sources { video: "v".into(), groups: addons.iter().map(|addon| group(addon, addon, LoadState::Ready, &items(*addon))).collect(), last: None,
        last_waits: false }
}

/// - `gigabytes`: "" for one that doesn't say.
fn copy(words: &str, gigabytes: &str, id: &str) -> Source {
    let size = if gigabytes.is_empty() { String::new() } else { format!("{gigabytes}.0 GB") };
    source("Cloud").about(&size).file(&format!("Dust.Choir.2024.2160p.HDR10.{words}.mkv")).id(id)
}

/// A long film, as its add-ons list it.
fn long() -> [Source; 6] {
    [source("4K DV").about("47 GB").id("47"), source("4K HDR10 TrueHD Atmos").about("120 GB").id("120"), source("4K HDR10").about("18 GB").id("18"),
     source("4K").about("130 GB").id("plain"), source("1080p").about("9 GB").id("hd"), source("480p").about("1 GB").id("sd")]
}

#[test]
fn words() {
    let choice = first_of(&[source("4K DV").about("14.2 GB")]);
    assert_eq!(choice.summary(), "4K Dolby Vision from Home Cloud");
    assert_eq!(choice.short(), "4K Dolby Vision, 14.2 GB");
    for (file, described) in [("Dust.Choir.2024.2160p.WEB-DL.HDR10.mkv", "4K HDR10 WEB-DL"), ("Dust.Choir.2024.2160p.REMUX.HDR10.mkv", "4K HDR10 lossless"),
                              ("Dust.Choir.2024.1080p.BluRay.x264.mkv", "1080p H.264 Blu-ray encode"), ("Dust.Choir.2024.REMUX.mkv", "Lossless"),
                              ("Coalgirls Hunter x Hunter 131", "Likely Blu-ray encode")] {
        assert_eq!(read(source("Cloud").file(file)).described, described);
    }
    assert_eq!(first_of(&[source("1080p HEVC")]).short(), "1080p HEVC");
}

#[test]
fn size_names() {
    for (size, name) in [(640 << 20, "640 MB"), (1010 << 20, "1 GB"), (2 << 30, "2 GB"), (3 << 29, "1.5 GB"), (130 << 30, "130 GB"), (5, "1 MB")] {
        assert_eq!(first_of(&[source("4K").size(size)]).size_name().as_deref(), Some(name));
    }
}

#[test]
fn higher_quality_first() {
    let items = [source("Play").id("other"), source("480p").id("sd"), source("1080p").id("hd"), source("4K").id("4k"), source("720p").id("720")];
    assert!(order(&items) == ["4k", "hd", "720", "sd", "other"]);
}

#[test]
fn eight_k_is_a_part_only_when_there_is_some() {
    use SourcePart::*;
    let mut shown = ShownSources::default();
    fn ids_of(shown: &ShownSources, part: SourcePart) -> Vec<&str> { ids_in(&shown.part(part, &SourceWish::default())) }
    shown.take(&listed_all(&[source("4K").id("4k")]), false);
    assert_eq!(shown.parts(), [All, P4K, P1080, Smaller]);
    shown.take(&listed_all(&[source("4K").id("4k"), source("8K").id("8k")]), true);
    assert_eq!(shown.parts(), [All, P8K, P4K, P1080, Smaller]);
    assert!(ids_of(&shown, P8K) == ["8k"] && ids_of(&shown, P4K) == ["4k"]);
    shown.take(&listed_all(&[source("1440p").id("1440"), source("Play").id("unsaid")]), true);
    assert_eq!(shown.parts(), [All, P4K, P1440, P1080, Smaller]);
    assert!(ids_of(&shown, P1440) == ["1440"] && ids_of(&shown, Smaller) == ["unsaid"] && !shown.has(P4K));
}

#[test]
fn what_comes_late_waits_for_the_viewer() {
    let first = [source("1080p").id("hd"), source("480p").id("sd")];
    let more = [&first[..], &[source("4K").id("4k"), source("Play").id("unsaid")]].concat();
    let (first, more) = (listed_all(&first), listed_all(&more));
    let mut shown = ShownSources::default();
    shown.take(&first, false);
    assert_eq!(shown.new_above(&first, &[]), 0);
    shown.take(&more, true);
    assert!(ids(shown.all()) == ["hd", "sd", "4k", "unsaid"] && shown.new_above(&more, &[]) == 1);
    assert_eq!(shown.new_above(&more, &["4k"]), 0);
    shown.sort(&more);
    assert!(ids(shown.all()) == ["4k", "hd", "sd", "unsaid"] && shown.new_above(&more, &[]) == 0);
}

#[test]
fn one_file_from_three_addons_is_one_row() {
    let (a, b) = ("Dust.Choir.2024.2160p.REMUX.mkv", "Dust.Choir.2024.2160p.WEB-DL.mkv");
    let all = [film(a, 60.0, "A"), film(a, 60.0, "B"), film(a, 60.0, "C"), film(b, 14.0, "A"), film(a, 71.0, "B")];
    let list = SourceChooser::listed(&grouped(&all), &best(), &taste());
    let addons: Vec<Vec<&str>> = list.all.iter().map(SourceChoice::addons).collect();
    assert_eq!(addons, [vec!["B"], vec!["A", "B", "C"], vec!["A"]], "One with another size is another file");
    let row = &list.all[1];
    assert!(row.holds(Some(all[2].id())) && !row.holds(Some(all[3].id())));
    // Used before from an add-on that doesn't lead the row.
    let again = Sources { last: Some(all[2].id().into()), ..grouped(&all) };
    let kept = SourceChooser::listed(&again, &best(), &SourceTaste { keeps_last: true, ..taste() }).all;
    let mut addons = kept[0].addons();
    addons.sort_unstable();
    assert!(kept.len() == 3 && kept[0].id() == all[2].id() && addons == ["A", "B", "C"]);
    let mut shown = ShownSources::default();
    shown.take(&list.all, false);
    shown.take(&kept, true);
    assert!(shown.all().len() == 3 && shown.part(SourcePart::All, &SourceWish { addon: Some("C".into()), ..SourceWish::default() }).len() == 1);
}

#[test]
fn a_dead_file_isnt_tried_again_and_again() {
    let (a, b, c) = ("Dust.Choir.2024.2160p.REMUX.mkv", "Dust.Choir.2024.2160p.WEB-DL.mkv", "Dust.Choir.2024.1080p.WEB-DL.mkv");
    let copies = [film(a, 60.0, "A"), film(a, 60.0, "B"), film(a, 60.0, "C")];
    let (other, smaller) = (film(b, 14.0, "Home Cloud"), film(c, 6.0, "Home Cloud"));
    let first = |more: &SourceChoice, dead: usize| {
        let all = [&copies[..], std::slice::from_ref(more)].concat();
        let (mut taste, mut tried) = (taste(), FxHashSet::default());
        for choice in &all[..dead] {
            taste.given_up.died(choice);
            tried.insert(choice.id().to_owned());
        }
        SourceChooser::ranked(&grouped(&all), &best(), &taste, &tried)[0].id().to_owned()
    };
    assert_eq!(first(&other, 1), other.id(), "Another file of the same size of picture");
    assert_eq!(first(&smaller, 1), copies[1].id(), "The same one in 4K from elsewhere, before 1080p");
    assert_eq!(first(&smaller, 2), smaller.id());

    // The add-on is asked again and says another number of people, so its source has another id.
    let mut given = GivenUp::default();
    given.died(&copies[0]);
    let later = SourceChoice { source: Source::clone(&copies[0].source).id("new").into(), ..copies[0].clone() };
    assert!(given.level(&later) == 2 && given.level(&copies[1]) == 1 && given.has_died(&later) && !given.has_died(&copies[1]));
    given.died(&copies[1]);
    assert_eq!(given.dead(), 1, "One file, however many have it");
    let mut left = GivenUp::default();
    left.was_left(&copies[0]);
    assert!(left.level(&copies[1]) == 2 && left.dead() == 0 && left.level(&other) == 0);
}

#[test]
fn the_viewer_can_sort_and_leave_out() {
    use SourceOrder::*;
    let mut shown = ShownSources::default();
    let torrent = |name: &str, people: &str, size: f64, id: &str| source(name).about(people).size(gigabytes(size)).kind(SourceKind::Torrent).id(id);
    shown.take(&listed_all(&[source("4K HDR").size(gigabytes(9.0)).id("a"), torrent("4K", "👤 3", 4.0, "b"), torrent("1080p", "👤 90", 2.0, "c"), source("1080p")
        .id("d")]), true);
    let wish = |order| SourceWish { order, ..SourceWish::default() };
    fn wished<'a>(shown: &'a ShownSources, wish: &SourceWish) -> Vec<&'a str> { ids_in(&shown.part(SourcePart::All, wish)) }
    assert_eq!(wished(&shown, &wish(Best)), ids(shown.all()));
    assert!(wished(&shown, &wish(Smallest)) == ["c", "b", "a", "d"] && wished(&shown, &wish(Largest)) == ["a", "b", "c", "d"]);
    assert!(wished(&shown, &wish(Shared))[..2] == ["c", "b"] && ids_in(&shown.part(SourcePart::P4K, &wish(Smallest))) == ["b", "a"]);
    assert_eq!(wished(&shown, &SourceWish { needs_hdr: true, ..wish(Best) }), ["a"]);
    assert!(wished(&shown, &SourceWish { addon: Some("Nobody".into()), ..wish(Best) }).is_empty());
    assert!(shown.orders() == SourceOrder::ALL && shown.has_both_pictures() && shown.addons().is_empty());
    let mut some = shown.all().to_vec();
    for one in &mut some { one.is_stray = one.id() == "c" }
    shown.take(&some, true);
    assert_eq!(wished(&shown, &wish(Smallest)), ["b", "a", "d", "c"], "What is from another series stays last");
    assert!(wish(Best).name().is_none() && SourceWish { needs_hdr: true, ..wish(Smallest) }.name().as_deref() == Some("Smallest first, HDR"));
}

#[test]
fn a_real4_k_starts_before_a_larger_one() {
    let items = [source("8K").id("8k"), source("4K AI upscaled").id("up"), source("4K").id("4k"), source("1080p").id("hd")];
    assert!(order(&items) == ["4k", "8k", "hd", "up"]);
    assert!(order_with(&items, SourceAim::Quality, Some("8k"), &best())[0] == "8k");
}

#[test]
fn hdr_only_counts_where_it_shows() {
    let items = [source("4K").id("plain"), source("4K HDR").id("hdr"), source("1080p DV").id("low")];
    assert!(order(&items) == ["hdr", "plain", "low"]);
    assert!(order_with(&items, SourceAim::Quality, None, &plain()) == ["plain", "hdr", "low"]);
}

#[test]
fn links_then_well_shared_torrents() {
    let items = [source("4K").about("👤 1").kind(SourceKind::Torrent).id("few"), source("4K").about("👤 0").kind(SourceKind::Torrent).id("none"),
                 source("4K").about("👤 300").kind(SourceKind::Torrent).id("many"), source("4K").kind(SourceKind::Torrent).id("unsaid"),
                 source("4K").id("link"), source("1080p").about("👤 50").kind(SourceKind::Torrent).id("low")];
    assert!(order(&items) == ["link", "many", "unsaid", "low", "few", "none"]);
}

#[test]
fn a_torrent_needs_enough_people_for_its_size() {
    let items = [source("4K").about("👤 12 💾 60 GB").kind(SourceKind::Torrent).id("huge"), source("4K").about("👤 3 💾 9 GB").kind(SourceKind::Torrent).id("few"),
                 source("4K").about("👤 0").kind(SourceKind::Torrent).id("dead"), source("1080p").about("👤 80 💾 3 GB").kind(SourceKind::Torrent).id("hd"),
                 source("4K").about("👤 90 💾 15 GB").kind(SourceKind::Torrent).id("4k")];
    assert!(order(&items) == ["4k", "hd", "huge", "few", "dead"]);
    assert!(order(&items[..2]) == ["huge", "few"]);
}

#[test]
fn recordings_and3_d_last() {
    let items = [source("4K CAM").id("cam"), source("1080p 3D").id("3d"), source("480p").id("sd")];
    assert!(order(&items) == ["sd", "cam", "3d"]);
    let new = [source("Cloud").file("Dust.Choir.2024.1080p.CAMV2.mkv").id("camv2"), source("Cloud").file("Dust.Choir.2024.HDCAMRip.1080p.mkv").id("camrip"),
               source("Cloud").file("Dust.Choir.2024.720p.WEB-DL.mkv").id("web")];
    assert!(order(&new)[0] == "web");
    // Nobody stays with one, unless there is nothing else.
    assert!(order_with(&new, SourceAim::Quality, Some("camrip"), &best())[0] == "web"
        && order_with(&new[..2], SourceAim::Quality, Some("camrip"), &best())[0] == "camrip");
    // What this device decodes by itself doesn't lead for that.
    assert!(order_with(&[source("1080p AV1 WEB-DL").id("av1"), source("1080p HDCAM").id("cam")], SourceAim::Quality, None, &plain())[0] == "av1");
    let written = [copy("WEB-DL.HC", "14", "hc"), copy("WEB-DL", "9", "clean"), source("1080p").id("hd")];
    assert!(order(&written) == ["clean", "hc", "hd"]);
}

#[test]
fn the_film_goes_before_what_is_none() {
    let real = source("Cloud").file("Dust.Choir.2024.1080p.WEB-DL.mkv").size(gigabytes(8.0)).id("real");
    let others = [source("Cloud").file("Dust.Choir.2024.2160p.exe").size(gigabytes(1.2)).id("exe"), source("Cloud")
        .file("Dust.Choir.2024.Trailer.2160p.WEB-DL.mkv").size(gigabytes(0.9)).id("trailer"),
                  source("Cloud").file("sample-dust.choir.2024.2160p.mkv").size(gigabytes(0.5)).id("sample"), source("Cloud")
                      .file("Dust.Choir.2024.2160p.CD1.mkv").size(gigabytes(9.0)).id("half"),
                  source("Cloud").file("Dust.Choir.2024.2160p.mkv").size(gigabytes(0.2)).id("tiny")];
    let first = |items: &[Source], film: WantedFile| ranked(items, &SourceTaste { film: Some(film), ..taste() })[0].clone();
    for other in others { assert!(first(&[other.clone(), real.clone()], WantedFile::new("Dust Choir", None, None, Some(2024))) == "real", "{}", other.id); }
    // A film can be called so, and a short episode can be this small.
    let trailer = source("Cloud").file("Trailer.Park.Boys.2006.Trailer.Park.2160p.mkv").size(gigabytes(9.0)).id("park");
    assert!(first(&[real, trailer], WantedFile::new("Trailer Park Boys", None, None, Some(2006))) == "park");
    let episodes = [source("Cloud").file("Dust.Choir.S01E02.The.Trailer.1080p.WEB.mkv").size(gigabytes(0.2)).id("short"), source("Cloud")
        .file("Dust.Choir.S01E02.720p.WEB.mkv").size(gigabytes(0.2)).id("720")];
    assert!(first(&episodes, WantedFile::new("Dust Choir", Some(1), Some(2), None)) == "short");
}

#[test]
fn the_original_goes_before_a_larger_dub() {
    let order = |items: &[Source], tongues: &[&str],
        aim| ranked(items, &SourceTaste { tongues: tongues.iter().map(|one| one.to_string()).collect(), ..SourceTaste::new(aim) });
    let discs = [source("Cloud").file("Dust.Choir.2023.German.2160p.HDR.REMUX.mkv").size(gigabytes(90.0)).id("de"), source("Cloud")
        .file("Dust.Choir.2023.iTA.2160p.HDR.REMUX.mkv").size(gigabytes(88.0)).id("it"),
                 source("Cloud").file("Dust.Choir.2023.2160p.HDR.REMUX-GRP.mkv").size(gigabytes(84.0)).id("own"), source("Cloud")
                     .file("Dust.Choir.2023.1080p.WEB-DL.mkv").size(gigabytes(6.0)).id("hd")];
    assert!(order(&discs, &["en"], SourceAim::Quality) == ["own", "hd", "de", "it"]);
    assert!(order(&discs, &["en", "it"], SourceAim::Quality) == ["it", "own", "hd", "de"]);
    assert!(order(&discs, &[], SourceAim::Quality) == ["de", "it", "own", "hd"], "Nobody knows where it is from");
    let web = [source("Cloud").file("Dust.Choir.2023.Hindi.2160p.WEB-DL.mkv").size(gigabytes(18.0)).id("hi"), source("Cloud")
        .file("Dust.Choir.2023.2160p.WEB-DL.mkv").size(gigabytes(15.0)).id("own")];
    for aim in SourceAim::ALL { assert!(order(&web, &["en"], *aim) == ["own", "hi"]); }
    let anime = [source("Cloud").file("[Yameii] Dust Choir - 05 [English Dub] [CR WEB-DL 1080p].mkv").size(gigabytes(1.4)).id("dub"), source("Cloud")
        .file("[SubsPlease] Dust Choir - 05 (1080p).mkv").size(gigabytes(1.3)).id("ja"),
                 source("Cloud").file("[Group] Dust Choir - 05 (WEB 1080p DUAL).mkv").size(gigabytes(1.2)).id("dual")];
    assert!(order(&anime, &["ja"], SourceAim::Quality).last().unwrap() == "dub");

    let taste = SourceTaste { tongues: vec!["en".into()], ..SourceTaste::new(SourceAim::Compatibility) };
    let mut asking = sources(&web[..1]);
    asking.groups.push(group("two", "Archive Direct", LoadState::Loading, &[]));
    let hindi = &SourceChooser::ranked(&asking, &best(), &taste, &FxHashSet::default())[0];
    assert!(hindi.is_foreign && hindi.spoken().as_deref() == Some("Only in Hindi") && !SourceChooser::is_settled(&asking, hindi, &taste));
}

#[test]
fn an_untouched_disc_goes_before_a_small_stream_with_hdr() {
    for (words, leads) in [("TrueHD.Atmos.7.1.HEVC.REMUX", true), ("SDR.TrueHD.Atmos.7.1.HEVC.REMUX", false), ("TrueHD.x264.REMUX", false),
        ("TrueHD.x265", false)] {
        let items = [source("Cloud").file("Dust.Choir.2018.2160p.WEB-DL.HDR.HEVC.mkv").size(gigabytes(13.0)).id("web"),
                     source("Cloud").file(&format!("Dust.Choir.2018.UHD.BluRay.2160p.{words}.mkv")).size(gigabytes(62.0)).id("other")];
        assert_eq!(order(&items), if leads { ["other", "web"] } else { ["web", "other"] }, "{words}");
    }
    let disc = source("Cloud").file("Dust.Choir.2018.UHD.BluRay.2160p.HEVC.REMUX.mkv");
    assert!(read(disc.clone()).is_likely_hdr() && !opened(disc, &opened_file(3840, 2160, "SDR", "HEVC", None)).is_likely_hdr());
}

#[test]
fn quality_takes_the_largest_and_compatibility_a_light_one() {
    assert!(order(&long()) == ["120", "47", "18", "plain", "hd", "sd"]);
    assert!(order_with(&long(), SourceAim::Compatibility, None, &best()) == ["18", "hd", "47", "120", "plain", "sd"]);
}

#[test]
fn after_one_that_was_too_slow_a_smaller_one_of_the_same_size_of_picture() {
    let order = |items: &[Source], size: i64, tried: &[&str]| {
        let taste = SourceTaste { too_large: Some(size << 30), ..taste() };
        own_ids(&SourceChooser::ranked(&sources(items), &best(), &taste, &tried.iter().map(|one| one.to_string()).collect()))
    };
    // What fits best leads, and every smaller 4K one goes before 1080p. What is larger still has no chance.
    assert!(order(&long(), 120, &["120"]) == ["47", "18", "hd", "sd", "plain"]);
    assert!(order(&long(), 47, &["120", "47"]) == ["18", "hd", "sd", "plain"]);
    let near = [source("4K HDR10").about("40 GB").id("40"), source("4K HDR10").about("34 GB").id("34"), source("4K HDR10").about("8 GB").id("8"),
                source("4K HDR10").about("20 GB").id("20"), source("4K HDR10").id("unsaid"), source("1080p").about("9 GB").id("hd")];
    assert!(order(&near, 50, &[]) == ["20", "8", "34", "40", "unsaid", "hd"]);
}

#[test]
fn what_is_kept_on_the_device_is_the_better_one_of_two_light_ones() {
    let kept = || SourceTaste { is_kept: true, ..SourceTaste::new(SourceAim::Compatibility) };
    let order = |items: &[Source], room: i64, light: i64,
        cap: Option<i64>| ranked(items, &SourceTaste { room: room << 30, light: light << 30, cap: cap.map(|cap| cap << 30), ..kept() });
    let copies = [source("4K HDR10").about("8 GB").id("8"), source("4K HDR10").about("24 GB").id("24"), source("4K HDR10").about("12 GB").id("12"),
        source("1080p").about("20 GB").id("hd")];
    assert!(order(&copies, 0, 25, None) == ["24", "12", "8", "hd"]);
    // Each episode of a season takes less.
    assert!(order(&copies, 0, 12, None) == ["12", "8", "24", "hd"]);
    // A film that has only large ones in 4K, with and without the room for it.
    let films = [source("1080p").about("9 GB").id("hd"), source("4K HDR10").about("80 GB").id("80"), source("4K HDR10").about("45 GB").id("45")];
    assert!(order(&films, 100, 25, None) == ["45", "80", "hd"]);
    assert!(order(&films, 60, 25, None) == ["45", "hd", "80"]);
    assert!(order(&films, 0, 25, None) == ["hd", "45", "80"]);
    // For who wants small files: 4K for as long as it is one, and never the large ones first.
    assert!(order(&copies, 0, 25, Some(12)) == ["12", "8", "hd", "24"]);
    assert!(order(&films, 100, 25, Some(12))[0] == "hd");
    let found = SourceChooser::ranked(&sources(&copies), &best(), &taste(), &FxHashSet::default());
    assert!(!SourceChooser::is_settled(&sources_with(&copies, None, LoadState::Loading), &found[0], &kept()));
}

#[test]
fn a_source_that_did_not_open_is_forgotten_after_a_day() {
    Settings::alone();
    let (video, now, day) = ("tt-only-in-this-test:1:1", Date::now(), 25.0 * 60.0 * 60.0);
    KeptSources::set_lately(video, now - day);
    assert!(!KeptSources::has_lately(video, now));
    KeptSources::set_lately(video, now);
    assert!(KeptSources::has_lately(video, now) && !KeptSources::has_lately("tt-only-in-this-test:1:2", now));
    assert!(!KeptSources::has("tt-only-in-this-test"));
    assert!(!KeptSources::has_lately(video, now + day));
}

#[test]
fn picture_and_sound_make_up_for_a_somewhat_smaller_file() {
    let items = [source("4K HDR10").about("50 GB").id("hdr"), source("4K DV").about("46 GB").id("dv"), source("4K HDR10 DTS-HD MA 5.1").about("49 GB")
        .id("sound")];
    assert!(order(&items) == ["sound", "dv", "hdr"]);
    assert!(order(&[source("4K HDR10").about("80 GB").id("hdr"), source("4K DV Atmos").about("46 GB").id("dv")]) == ["hdr", "dv"]);
}

#[test]
fn the_least_compressed_picture_leads() {
    let items = [copy("BRRip", "9", "brrip"), copy("HDTV", "9", "tv"), copy("WEBRip", "9", "webrip"), copy("WEB-DL", "9", "web"),
                 copy("BluRay.x265", "9", "encode"), copy("BluRay.REMUX", "9", "remux")];
    assert!(order(&items) == ["remux", "encode", "web", "webrip", "tv", "brrip"]);
    assert!(order_with(&items, SourceAim::Compatibility, None, &best()) == ["remux", "encode", "web", "webrip", "tv", "brrip"]);
    // The same without any size.
    assert!(order(&[copy("WEBRip", "", "webrip"), copy("WEB-DL", "", "web"), copy("BluRay.REMUX", "", "remux")]) == ["remux", "web", "webrip"]);
    // A film isn't larger because more was lost.
    assert!(order(&[copy("BluRay.x265", "40", "encode"), copy("BluRay.REMUX", "38", "remux")]) == ["remux", "encode"]);
    // Nothing was lost in a torrent of many either.
    let torrent = source("Cloud").about("👤 300 💾 60 GB").file("Dust.Choir.2024.2160p.HDR10.BluRay.REMUX.mkv").kind(SourceKind::Torrent).id("torrent");
    assert!(order(&[copy("WEB-DL", "20", "web"), torrent]) == ["torrent", "web"]);
}

#[test]
fn a_blu_ray_squeezed_harder_than_a_download_comes_after_it() {
    let items = [copy("BluRay.x265", "6", "tiny"), copy("WEB-DL.HEVC", "20", "web"), copy("BluRay.x265", "14", "encode"), copy("WEBRip.x265", "20", "webrip")];
    assert!(order(&items) == ["encode", "web", "tiny", "webrip"]);
    // HEVC needs less for the same picture.
    let hd = |words: &str, size: &str, id: &str| source("Cloud").about(size).file(&format!("Dust.Choir.2024.1080p.{words}.mkv")).id(id);
    assert!(order(&[hd("WEB-DL.H.264", "8 GB", "web"), hd("BluRay.x265", "3 GB", "encode")]) == ["encode", "web"]);
    assert!(order(&[hd("WEB-DL.H.264", "8 GB", "web"), hd("BluRay.x264", "3 GB", "encode")]) == ["web", "encode"]);
}

#[test]
fn what_doesnt_say_how_it_was_made_goes_by_its_size() {
    let items = [copy("WEB-DL", "20", "web"), copy("BluRay.REMUX", "60", "remux"), copy("BluRay.x265", "25", "encode")];
    assert!(order(&[&items[..], &[copy("HEVC", "120", "unsaid")]].concat()) == ["unsaid", "remux", "encode", "web"]);
    assert!(order(&[&items[..], &[copy("HEVC", "50", "unsaid")]].concat()) == ["remux", "unsaid", "encode", "web"]);
    assert!(order(&[&items[..], &[copy("HEVC", "22", "unsaid")]].concat()) == ["remux", "encode", "unsaid", "web"]);
    assert!(order(&[&items[..], &[copy("HEVC", "5", "unsaid")]].concat()) == ["remux", "encode", "web", "unsaid"]);
    assert!(order(&[&items[..], &[copy("HEVC", "", "unsaid")]].concat()) == ["remux", "encode", "web", "unsaid"]);
}

#[test]
fn the_least_compressed_sound_leads_among_equal_pictures() {
    let order_of = |words: &[&str], start: &str, size: &str| {
        let mut order = order(&words.iter().map(|one| copy(&format!("{start}.{one}"), size, one)).collect::<Vec<_>>());
        order.reverse();
        order
    };
    let words = ["MP3", "Opus", "AAC", "DD5.1", "DDP5.1", "DTS.5.1", "DTS-HD.HRA.5.1", "TrueHD.5.1"];
    for size in ["", "9"] {
        assert_eq!(order_of(&words, "WEB-DL", size), words);
        assert_eq!(order_of(&words, "BluRay.REMUX", size), words);
    }
    // Height, then more speakers, where equally little was lost.
    let lossless = ["FLAC.2.0", "DTS-HD.MA.5.1", "TrueHD.7.1", "TrueHD.7.1.Atmos"];
    assert_eq!(order_of(&lossless, "BluRay.REMUX", ""), lossless);
    // The pictures of two remuxes are the same, so a larger one with poorer sound isn't better.
    assert!(order(&[copy("REMUX.DD5.1", "70", "large"), copy("REMUX.DTS-HD.MA.5.1", "60", "sound")]) == ["sound", "large"]);
    // Elsewhere good sound doesn't make up for half the picture.
    assert!(order(&[copy("BluRay.DTS-HD.MA.5.1", "14", "sound"), copy("BluRay.DD5.1", "28", "picture")]) == ["picture", "sound"]);
}

#[test]
fn an_upscale_comes_after_a_real_picture_one_size_smaller() {
    let items = [source("4K AI upscaled REMUX TrueHD").about("90 GB").id("up4k"), source("8K upscale").about("95 GB").id("up8k"),
                 source("1080p WEBRip").about("3 GB").id("hd"), source("1080p upscaled").about("12 GB").id("uphd"), source("720p WEBRip").about("1 GB")
                     .id("720")];
    assert!(order(&items) == ["hd", "up4k", "up8k", "720", "uphd"]);
}

#[test]
fn upscales() {
    for file in ["Dust.Choir.1984.2160p.AI.Upscale.mkv", "Dust.Choir.1984.UPSUHD.2160p.mkv", "Dust.Choir.1984.2160p.AIEnhanced.mkv",
                  "Dust.Choir.1984.2160p.AI-Enhanced.x265.mkv", "Dust.Choir.1984.2160p.UpRez.mkv", "Dust.Choir.1984.2160p.ESRGAN.x265.mkv",
                  "Dust.Choir.1984.2160p.UPS.x265.mkv", "Dust.Choir.1984.2160p.HEVC-TheUpscaler.mkv"] {
        assert!(read(source("Cloud").file(file)).is_upscaled);
    }
}

#[test]
fn not_upscales() {
    for file in ["[Group] Ai Yori Aoshi - 01 (BD 1080p HEVC).mkv", "[Group] Ups and Downs - 01 (1080p).mkv", "AI.2024.2160p.WEB-DL.mkv",
                  "Dust.Choir.1984.4K.Remastered.2160p.BluRay.mkv"] {
        assert!(!read(source("Cloud").file(file)).is_upscaled);
    }
}

#[test]
fn an_image_of_a_disc_comes_last() {
    let image = source("Cloud").about("80 GB").file("Dust.Choir.2024.2160p.COMPLETE.UHD.BLURAY.iso").id("iso");
    assert!(order(&[image, copy("WEBRip", "9", "webrip")]) == ["webrip", "iso"]);
}

#[test]
fn the_list_leads_with_both_picks() {
    use SourceAim::*;
    let list = |items: &[Source]| SourceChooser::listed(&sources(items), &best(), &taste());
    let all = list(&long());
    assert!(all.picks(Quality) == ["120", "18"] && all.picks(Compatibility) == ["18", "120"]);
    assert_eq!(["120", "18", "47"].map(|id| all.pick_name(id)), [Some("Best quality".into()), Some("Best compatibility".into()), None]);
    let two = list(&[source("4K").about("9 GB").id("4k"), source("720p").id("small")]);
    assert!(two.picks(Quality) == ["4k"] && two.pick_name("4k").as_deref() == Some("Best quality and compatibility"));
    assert!(list(&[source("4K")]).picks(Quality).is_empty());
}

#[test]
fn only_what_was_picked_is_kept() {
    Settings::alone();
    let all = sources_with(&[source("4K").id("4k"), source("1080p").id("used")], Some("used"), LoadState::Ready);
    assert_eq!(SourceChooser::ranked(&all, &best(), &taste(), &FxHashSet::default())[0].id(), "4k");
    assert!(!KeptSources::has("tt1"));
    KeptSources::set("tt1", true);
    assert!(KeptSources::has("tt1"));
    KeptSources::set("tt1", false);
    assert!(!KeptSources::has("tt1"));
    for number in 0..301 { KeptSources::set(&format!("tt{number}"), true) }
    assert!(!KeptSources::has("tt0") && KeptSources::has("tt1") && KeptSources::has("tt300"));
}

#[test]
fn heavy_never_leads_while_another_will_do() {
    let items = [source("4K AV1").id("heavy"), source("720p H.264").id("easy")];
    assert!(order_with(&items, SourceAim::Quality, None, &plain()) == ["easy", "heavy"]);
    assert!(order(&items) == ["heavy", "easy"]);
    assert!(order_with(&[items[0].clone()], SourceAim::Quality, None, &plain()) == ["heavy"]);
    assert!(order_with(&items, SourceAim::Quality, Some("heavy"), &plain()) == ["easy", "heavy"]);
    assert!(order_with(&[items[0].clone(), source("4K VP9").id("other")], SourceAim::Quality, Some("other"), &plain()) == ["other", "heavy"]);
    // The processor keeps up with 1080p, and a blurry picture isn't worth the battery.
    let old = [source("Cloud").file("[A] Dust Choir (480p DVDRip XviD).avi").id("sd"), source("Cloud").file("[B] Dust Choir (1920x1080 Hi10P BD FLAC).mkv")
        .id("deep")];
    assert!(order_with(&old, SourceAim::Quality, None, &plain()) == ["deep", "sd"]);
    assert!(order_with(&[source("480p").id("sd"), items[0].clone()], SourceAim::Quality, None, &plain()) == ["heavy", "sd"]);
    assert!(order_with(&[items[0].clone(), source("1080p AV1").id("hd")], SourceAim::Quality, None, &plain()) == ["hd", "heavy"]);
}

#[test]
fn what_may_start_before_all_have_answered() {
    let least = |item: Source, screen: &Screen, limit, tongues: &[&str]| {
        let taste = SourceTaste { limit, tongues: tongues.iter().map(|one| one.to_string()).collect(), ..taste() };
        let choice = SourceChooser::ranked(&sources(&[item]), screen, &taste, &FxHashSet::default()).remove(0);
        (0..=3).find(|patience| SourceChooser::may_start(&choice, *patience, &taste))
    };
    let usual = |item| least(item, &best(), DataLimit::None, &[]);
    assert!(usual(source("4K")) == Some(1) && usual(source("1080p")) == Some(1)
        && usual(source("1080p").about("👤 90 💾 9 GB").kind(SourceKind::Torrent)) == Some(1));
    assert!(usual(source("720p")) == Some(2) && least(source("720p"), &best(), DataLimit::P720, &[]) == Some(1));
    assert!(usual(source("1080p CAM")) == Some(2) && usual(source("1080p").about("👤 1 💾 9 GB").kind(SourceKind::Torrent)) == Some(2));
    assert_eq!(least(source("Cloud").file("Dust.Choir.2023.Hindi.1080p.mkv"), &best(), DataLimit::None, &["en"]), Some(2));
    assert!(least(source("4K AV1"), &plain(), DataLimit::None, &[]) == Some(3) && usual(source("[RD download] 4K")).is_none());
}

#[test]
fn a_slow_evening_is_over_the_next_day() {
    Settings::alone();
    let (title, now) = ("tt-slow", Date::now());
    KeptSources::set(title, true);
    SlowSizes::set(title, Some(40 << 30), now);
    assert!(SlowSizes::of(title, now) == Some(40 << 30) && SlowSizes::of(title, now + 25.0 * 60.0 * 60.0).is_none());
    // "Always take the best"
    let changes = KeptSources::changes();
    KeptSources::free(title, "tt-slow:1:1");
    assert!(!KeptSources::has(title) && SlowSizes::of(title, now).is_none());
    assert_ne!(KeptSources::changes(), changes);
}

#[test]
fn the_one_used_before_leads() {
    let items = [source("4K").id("4k"), source("1080p").id("hd"), source("720p").id("used")];
    assert!(order_with(&items, SourceAim::Quality, Some("used"), &best()) == ["used", "4k", "hd"]);
    assert!(order_with(&items, SourceAim::Quality, Some("gone"), &best()) == ["4k", "hd", "used"]);
    let found = SourceChooser::ranked(&sources_with(&items, Some("used"), LoadState::Ready), &best(), &SourceTaste { keeps_last: true, ..taste() },
        &["used".to_owned()].into_iter().collect());
    assert_eq!(ids(&found), ["4k", "hd"]);
}

#[test]
fn mobile_data_has_a_limit() {
    let items = [source("4K").about("60 GB").id("4k"), source("1080p").about("30 GB").id("remux"), source("1080p").about("6 GB").id("hd"),
                 source("720p").about("2 GB").id("720"), source("4K").id("unknown")];
    let order = |limit, items: &[Source], aim, last, screen: &Screen| {
        let taste = SourceTaste { keeps_last: true, limit, ..SourceTaste::new(aim) };
        own_ids(&SourceChooser::ranked(&sources_with(items, last, LoadState::Ready), screen, &taste, &FxHashSet::default()))
    };
    assert!(order(DataLimit::None, &items, SourceAim::Quality, None, &best())[0] == "4k");
    assert!(order(DataLimit::P1080, &items, SourceAim::Quality, None, &best()) == ["hd", "720", "unknown", "remux", "4k"]);
    assert!(order(DataLimit::P720, &items, SourceAim::Quality, None, &best())[0] == "720");
    assert!(order(DataLimit::P1080, &items, SourceAim::Compatibility, None, &best())[0] == "hd");
    // The one from home is too large here, and the one from before isn't.
    assert!(order(DataLimit::P1080, &items, SourceAim::Quality, Some("4k"), &best())[0] == "hd");
    assert!(order(DataLimit::P1080, &items, SourceAim::Quality, Some("720"), &best())[0] == "720");
    // Where nothing keeps to it, the smallest.
    assert!(order(DataLimit::P720, &[items[0].clone(), items[1].clone(), items[2].clone()], SourceAim::Quality, None, &best())[0] == "hd");
    assert!(order(DataLimit::P1080, &[items[0].clone()], SourceAim::Quality, None, &best()) == ["4k"]);
    assert!(order(DataLimit::P1080, &[source("4K").id("easy"), source("1080p AV1").id("heavy")], SourceAim::Quality, None, &plain())[0] == "heavy");

    // Untouched and without a size, it is a large one.
    let unsaid = [source("1080p REMUX").id("remux"), source("1080p WEB-DL").about("6 GB").id("web"), source("1080p WEB-DL").id("unsaid")];
    assert!(order(DataLimit::P1080, &unsaid, SourceAim::Quality, None, &best()).last().unwrap() == "remux"
        && order(DataLimit::None, &unsaid, SourceAim::Quality, None, &best())[0] == "remux");

    let list = SourceChooser::listed(&sources(&items), &best(), &SourceTaste { limit: DataLimit::P1080, ..taste() });
    assert!(list.picks(SourceAim::Quality) == ["hd"] && list.pick_name("hd").as_deref() == Some("Best for mobile data") && list.pick_name("4k").is_none());

    let taste = SourceTaste { limit: DataLimit::P1080, ..SourceTaste::new(SourceAim::Compatibility) };
    let mut all = sources(&items[2..3]);
    all.groups.push(group("two", "Archive Direct", LoadState::Loading, &[]));
    let first = &SourceChooser::ranked(&all, &best(), &taste, &FxHashSet::default())[0];
    assert!(SourceChooser::is_settled(&all, first, &taste));
    assert!(!SourceChooser::is_settled(&all, first, &SourceTaste::new(SourceAim::Compatibility)));
}

#[test]
fn a_link_that_still_fetches_comes_last() {
    let items = [source("[RD download] Torrentio\n4k").id("later"), source("[RD+] Torrentio\n720p").id("now")];
    assert!(order_with(&items, SourceAim::Quality, Some("later"), &best()) == ["now", "later"]);
}

#[test]
fn otherwise_the_addons_order() {
    let numbers: Vec<String> = (0..30).map(|number| number.to_string()).collect();
    assert_eq!(order(&numbers.iter().map(|number| source("1080p").id(number)).collect::<Vec<_>>()), numbers);
    assert!(order(&[]).is_empty());
}

#[test]
fn the_list_has_everything() {
    let items = [source("Broken").kind(SourceKind::Unsupported).id("no"), source("Shop").kind(SourceKind::Page).id("page"), source("720p").id("yes")];
    assert!(order(&items) == ["yes"]);
    assert!(ids(&listed_all(&items)) == ["yes", "page", "no"]);
}

#[test]
fn when_to_stop_waiting() {
    use LoadState::*;
    use SourceAim::*;
    let settled = |item: Source, aim, last, state, screen: &Screen| {
        let taste = SourceTaste { keeps_last: true, ..SourceTaste::new(aim) };
        let mut all = sources_with(&[item], last, Ready);
        all.groups.push(group("two", "Archive Direct", state, &[]));
        let choice = &SourceChooser::ranked(&all, screen, &taste, &FxHashSet::default())[0];
        SourceChooser::is_settled(&all, choice, &taste)
    };
    let usual = |item| settled(item, Compatibility, None, Loading, &best());
    assert!(usual(source("4K")));
    assert!(!usual(source("4K").about("40 GB")));
    // Another add-on can have a larger one.
    assert!(!settled(source("4K"), Quality, None, Loading, &best()));
    assert!(settled(source("4K"), Quality, Some("a"), Loading, &best()));
    assert!(settled(source("4K"), Quality, None, Ready, &best()));
    assert!(!usual(source("1080p")));
    assert!(settled(source("1080p"), Compatibility, Some("a"), Loading, &best()));
    assert!(settled(source("1080p"), Compatibility, None, Failed, &best()));
    assert!(!usual(source("4K").about("👤 900").kind(SourceKind::Torrent)));
    assert!(!usual(source("4K CAM")));
    assert!(!settled(source("4K AV1"), Compatibility, None, Loading, &plain()));
    assert!(!settled(source("4K AV1"), Compatibility, Some("a"), Loading, &plain()));
    assert!(!usual(source("[RD download] 4K")));
}

#[test]
fn who_still_has_to_answer() {
    use LoadState::*;
    let mut all = sources_with(&[], None, Empty);
    assert!(SourceChooser::has_answered(&all));
    for (at, (addon, state)) in [("A", Waiting), ("B", Loading), ("B", Loading), ("C", Failed), ("D", Ready)].into_iter().enumerate() {
        all.groups.push(group(&at.to_string(), addon, state, &[]));
    }
    assert!(!SourceChooser::has_answered(&all));
    assert_eq!(SourceChooser::still_asking(&all), ["A", "B"]);
    assert!(SourceChooser::has_answered(&Sources::default()));
    assert_eq!(SourceWords::count(7, &SourceChooser::still_asking(&all), false), "7 so far. Still asking A and B.");
    assert_eq!(SourceWords::silent(&all), ["C"]);
}

#[test]
fn quick_with_many_sources() {
    let (name, description, ..) = super::facts_tests::SAMPLES[0];
    let many: Vec<Source> = (0..500).map(|number| source(name).about(description).file("Kestrel.Station.S01E02.2160p.DV.HEVC.mkv").id(&number.to_string()))
        .collect();
    let many = sources(&many);
    let start = std::time::Instant::now();
    let count = SourceChooser::ranked(&many, &best(), &taste(), &FxHashSet::default()).len();
    let time = start.elapsed();
    println!("500 sources took {time:?}");
    assert_eq!(count, 500);
    assert!(time.as_millis() < 200, "It took {time:?}");
}
