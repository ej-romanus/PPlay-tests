use super::source_help::*;
use crate::core::SourceKind;
use crate::look::{BadgeNamePlace, BadgeShape, FormatBadge};
use crate::player::{Codec, FilmCodec, Height, InfoRow, PlayerPick, Screen, SoundFormat, TrackSound};
use crate::title::*;
use pplay_base::AppLanguage;
use pplay_draw::{point, rect, size};

/// The name, what is said about it and the file, then the summary, the tags and the sound. "" for none.
pub type Sample = (&'static str, &'static str, &'static str, &'static str, &'static [&'static str], &'static str);

pub const SAMPLES: &[Sample] = &[
    ("Torrentio\n4k DV", "Kestrel.Station.S01.2160p.WEB-DL\nKestrel.Station.S01E02.2160p.WEB-DL.DDP5.1.Atmos.DV.HEVC-GRP.mkv\n👤 89 💾 14.2 GB ⚙️ TorrentGalaxy\n🇬🇧 / 🇮🇹", "",
         "4K Dolby Vision", &["WEB-DL", "Dolby Vision"], "Dolby Digital Plus with Atmos, 5.1"),
    ("[RD+] Torrentio\n4k HDR10+", "Dust.Choir.2024.UHD.BluRay.2160p.DTS-HD.MA.7.1.HDR10+.x265-GRP.mkv\n👤 12 💾 58.1 GB ⚙️ 1337x", "",
         "4K HDR10+", &["Blu-ray", "HDR10+"], "DTS-HD MA, 7.1"),
    ("[RD+] Comet 2160p", "📄 Dial.Tone.2023.2160p.HDR10.HEVC.DDP5.1\n📹 hevc • HDR10 • 10bit | 🔊 Dolby Digital Plus • 5.1\n⭐ WEB-DL\n👤 41 💾 9.8 GB 🔎 Comet|Zilean", "",
         "4K HDR10", &["WEB-DL", "HDR10"], "Dolby Digital Plus, 5.1"),
    ("[TORRENT🧲] Comet 1080p", "Moth Season 2021 1080p BluRay x264 AAC5 1\nSeeders: 7\nSize: 2.1 GB\nSource: Comet|YTS", "",
         "1080p H.264", &["Blu-ray", "H.264"], "AAC, 5.1"),
    ("MediaFusion RD ⚡️ 1080p", "📂 Velocity.Sundays.S02E05.1080p.AMZN.WEB-DL.DDP5.1.H.264-NTb.mkv\n💾 3.1 GB 👤 210\n🌐 English\n🔗 TorrentGalaxy", "",
         "1080p H.264", &["WEB-DL", "H.264"], "Dolby Digital Plus, 5.1"),
    ("[TB⚡] AIOStreams 2160p", "🎥 BluRay REMUX 🎞️ HEVC 🏷️ GRP\n📺 HDR10 | DV 🎧 Atmos | TrueHD 🔊 7.1\n📦 71.3 GB 👥 5 🔍 Knaben\n🌎 English | French", "",
         "4K Dolby Vision", &["Remux", "Dolby Vision"], "Dolby TrueHD with Atmos, 7.1"),
    ("🚀 FHD", "🎬 Half Past Never (2020)\n🎥 WEB-DL 🎞️ AV1 ⏱️ 1h:42m\n🎧 AAC 🔊 2.0\n📦 1.9 GB 📊 2.4 Mbps", "",
         "1080p AV1", &["WEB-DL", "AV1"], "AAC, stereo"),
    ("💿 HD", "🎬 Half Past Never\n📦 900 MB", "",
         "720p", &["💿 HD"], ""),
    ("Archive Direct", "720p, H.264", "",
         "720p H.264", &["H.264"], ""),
    ("Night Owl", "", "north_of_nothing_1975_576p_xvid_stereo.avi",
         "576p XviD", &["XviD"], "stereo"),
    ("Torrentio\nDVDRip", "Under Glass (1998) DVDRip XviD\n👤 3 💾 699.9 MB ⚙️ Rutor", "",
         "480p XviD", &["DVD", "XviD"], ""),
    ("Torrentio\nHDRip", "Under.Glass.2019.HDRip.XviD.AC3-EVO\n👤 3 💾 1.37 GB", "",
         "480p XviD", &["Re-encode", "XviD"], "Dolby Digital"),
    // Four more speakers overhead, and a codec that starts with the same letter.
    ("Cloud", "", "Dust.Choir.2024.2160p.UHD.BluRay.DTS-X.7.1.HDR10.x265.mkv",
         "4K HDR10", &["Blu-ray", "HDR10"], "DTS:X, 7.1"),
    ("Cloud", "Dust Choir 2024 1080p BluRay DTS:X 7.1 x264", "",
         "1080p H.264", &["Blu-ray", "H.264"], "DTS:X, 7.1"),
    ("Cloud", "", "Dust.Choir.2024.1080p.BluRay.DTS.x.264.mkv",
         "1080p H.264", &["Blu-ray", "H.264"], "DTS"),
    // A year, and a film called after one.
    ("Cloud", "", "2160.1440.2009.mkv",
         "2160 1440 2009", &["2160 1440 2009"], ""),
    ("Cloud", "", "2067.2020.1080p.BluRay.x265.mkv",
         "1080p HEVC", &["Blu-ray", "HEVC"], ""),
    // A restored film.
    ("Torrentio\n1080p", "", "The.Glass.Regent.1979.4K.Remastered.1080p.BluRay.x264.DTS.mkv",
         "1080p H.264", &["Blu-ray", "H.264"], "DTS"),
    ("Cloud", "", "The.Glass.Regent.1979.UHD.BluRay.1080p.DDP.5.1.x264.mkv",
         "1080p H.264", &["Blu-ray", "H.264"], "Dolby Digital Plus, 5.1"),
    // A wide picture with fewer lines, and frames per second.
    ("Cloud", "", "Dust Choir (2024) 3840x1600 HLG 10-bit H.265.mp4",
         "4K HDR", &["HDR"], ""),
    ("Cloud", "Picture 1920 × 1080, sound 5.1", "",
         "1080p", &[], "5.1"),
    ("Cloud", "", "Velocity.Sundays.1x05.1080p60.VP9.webm",
         "1080p VP9", &["VP9"], ""),
    ("Cloud", "", "Kestrel.Station.S01E04.1440p.WEB.HDR.10bit.HEVC.mkv",
         "1440p HDR", &["WEB-DL", "HDR"], ""),
    // 8K, also when the add-on's own label stops at 4K, and what was made from 8K.
    ("Torrentio\n4k HDR", "Dust.Choir.2024.8K.AI.Upscale.HDR.10bit.x265-GRP\n👤 14 💾 92.1 GB ⚙️ 1337x", "",
         "8K upscale HDR", &["Upscaled", "HDR"], ""),
    ("[RD+] Comet 2160p", "📄 Dust.Choir.2024.8K.Upscaled.DV.HEVC.DDP5.1", "Dust.Choir.2024.8K.Upscaled.DV.HEVC.DDP5.1.mkv",
         "8K upscale Dolby Vision", &["Upscaled", "Dolby Vision"], "Dolby Digital Plus, 5.1"),
    ("Torrentio\n4k", "", "Dust.Choir.2024.4320p.WEB.AV1.mkv",
         "8K AV1", &["WEB-DL", "AV1"], ""),
    ("Torrentio\n4k", "Dust Choir (2024) 4320p HEVC\n👤 14", "",
         "8K HEVC", &["HEVC"], ""),
    ("Cloud", "", "Dust.Choir.2024.2160p.Upscaled.8K.HEVC.mkv",
         "8K upscale HEVC", &["Upscaled", "HEVC"], ""),
    ("Cloud", "", "Dust.Choir.2024.8K.upscaled.from.4K.HEVC.mkv",
         "8K upscale HEVC", &["Upscaled", "HEVC"], ""),
    ("Cloud", "", "Dust Choir 2024 7680x4320 HEVC.mp4",
         "8K HEVC", &["HEVC"], ""),
    ("Cloud", "", "Dust.Choir.1984.8K.Scan.2160p.HEVC.mkv",
         "4K HEVC", &["HEVC"], ""),
    ("Cloud", "", "Dust.Choir.1984.2160p.8K.HEVC.mkv",
         "4K HEVC", &["HEVC"], ""),
    ("Cloud", "", "Dust.Choir.1984.1080p.AI.Enhanced.4K.x265.mkv",
         "4K upscale HEVC", &["Upscaled", "HEVC"], ""),
    ("Cloud", "", "Dust.Choir.1984.2160p.Not.Upscaled.HEVC.mkv",
         "4K HEVC", &["HEVC"], ""),
    // Said to be made plain.
    ("Cloud", "", "Dust.Choir.2024.2160p.WEB-DL.SDR.HEVC.EAC3.5.1.mkv",
         "4K HEVC", &["WEB-DL", "HEVC"], "Dolby Digital Plus, 5.1"),
    ("Cloud", "", "Dust.Choir.2024.2160p.DoVi.HDR10Plus.DDPA5.1.mkv",
         "4K Dolby Vision", &["Dolby Vision"], "Dolby Digital Plus with Atmos, 5.1"),
    ("Cloud", "", "Dust.Choir.2024.2160p.Dolby.Vision.TrueHD.7.1.Atmos.mkv",
         "4K Dolby Vision", &["Dolby Vision"], "Dolby TrueHD with Atmos, 7.1"),
    ("WatchHub", "Night Owl\nSubscription", "",
         "WatchHub", &["WatchHub"], ""),
    // None of these numbers is about speakers.
    ("Cloud 1080p", "⭐ 7.1/10 IMDb 7.1\n5.1 GB", "",
         "1080p", &["Cloud 1080p"], ""),
    ("Cloud", "", "فيلم.2021.1080p.x264.mkv",
         "1080p H.264", &["H.264"], ""),
    // Between the number and the first word that is surely about the copy.
    ("Cloud", "", "Kestrel.Station.S02E08.DV.2160p.WEB.H265-GRP.mkv",
         "4K Dolby Vision", &["WEB-DL", "Dolby Vision"], ""),
    ("Cloud", "", "Kestrel.Station.S02E08.DV.HDR.2160p.mkv",
         "4K Dolby Vision", &["Dolby Vision"], ""),
    ("Cloud", "", "Kestrel.Station.S01E01.H265.HDR.DV.UHD.mkv",
         "4K Dolby Vision", &["Dolby Vision"], ""),
    ("Cloud", "", "[Group] Dust Choir - S01E01 [BD 1080p].mkv",
         "1080p", &["Blu-ray"], ""),
    ("Cloud", "", "[Group] Dust Choir S04E01 [AV1][OPUS].mkv",
         "AV1", &["AV1"], "Opus"),
    // Spelled as few do.
    ("Cloud", "", "Dust.Choir.2014.WEBMux.1080p.iTA.ENG.mkv",
         "1080p", &["WEB-DL"], ""),
    ("Cloud", "", "Dust.Choir.2014.DLMux.1080p.mkv",
         "1080p", &["WEB-DL"], ""),
    ("Cloud", "", "Dust.Choir.2014.HD-Rip.720p.mkv",
         "720p", &["Re-encode"], ""),
    ("Cloud", "", "Dust.Choir.2014.br-rip.720p.mkv",
         "720p", &["Re-encode"], ""),
    ("Cloud", "", "Dust.Choir.2014.UHDRip.2160p.mkv",
         "4K", &["Blu-ray"], ""),
    ("Cloud", "", "Dust.Choir.2006.HDDVD.1080p.mkv",
         "1080p", &["Blu-ray"], ""),
    ("Cloud", "", "Dust.Choir.2006.1080p.Remux.VC-1.mkv",
         "1080p VC-1", &["Remux", "VC-1"], ""),
    ("Cloud", "", "Dust.Choir.2006.m1080p.x264.mkv",
         "1080p H.264", &["H.264"], ""),
    ("Cloud", "", "Dust.Choir.2023.BLURAY.1080p.AVC.DTS-HD.MA.5.1-GRP.m2ts",
         "1080p H.264", &["Full disc", "H.264"], "DTS-HD MA, 5.1"),
    // What television and these codecs had before there was more.
    ("Cloud", "", "Kestrel.Station.S01E02.HDTV.x264.mkv",
         "480p H.264", &["TV", "H.264"], ""),
    ("Cloud", "", "Kestrel.Station.S01E02.XviD.MP3.avi",
         "480p XviD", &["XviD"], "MP3"),
];

#[test]
fn what_it_is() {
    for (name, description, file, summary, tags, sound) in SAMPLES {
        let facts = read(source(name).about(description).file(file));
        assert_eq!((facts.summary.as_str(), heard(&facts).as_str()), (*summary, *sound), "{name} {description} {file}");
        assert_eq!(facts.tags, *tags, "{name} {description} {file}");
        assert!(!facts.is_recording && !facts.is_3d && !facts.is_not_ready);
    }
}

/// From untouched to squeezed twice.
#[test]
fn how_it_was_made() {
    for (file, making) in [
    ("Dust.Choir.2024.COMPLETE.UHD.BLURAY-GRP", Some(Making::Disc)), ("Dust Choir 2024 2160p BDMV", Some(Making::Disc)),
        ("Dust.Choir.2024.1080p.BD50.AVC.DTS-HD.MA.5.1", Some(Making::Disc)),
    ("Dust.Choir.2024.2160p.UHD.BluRay.REMUX.HEVC.mkv", Some(Making::Remux)), ("Dust.Choir.2024.BDRemux.1080p.mkv", Some(Making::Remux)),
        ("Dust Choir 2024 BD-Remux 1080p.mkv", Some(Making::Remux)),
    ("Dust.Choir.2024.UHDRemux.mkv", Some(Making::Remux)), ("Dust.Choir.1998.DVD.Remux.mkv", Some(Making::Remux)),
    ("Dust.Choir.2024.1080p.Blu-Ray.x264.mkv", Some(Making::Encode)), ("Dust.Choir.2024.1080p.BDRip.x265.mkv", Some(Making::Encode)),
        ("[Group] Dust Choir - 01 (BD 1080p HEVC).mkv", Some(Making::Encode)),
    ("Dust.Choir.1998.DVDRip.XviD.avi", Some(Making::Dvd)),
    ("Dust.Choir.2024.2160p.WEB-DL.HEVC.mkv", Some(Making::Web)), ("Dust.Choir.2024.1080p.WEBDL.mkv", Some(Making::Web)),
        ("Kestrel.Station.S01E02.1080p.WEB.h264-GRP.mkv", Some(Making::Web)),
    ("Kestrel.Station.S01E02.1080p.AMZN.WEB.DL.mkv", Some(Making::Web)),
    ("Dust.Choir.2024.1080p.WEBRip.x265.mkv", Some(Making::WebRip)), ("Dust.Choir.2024.1080p.WEB-Rip.x265.mkv", Some(Making::WebRip)),
    ("Kestrel.Station.S01E02.720p.HDTV.x264.mkv", Some(Making::Tv)), ("Kestrel.Station.S01E02.PDTV.XviD.avi", Some(Making::Tv)),
    ("Dust.Choir.2024.720p.BRRip.x264.mkv", Some(Making::CopyOfCopy)), ("Dust.Choir.2024.HDRip.XviD.avi", Some(Making::CopyOfCopy)),
        ("Dust.Choir.2024.WEB-DLRip.avi", Some(Making::CopyOfCopy)),
    ("Dust.Choir.2024.1080p.mkv", None), ("The.Web.2024.1080p.mkv", None), ("Web.of.Glass.2024.1080p.mkv", None),
] {
        assert!(read(source("Cloud").file(file)).making == making);
        assert!(read(source("Cloud").about(file)).making == making);
    }
}

#[test]
fn the_file_says_how_it_was_made_before_the_addon_does() {
    assert!(read(source("Cloud BluRay").about("WEBRip").file("Dust.Choir.2024.1080p.WEB-DL.mkv")).making == Some(Making::Web));
    assert!(read(source("Cloud BluRay REMUX").file("Dust.Choir.2024.1080p.mkv")).making == Some(Making::Remux));
    // The torrent's name, and one of its files.
    assert!(read(source("Torrentio").about("Kestrel.Station.S01.BluRay.REMUX\nKestrel.Station.S01E02.BluRay.mkv")).making == Some(Making::Remux));
}

/// From nothing lost to the most.
#[test]
fn what_is_heard() {
    for (words, sound) in [
    ("LPCM.2.0", "PCM, stereo"), ("FLAC.2.0", "FLAC, stereo"), ("TrueHD.7.1", "Dolby TrueHD, 7.1"), ("DTS-HD.MA.5.1", "DTS-HD MA, 5.1"),
    ("DTS-HDMA.7.1", "DTS-HD MA, 7.1"), ("DTSHD.MA.5.1", "DTS-HD MA, 5.1"), ("DTS-HD.5.1", "DTS-HD MA, 5.1"), ("DTS-X.7.1", "DTS:X, 7.1"),
    ("DTS-HD.HRA.5.1", "DTS-HD HRA, 5.1"), ("DTS-HD.HR.5.1", "DTS-HD HRA, 5.1"), ("DTS.5.1", "DTS, 5.1"), ("DTS-ES.6.1", "DTS"), ("DTS5.1", "DTS, 5.1"),
    ("DDP5.1", "Dolby Digital Plus, 5.1"), ("DD+5.1", "Dolby Digital Plus, 5.1"), ("E-AC-3.5.1", "Dolby Digital Plus, 5.1"), ("EAC3", "Dolby Digital Plus"),
    ("DDP51", "Dolby Digital Plus"), ("DD5.1", "Dolby Digital, 5.1"), ("AC3", "Dolby Digital"), ("AC-3", "Dolby Digital"), ("AAC2.0", "AAC, stereo"),
    ("Opus.5.1", "Opus, 5.1"), ("MP3", "MP3"), ("TrueHD.Atmos.7.1.DDP5.1", "Dolby TrueHD with Atmos, 7.1"),
    ("DTS", "DTS"), ("DTS.X7.1", "DTS:X, 7.1"), ("DTS:X.7.1", "DTS:X, 7.1"),
] {
        assert!(heard(&read(source("Cloud").file(&format!("Dust.Choir.2024.1080p.{words}.x264.mkv")))) == sound);
    }
}

/// The x of "x264" isn't the one of DTS:X.
#[test]
fn ordinary_dts() {
    for words in ["DTS.x264", "DTS.x265", "DTS x266", "DTS.x.264"] {
        assert!(heard(&read(source("Cloud").file(&format!("Dust.Choir.1995.1080p.BluRay.{words}-GRP.mkv")))) == "DTS");
    }
}

#[test]
fn sound_in_whole_words() {
    assert!(heard(&read(source("Cloud").about("🎧 Dolby Digital Plus | Dolby Digital"))) == "Dolby Digital Plus");
    assert!(heard(&read(source("Cloud").about("Dolby Digital 5.1"))) == "Dolby Digital, 5.1");
    assert!(read(source("Cloud").about("Dolby Vision")).sound.is_none());
    assert!(read(source("Cloud").file("Opus.of.Glass.1995.1080p.mkv")).sound.is_none());
    // Discs have height in TrueHD, and streaming services in Dolby Digital Plus.
    assert!(heard(&read(source("Cloud").file("Dust.Choir.2024.2160p.REMUX.Atmos.mkv"))) == "Dolby TrueHD with Atmos");
    assert!(heard(&read(source("Cloud").file("Dust.Choir.2024.2160p.WEB-DL.Atmos.mkv"))) == "Dolby Digital Plus with Atmos");
    assert!(heard(&read(source("Cloud 1080p Atmos"))) == "Dolby Atmos");
}

#[test]
fn badges() {
    fn badges(file: &str) -> Vec<FormatBadge> { read(source("Cloud").file(&format!("Dust.Choir.2024.{file}.mkv"))).badges() }
    let disc = badges("2160p.UHD.BluRay.REMUX.DV.HEVC.TrueHD.7.1.Atmos");
    assert!(shapes(&disc) == [BadgeShape::Mark("mark-bluray"), BadgeShape::Mark("mark-dolby"), BadgeShape::Mark("mark-dolby")]);
    assert!(texts(&disc) == ["Lossless", "Vision", "Lossless Atmos 7.1"]);
    assert!(words_of(&disc) == ["Lossless, Blu-ray remux", "Dolby Vision", "Dolby TrueHD with Atmos, 7.1, lossless"]);
    assert!(shapes(&badges("2160p.WEB-DL.HDR10+.FLAC.2.0")) == [BadgeShape::Plain, BadgeShape::Line, BadgeShape::Plain]);
    assert!(texts(&badges("1080p.BluRay.x265.DTS-HD.MA.5.1")) == ["Encode", "HEVC", "Lossless 5.1"]);
    assert!(shapes(&badges("2160p.HDR.DTS-X")) == [BadgeShape::Line, BadgeShape::Mark("mark-dtsx")]);
    assert!(shapes(&badges("576p.DVD.Remux")) == [BadgeShape::Mark("mark-dvd")]);
    assert!(shapes(&badges("2160p")) == [BadgeShape::Plain]);
    assert!(texts(&badges("1998.DVDRip.AC3")) == ["Encode", "Digital"]);
    // Only sound is known, and not of which kind.
    assert!(texts(&read(source("Cloud").about("1080p, sound 5.1")).badges()) == ["5.1"]);
}

#[test]
fn full_names_under_the_pointer() {
    fn names(file: &str) -> Vec<String> { words_of(&read(source("Cloud").file(&format!("Dust.Choir.2024.{file}.mkv"))).badges()) }
    assert!(names("1080p.BluRay.REMUX.AVC.DTS-HD.MA.5.1") == ["Lossless, Blu-ray remux", "H.264, AVC", "DTS-HD Master Audio, 5.1, lossless"]);
    assert!(names("2160p.WEB-DL.HDR10+.DDP5.1.Atmos") == ["WEB-DL, as the service streams it", "HDR10+", "Dolby Digital Plus with Atmos, 5.1"]);
    // Beside the badge, and never past the sides.
    let corner = |badge, outside| BadgeNamePlace::corner(size(100.0, 20.0), badge, 300.0, outside);
    assert!(corner(rect(130.0, 60.0, 40.0, 16.0), false) == point(100.0, 34.0));
    assert!(corner(rect(0.0, 10.0, 40.0, 16.0), false) == point(8.0, 32.0));
    assert!(corner(rect(280.0, 10.0, 20.0, 16.0), true) == point(192.0, -16.0));
}

/// EJ's wish: "Lossless" where nothing is lost, and otherwise how it was compressed.
#[test]
fn lossless_or_how_it_was_compressed() {
    for (file, badges) in [
    ("2160p.REMUX.HDR10.TrueHD.Atmos.7.1", &["Lossless", "HDR10", "Lossless Atmos 7.1"][..]),
        ("1080p.COMPLETE.BLURAY.LPCM.2.0", &["Lossless", "Lossless stereo"]),
    ("1080p.BluRay.x264.FLAC", &["Encode", "H.264", "Lossless sound"]), ("2160p.WEB-DL.HEVC.DDP5.1", &["WEB-DL", "HEVC", "Digital Plus 5.1"]),
    ("1080p.WEBRip.x265.AAC", &["WEBRip", "HEVC", "AAC"]), ("2160p.BluRay.HDR10.DTS-X.7.1", &["Encode", "HDR10", "Lossless 7.1"]),
    ("1080p.BluRay.x264.DTS.5.1", &["Encode", "H.264", "5.1"]),
] {
        assert!(texts(&read(source("Cloud").file(&format!("Dust.Choir.2024.{file}.mkv"))).badges()) == badges);
    }
}

#[test]
fn names_of_anime_files() {
    fn badges(file: &str) -> Vec<String> { words_of(&read(source("Cloud").file(file)).badges()) }
    assert!(badges("[Coalgirls] Hunter x Hunter 131 (1920x1080 Blu-ray FLAC) [ABCD1234].mkv") == ["Blu-ray encode", "FLAC, lossless"]);
    assert!(badges("[THORA] Dust Choir - 05 (BD1920x1080,x264-Hi10P,FLACx2).mkv") == ["Blu-ray encode", "H.264, AVC", "FLAC, lossless"]);
    assert!(read(source("Cloud").file("[THORA] Dust Choir - 05 (BD1920x1080,x264-Hi10P,FLACx2).mkv")).quality == Quality::P1080);
    assert!(badges("[Beatrice-Raws] Dust Choir 05 [BDRip 1920x1080 HEVC DTSx2].mkv") == ["Blu-ray encode", "HEVC, H.265", "DTS"]);
    assert!(badges("[Group] Dust Choir [05][Hi10p_1080p][x264_2flac_ac3].mkv") == ["H.264, AVC", "FLAC, lossless"]);
    let main10 = read(source("Cloud").file("[Group] Dust Choir [05][Ma10p_1080p].mkv"));
    assert!(main10.codec == Some(FilmCodec::Hevc) && main10.bits == Some(10));
    assert!(read(source("Cloud").file("[Group] Dust Choir - 05 [1080p][AVC-YUV420P10].mkv")).bits == Some(10));
}

/// Some groups only work from discs, and others only from one streaming service. That is a guess, and says so.
#[test]
fn groups_that_do_one_thing() {
    let coalgirls = read(source("Cloud").file("Coalgirls Hunter x Hunter 131"));
    assert!(coalgirls.making == Some(Making::Encode) && coalgirls.is_likely_making);
    assert!(texts(&coalgirls.badges()) == ["Likely Blu-ray encode"]);
    assert!(texts(&read(source("Cloud").file("[SubsPlease] Dust Choir - 05 (1080p) [ABCD1234].mkv")).badges()) == ["Likely WEB-DL"]);
    assert!(read(source("Cloud").about("Dust.Choir.S01E05.1080p-VCB-Studio")).making == Some(Making::Encode));
    // What it says itself counts more, and a title isn't a group.
    let dvd = read(source("Cloud").file("[Coalgirls] Dust Choir 05 (704x480 DVD).mkv"));
    assert!(dvd.making == Some(Making::Dvd) && !dvd.is_likely_making);
    assert!(read(source("Cloud").file("Thora.Rising.2024.1080p.mkv")).making.is_none());
    assert!(read(source("Cloud").file("Dust.Choir.2024.1080p.mkv")).making.is_none());
}

#[test]
fn what_sea_dex_calls_the_file_counts() {
    let bare = source("Cloud").file("Hunter 131.mkv");
    let facts = listed(bare, "[Group] Hunter - 131 (BD Remux 1080p AVC FLAC).mkv");
    assert!(facts.quality_name == "1080p" && texts(&facts.badges()) == ["Lossless", "H.264", "Lossless sound"]);
    // Its own name goes first.
    let named = listed(source("Cloud").file("Hunter 131 720p x265.mkv"), "[Group] Hunter - 131 (BD 1080p AVC).mkv");
    assert!(named.quality_name == "720p" && named.codec == Some(FilmCodec::Hevc) && named.making == Some(Making::Encode));
}

/// Once it has played, the file itself says what is in it.
#[test]
fn what_the_opened_file_says_counts() {
    let hevc = opened_file(1920, 1080, "SDR", "HEVC", Some(SoundFormat { codec: Some(Codec::Flac), height: None, speakers: 2 }));
    let facts = opened(source("Cloud").file("Coalgirls Hunter x Hunter 131"), &hevc);
    assert!(facts.quality_name == "1080p" && facts.codec == Some(FilmCodec::Hevc)
        && texts(&facts.badges()) == ["Likely Blu-ray encode", "HEVC", "Lossless stereo"]);
    // A wrong promise is put right, and what only the name can know stays.
    let vision = opened_file(3840, 1600, "HDR10", "HEVC", Some(SoundFormat { codec: Some(Codec::TrueHD), height: None, speakers: 8 }));
    let promised = opened(source("Cloud").file("Dust.Choir.2024.1080p.BluRay.REMUX.HDR10+.TrueHD.Atmos.5.1.mkv"), &vision);
    assert!(promised.quality_name == "4K" && promised.picture == Picture::Hdr10Plus && promised.making == Some(Making::Remux));
    assert!(promised.sound == Some(SoundFormat { codec: Some(Codec::TrueHD), height: Some(Height::Atmos), speakers: 8 }));
    let flat = opened(source("Cloud").file("Dust.Choir.2024.2160p.HDR.mkv"), &hevc);
    assert!(flat.picture == Picture::Plain && flat.quality == Quality::P1080);
}

#[test]
fn nothing_known_still_has_words() {
    assert!(read(bare()).tags == ["No details"]);
    assert!(read(source("").about("\n \n")).tags == ["No details"]);
    assert!(read(bare().file("My_home.movie.mkv")).tags == ["My home movie"]);
    assert!(read(bare().file(&"word ".repeat(40))).tags[0].chars().count() <= 49);
    assert!(read(source("Play")).quality == Quality::Unknown && !read(source("Play")).is_heavy);
}

#[test]
fn not_a_recording() {
    for file in ["Cam.2018.1080p.WEB-DL.x264.mkv", "Cam.1080p.mkv", "Kestrel.Station.S01E03.The.Cam.1080p.WEB.mkv",
                  "Kestrel.Station.S01E03.TS.mkv", "Dust.Choir.2024.1080p.DTS.ts", "Dust.Choir.2024.1080p.DTS.m2ts",
                  "Camera.Hearts.Scripts.2024.mkv", "The.Screener.2019.720p.mkv", "3D.Dreams.2015.1080p.mkv", "Cam.Girl.2023.1080p.mkv",
                      "The.Ts.Diary.2021.1080p.mkv",
                  "Step.Up.3D.2010.1080p.BluRay.mkv", "Running.Man.S01E600.1080p.SBS.WEB-DL.mkv", "Dust.Choir.2019.1080p.SBS.WEB-DL.mkv",
                  "Dust.Choir.2018.2160p.UHD.BluRay.REMUX.HDR.HEVC.Auro-3D.DTS-HD.MA.5.1.mkv"] {
        assert!(!read(source("Cloud").file(file)).is_recording);
        assert!(!read(source("Cloud").file(file)).is_3d);
        assert!(!read(source("Cloud").about(file)).is_recording);
    }
}

#[test]
fn recording() {
    for file in ["Dust.Choir.2024.HDCAM.1080p.x264.mkv", "Dust.Choir.2024.1080p.HD-TS.x264.mkv", "Dust Choir 2024 TELESYNC",
                 "Dust.Choir.2024.DVDSCR.XviD.avi", "Dust.Choir.2024.TC.720p.mkv", "Dust.Choir.CAM.mkv",
                 "Kestrel.Station.S01E03.1080p.WEB.SCREENER.mkv"] { assert!(read(source("Cloud").file(file)).is_recording, "{file}") }
    for word in ["HDCAMRip", "HQCAMRip", "CAMV2", "HDCAMv3", "TSv2", "HDTSRip", "QCAM", "PDVDRip", "WEBSCREENER", "S-Print", "R5", "WORKPRINT"] {
        assert!(read(source("Cloud").file(&format!("Dust.Choir.2024.1080p.{word}.x264.mkv"))).is_recording, "{word}");
    }
}

/// The list says it first, and not how the copy claims to be made.
#[test]
fn what_is_wrong_with_it_comes_first() {
    let cam = read(source("Cloud").file("Dust.Choir.2024.1080p.HDCAM.WEB-DL.x264.mkv"));
    let early = read(source("Cloud").file("Dust.Choir.2024.DVDSCR.XviD.avi"));
    assert!(cam.tags == ["Filmed in a cinema", "H.264"] && cam.described == "Filmed in a cinema, 1080p H.264");
    assert!(early.tags[0] == "Early copy");
    assert!(read(source("Torrentio\nCam")).tags[0] == "Filmed in a cinema");
    assert!(read(source("Cloud").file("Dust.Choir.2012.1080p.3D.HSBS.x264.mkv")).tags[0] == "3D");
    for words in ["HC", "HARDSUB", "HARDCODED", "KORSUB"] {
        assert!(read(source("Cloud").file(&format!("Dust.Choir.2024.1080p.WEB-DL.{words}.x264.mkv"))).tags == ["WEB-DL", "H.264", "Burned-in subtitles"]);
    }
    assert!(!read(source("Cloud").file("Dust.Choir.2024.1080p.WEB-DL.x264.mkv")).has_burned_in_subtitles);
}

#[test]
fn which_cut_it_is() {
    for (file, name) in [("Dust.Choir.2002.EXTENDED.1080p.BluRay.mkv", Some("Extended")), ("Dust.Choir.1981.DC.1080p.mkv", Some("Director’s Cut")),
                  ("Dust.Choir.1982.Directors.Cut.1080p.mkv", Some("Director’s Cut")), ("Dust.Choir.1982.The.Final.Cut.2160p.mkv", Some("Final Cut")),
                  ("Dust.Choir.2002.Theatrical.1080p.mkv", Some("Theatrical")), ("Dust.Choir.2002.UNRATED.1080p.mkv", Some("Uncut")),
                  ("Dust.Choir.2002.Special.Edition.1080p.mkv", Some("Special Edition")), ("Dust.Choir.2021.IMAX.2160p.mkv", Some("IMAX")),
                  ("Dust.Choir.2021.Open.Matte.1080p.mkv", Some("Open Matte")), ("Dust.Choir.2021.IMAX.Enhanced.DSNP.2160p.mkv", None),
                  ("The.Extended.Family.2023.1080p.mkv", None), ("Kestrel.Station.S01E02.EXTENDED.1080p.mkv", None)] {
        let facts = read(source("Cloud").file(file));
        assert!(facts.edition.map(Edition::name) == name);
        if let Some(name) = name { assert!(facts.badges().last().unwrap().text == name) }
    }
}

#[test]
fn what_is_not_the_whole_film() {
    assert!(read(source("Cloud").file("Dust.Choir.2002.EXTENDED.1080p.CD1.mkv")).is_half
        && read(source("Cloud").about("Dust.Choir.2002.1080p.CD2.mkv\n8 GB")).is_half);
    for file in ["Harry.Potter.and.the.Deathly.Hallows.Part.1.2010.1080p.mkv", "Dune.Part.One.2021.1080p.mkv", "Dust.Choir.2002.1080p.Part1.mkv"] {
        assert!(!read(source("Cloud").file(file)).is_half, "{file}");
    }
    for ending in ["exe", "rar", "zip", "scr",
        "iso"] { assert!(read(source("Cloud").file(&format!("Dust.Choir.2024.2160p.{ending}"))).is_no_film, "{ending}"); }
    assert!(!read(source("Cloud").about("Dust.Choir.2024.SCR")).is_no_film && !read(source("Cloud").file("Dust.Choir.2024.2160p.mkv")).is_no_film);
    assert!(read(source("Cloud").file("sample-dust.choir.2024.2160p.mkv")).extra_word == Some("sample"));
    assert!(read(source("Cloud").file("Dust.Choir.2024.Trailer.2160p.mkv")).extra_word == Some("trailer"));
    assert!(read(source("Cloud").about("Dust Choir 2024 + trailer").file("Dust.Choir.2024.2160p.mkv")).extra_word.is_none());
}

/// A film from Hollywood, for someone who hears films in English.
#[test]
fn only_in_a_language_nobody_asked_for() {
    for file in ["Dust.Choir.2023.German.2160p.UHD.BluRay.REMUX.mkv", "Dust.Choir.2023.iTA.2160p.REMUX.mkv", "Dust.Choir.2023.Hindi.2160p.WEB-DL.mkv",
                  "Kestrel.Station.S02E01.iTA.1080p.WEB.mkv", "Dust.Choir.2023.TRUEFRENCH.1080p.mkv"] {
        assert!(read(source("Cloud").file(file)).is_foreign(&["en"]));
        assert!(!read(source("Cloud").file(file)).is_foreign(&[] as &[&str]));
    }
}

#[test]
fn nobody_knows_that_it_is_foreign() {
    for file in ["Dust.Choir.2023.2160p.WEB-DL.mkv", "Dust.Choir.2023.iTA-ENG.1080p.mkv", "Dust.Choir.2023.MULTi.VFF.1080p.mkv",
        "Dust.Choir.2023.German.DL.1080p.mkv",
                  "Dust.Choir.2023.1080p.WEB-DL.SUB.iTA.mkv", "Dust.Choir.2023.1080p.HC.Korean.Subs.mkv", "Dust.Choir.2023.VOSTFR.1080p.mkv",
                      "The.German.Doctor.2013.1080p.mkv",
                  "Kestrel.Station.S01E03.The.German.1080p.WEB.mkv", "Kestrel.Station.S02E01.iTA.ENG.1080p.mkv"] {
        assert!(!read(source("Cloud").file(file)).is_foreign(&["en"]));
    }
}

#[test]
fn a_flag_only_clears_a_suspicion() {
    assert!(read(source("Cloud").about("Dust.Choir.2023.German.1080p.mkv\n🇩🇪")).is_foreign(&["en"]));
    assert!(!read(source("Cloud").about("Dust.Choir.2023.German.1080p.mkv\n🇬🇧 / 🇩🇪")).is_foreign(&["en"]));
    assert!(!read(source("Cloud").about("Dust.Choir.2023.1080p.mkv\n🇩🇪")).is_foreign(&["en"]));
}

#[test]
fn what_the_viewer_can_follow() {
    assert!(SourceTaste::tongues(&["United States"] as &[&str], false, Some("it"), true) == ["en", "it"]);
    assert!(SourceTaste::tongues(&["France"] as &[&str], false, Some("en"), true) == ["en", "fr"]);
    assert!(SourceTaste::tongues(&[] as &[&str], false, Some("en"), true).is_empty());
    assert!(SourceTaste::tongues(&[] as &[&str], true, Some("en"), true) == ["ja"]);
    assert!(SourceTaste::tongues(&["Japan"] as &[&str], true, Some("en"), false) == ["en", "ja"]);
}

#[test]
fn recording_in_the_name() {
    assert!(read(source("Torrentio\nCAM").about("Dust Choir\n👤 900 💾 1.2 GB")).is_recording);
    assert!(read(source("Torrentio\nTS")).is_recording);
}

#[test]
fn three_d() {
    for file in ["Dust.Choir.2012.1080p.3D.HSBS.x264.mkv", "Dust Choir (2012) 1080p Half-SBS.mkv", "Dust.Choir.2012.BD3D.mkv",
                  "Dust.Choir.2009.1080p.SBS.BluRay.mkv", "Dust.Choir.2009.1080p.HOU.BluRay.mkv", "Dust.Choir.2009.HTAB.1080p.mkv",
                      "Dust.Choir.2009.1080p.Half-OU.mkv"] {
        assert!(read(bare().file(file)).is_3d);
    }
}

#[test]
fn words_inside_words_do_not_count() {
    for file in ["Dust.Choir.2024.DVDRip.mkv", "Dust.Choir.2024.HDRip.mkv", "Advent.2024.1080p.mkv", "DV.2019.1080p.mkv"] {
        assert!(read(source("Cloud").file(file)).picture == Picture::Plain, "{file}");
    }
    assert!(read(source("Cloud").file("Dust.Choir.2024.WEBDL.Atmosphere.Hevca.mkv")).tags == ["WEB-DL"]);
    assert!(read(source("Cloud").file("Dust.Choir.2024.Remuxed.Atmosphere.Hevca.mkv")).tags == ["Dust Choir 2024 Remuxed Atmosphere Hevca"]);
}

#[test]
fn sizes() {
    assert!(read(source("A").about("👤 1 💾 14.2 GB")).size == Some(gigabytes(14.2)));
    assert!(read(source("A").about("Size: 2.4GB")).size == Some(gigabytes(2.4)));
    assert!(read(source("A").about("📦 1,5 GiB")).size == Some(gigabytes(1.5)));
    assert!(read(source("A").about("1,400 MB")).size == Some(1400 << 20));
    assert!(read(source("A").about("DDP5.1 4 GB")).size == Some(gigabytes(4.0)));
    assert!(read(source("A").about("💾2.1 GB / 💾30.5 GB")).size == Some(gigabytes(2.1)));
    assert!(read(source("A").about("12 MB/s")).size.is_none());
    assert!(read(source("A").about("2.1 GB").size(700)).size == Some(700));
    assert!(read(source("A").about("2.1 GB").size(0)).size == Some(gigabytes(2.1)));
    assert!(read(source("A").about("99999999999999999999999 TB")).size.is_none());
}

#[test]
fn seeders() {
    assert!(read(source("A").about("👤 89 💾 14.2 GB")).seeders == Some(89));
    assert!(read(source("A").about("🌱 1,204")).seeders == Some(1204));
    assert!(read(source("A").about("Seeders: 7\nSize: 2 GB")).seeders == Some(7));
    assert!(read(source("A").about("7 seeders, 3 leechers")).seeders == Some(7));
    assert!(read(source("A").about("👤 💾 14.2 GB")).seeders.is_none());
    assert!(read(source("A").about("Bad.Seeds.2019.mkv")).seeders.is_none());
}

#[test]
fn heavy_without_a_decoder() {
    assert!(!read(source("1080p AV1")).is_heavy);
    assert!(read_on(source("1080p AV1"), &plain()).is_heavy);
    assert!(read(source("1080p").file("Show.S01E01.1080p.Hi10P.mkv")).is_heavy);
    assert!(read(source("1080p").file("Show.S01E01.1080p.x264.10bit.mkv")).is_heavy);
    let able = Screen { decodes_deep_h264: true, ..best() };
    let deep = read_on(source("1080p").file("Show.S01E01.1080p.Hi10P.mkv"), &able);
    assert!(!deep.is_heavy && deep.uses_apple_player);
    assert!(read(source("1080p VP9")).is_heavy);
    for name in ["2160p.H.266.VVC", "2160p.x266", "2160p.VP09"] { assert!(read(source("4K").file(&format!("Film.2022.{name}.mkv"))).is_heavy); }
    assert!(read_on(source("4K").file("Film.2023.2160p.AV01.10bit.mkv"), &plain()).is_heavy);
    assert!(!read(source("1080p HEVC 10bit")).is_heavy);
    assert!(!read_on(source("1080p 10bit"), &plain()).is_heavy);
}

#[test]
fn which_player() {
    assert!(read(source("4K DV HEVC").file("A.2020.2160p.DV.HEVC.mkv")).uses_apple_player);
    assert!(read(source("4K HDR")).uses_apple_player);
    assert!(!read_on(source("4K HDR"), &plain()).uses_apple_player);
    assert!(read(source("1080p HEVC Atmos")).uses_apple_player);
    assert!(read(source("1080p HEVC")).uses_apple_player);
    assert!(read(source("4K HDR").file("A.2020.2160p.HDR.ts")).uses_apple_player);
    assert!(!read(source("4K HDR").file("A.2020.2160p.HDR.webm")).uses_apple_player);
    assert!(SourceFacts::new(&source("4K HDR").file("A.2020.2160p.HDR.webm"), &best(), PlayerPick::Apple).uses_apple_player);
    assert!(SourceFacts::new(&source("1080p").file("Show.S01E01.1080p.Hi10P.mkv"), &best(), PlayerPick::Apple).uses_apple_player);
    assert!(!read(source("4K HDR").kind(SourceKind::Page)).uses_apple_player);
    assert!(!SourceFacts::new(&source("4K HDR"), &best(), PlayerPick::Mpv).uses_apple_player);
}

#[test]
fn not_ready() {
    assert!(read(source("[RD download] Torrentio\n4k")).is_not_ready);
    assert!(read(source("[RD⬇️] Comet 2160p")).is_not_ready);
    assert!(read(source("🔥4K UHD").about("❌ Not Ready (RD) 🔍Torrentio")).is_not_ready);
    assert!(!read(source("[RD+] Torrentio\n4k")).is_not_ready);
    assert!(!read(source("Direct Download 1080p")).is_not_ready);
    assert!(!read(source("Cloud").file("Not.Ready.2019.1080p.mkv")).is_not_ready);
}

// What the player found

#[test]
fn reads_what_the_player_found() {
    AppLanguage::set("en");
    let rows = |video: &str, range: &str| [("Video", video), ("Range", range), ("Decoding", "Hardware")].map(|(name, value)| InfoRow::new(name.into(), value));
    let sound = |codec: &str, channels: i64| TrackSound { codec: codec.into(), channels, ..TrackSound::default() };
    let sounds = [sound("A_AAC", 2), sound("A_FLAC", 6), TrackSound { is_separate: true, ..sound("truehd", 8) }];
    let flac = SoundFormat { codec: Some(Codec::Flac), speakers: 6, ..SoundFormat::default() };
    assert_eq!(OpenedFile::found(&rows("HEVC 1920×1080", "HDR10"), &sounds), Some(opened_file(1920, 1080, "HDR10", "HEVC", Some(flac))));
    assert_eq!(OpenedFile::found(&rows("H264 1280×720", "SDR"), &[]).unwrap().sound, None);
    assert_eq!(OpenedFile::found(&rows("Not started", "Not started"), &[]), None);
    assert_eq!(OpenedFile::found(&[], &sounds), None);
}
