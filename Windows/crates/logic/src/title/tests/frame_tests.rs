use super::source_help::*;
use crate::core::{Source, SourceKind};
use crate::title::*;

fn choice(id: &str, name: &str) -> SourceChoice { of_kind(id, name, SourceKind::Link) }
fn of_kind(id: &str, name: &str, kind: SourceKind) -> SourceChoice {
    let item = source(name).kind(kind).id(id);
    SourceChoice::new(item.clone(), read(item), "Archive")
}
/// What was in it when it played.
fn opened_as(id: &str, name: &str, range: &str) -> SourceChoice {
    let item = source(name).id(id);
    SourceChoice::new(item.clone(), opened(item, &opened_file(3840, 2160, range, "HEVC", None)), "Archive")
}
fn in_file(choice: SourceChoice, file: &str) -> SourceChoice { SourceChoice { source: Source::clone(&choice.source).file(file).into(), ..choice } }

fn list(all: &[SourceChoice]) -> SourceList { SourceList { all: all.to_vec(), ..SourceList::default() } }
fn without(ids: &[&str]) -> FrameFailures { FrameFailures { ids: ids.iter().map(|id| id.to_string()).collect(), ..FrameFailures::default() } }

#[test]
fn chooses_the_first_ranked_blu_ray_and_generic_hdr() {
    let list = list(&[choice("a", "1080p BluRay HEVC 10bit"), choice("b", "4K BluRay HDR"),
                                choice("c", "1080p BluRay HEVC")]);
    let pair = list.frame_pair(&FrameFailures::default()).unwrap();
    assert!(pair.ordinary.id() == "a");
    assert!(pair.hdr.id() == "b");
}

#[test]
fn prefers_explicit_ranges_and_accepts_dual_formats() {
    let list = list(&[choice("a", "4K HDR"), choice("b", "1080p"), choice("c", "2160p DV HDR10+"),
                                choice("d", "1080p SDR"), choice("e", "2160p HDR10")]);
    let pair = list.frame_pair(&FrameFailures::default()).unwrap();
    assert!(pair.ordinary.id() == "d");
    assert!(pair.hdr.id() == "c");
}

#[test]
fn skips_unusable_or_unsupported_copies() {
    let list = list(&[choice("a", "1080p"), of_kind("b", "4K HDR10", SourceKind::Page),
                                of_kind("c", "4K HDR10", SourceKind::Unsupported), choice("d", "4K HLG"),
                                choice("e", "4K Dolby Vision"), opened_as("f", "4K HDR10", "Dolby Vision 5"),
                                choice("g", "2160p HDR10 upscale"), opened_as("h", "4K HDR10", "HLG"),
                                choice("i", "2160p HDR10 uncached"), choice("j", "4K HDR10 3D"),
                                opened_as("k", "2160p HDR10", "SDR")]);
    assert!(list.frame_pair(&FrameFailures::default()).is_none());
}

#[test]
fn pictures_come_from_the_best_ordinary1080p_copy() {
    let web = choice("w", "1080p WEB-DL");
    let disc = choice("r", "1080p BluRay REMUX");
    let torrent = of_kind("t", "1080p BluRay REMUX", SourceKind::Torrent);
    let others = [choice("a", "2160p BluRay REMUX"), choice("b", "720p BluRay"), choice("c", "1080p HDR10"), choice("d", "1080p upscale")];
    assert!(list(&others).picture_copy(&FrameFailures::default()).is_none());
    let list = list(&[&others[..], &[torrent, web, disc]].concat());
    assert!(list.picture_copy(&FrameFailures::default()).unwrap().id() == "r");
    assert!(list.picture_copy(&without(&["r"])).unwrap().id() == "w");
    assert!(list.picture_copy(&without(&["r", "w"])).unwrap().id() == "t");
}

#[test]
fn requires_distinct_copies_and_both_ranges() {
    let sdr = choice("a", "1080p");
    let hdr = choice("a", "2160p HDR10");
    assert!(list(&[sdr.clone(), hdr.clone()]).frame_pair(&FrameFailures::default()).is_none());
    assert!(list(&[sdr.clone(), choice("b", "SDR")]).frame_pair(&FrameFailures::default()).is_none());
    assert!(list(&[hdr.clone(), choice("b", "HDR")]).frame_pair(&FrameFailures::default()).is_none());
}

#[test]
fn skips_the_same_file_listed_by_two_providers() {
    let sdr = in_file(choice("a", "1080p SDR"), "Dust.Choir.2024.BluRay.mkv");
    let hdr = in_file(choice("b", "2160p HDR10"), "Dust.Choir.2024.BluRay.mkv");
    let list = list(&[sdr.clone(), hdr.clone(), choice("c", "1080p")]);
    let pair = list.frame_pair(&FrameFailures::default()).unwrap();
    assert!(pair.ordinary.id() == "c");
    assert!(pair.hdr.id() == "b");
}

#[test]
fn prefers_direct_links_and_uses_available_torrents_as_fallback() {
    let sdr = of_kind("a", "1080p SDR", SourceKind::Torrent);
    let hdr = of_kind("b", "4K HDR10", SourceKind::Torrent);
    let list = list(&[sdr.clone(), hdr.clone(), choice("c", "1080p"), choice("d", "4K HDR")]);
    let pair = list.frame_pair(&FrameFailures::default()).unwrap();
    assert!(pair.ordinary.id() == "c");
    assert!(pair.hdr.id() == "d");
    assert!(self::list(&[sdr.clone(), hdr.clone()]).frame_pair(&FrameFailures::default()).is_some());
}

#[test]
fn fallback_skips_failed_sources_files_and_pairs() {
    let hdr1 = in_file(choice("h1", "2160p HDR10"), "Movie.2024.2160p.HDR10.mkv");
    let hdr1_dup = in_file(choice("h1-dup", "2160p HDR10"), "Movie.2024.2160p.HDR10.mkv");
    let hdr2 = choice("h2", "2160p HDR10");
    let sdr1 = choice("s1", "1080p SDR");
    let sdr2 = choice("s2", "1080p BluRay");

    let list = list(&[sdr1, hdr1.clone(), hdr1_dup, sdr2, hdr2]);
    let first = list.frame_pair(&FrameFailures::default()).unwrap();
    assert!(first.ordinary.id() == "s1" && first.hdr.id() == "h1");

    // When h1 fails to fetch, excluding its id and file skips BOTH h1 and h1-dup, moving straight to h2 while keeping s1.
    let failed = FrameFailures { files: [OpenedFile::key_of(&hdr1.source)].into_iter().collect(), ..without(&["h1"]) };
    let second = list.frame_pair(&failed).unwrap();
    assert!(second.ordinary.id() == "s1" && second.hdr.id() == "h2");

    // When only the (s1, h2) pairing is incompatible (e.g. aspect ratio mismatch), excluding that pair switches to (s2, h2).
    let failed = FrameFailures { pairs: [SourceList::frame_pair_key(second.ordinary, second.hdr)].into_iter().collect(), ..failed.clone() };
    let third = list.frame_pair(&failed).unwrap();
    assert!(third.ordinary.id() == "s2" && third.hdr.id() == "h2");
}

#[test]
fn prefers_fast_streaming_encodes_over_giant_remuxes_with_fallback() {
    let huge_hdr = choice("h-remux", "2160p BluRay REMUX HDR10 💾 72 GB");
    let fast_hdr = choice("h-enc", "2160p BluRay HDR10 💾 14 GB");
    let huge_sdr = choice("s-remux", "1080p BluRay REMUX SDR 💾 34 GB");
    let fast_sdr = choice("s-enc", "1080p BluRay SDR 💾 6.5 GB");

    let list = list(&[huge_hdr, huge_sdr, fast_hdr, fast_sdr]);
    let first = list.frame_pair(&FrameFailures::default()).unwrap();
    assert!(first.hdr.id() == "h-enc" && first.ordinary.id() == "s-enc");

    // If the encode fails to fetch, it seamlessly falls back to the Remux.
    let fallback = list.frame_pair(&without(&["h-enc"])).unwrap();
    assert!(fallback.hdr.id() == "h-remux" && fallback.ordinary.id() == "s-enc");
}
