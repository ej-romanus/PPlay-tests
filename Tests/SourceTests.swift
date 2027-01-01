import Foundation
import Testing
@testable import PPlay

private let best = Screen()
private let plain = Screen(hdr: false, dolbyVision: false, decodesAV1: false)

private func source(_ name: String?, _ description: String? = nil, file: String? = nil, size: Int64? = nil, kind: Source.Kind = .link,
                    id: String = "a") -> Source {
    Source(id: id, kind: kind, name: name, description: description, file: file, size: size)
}

private func read(_ name: String?, _ description: String? = nil, file: String? = nil, size: Int64? = nil, kind: Source.Kind = .link,
                  on screen: Screen = best) -> SourceFacts {
    SourceFacts(source(name, description, file: file, size: size, kind: kind), on: screen, pick: .automatic)
}

private func gigabytes(_ count: Double) -> Int64 { Int64(count * Double(1 << 30)) }

struct OpenedFileTests {
    private func rows(_ video: String, _ range: String = "SDR", decoding: String = "Hardware") -> [PlaybackInfo.Row] {
        [.init(name: "Video", value: video), .init(name: "Range", value: range), .init(name: "Decoding", value: decoding)]
    }

    @Test func readsWhatThePlayerFound() {
        let sounds = [TrackSound(codec: "A_AAC", channels: 2), TrackSound(codec: "A_FLAC", channels: 6), TrackSound(codec: "truehd", channels: 8, isSeparate: true)]
        #expect(OpenedFile(rows("HEVC 1920×1080", "HDR10"), sounds: sounds)
            == OpenedFile(width: 1920, height: 1080, range: "HDR10", codec: "HEVC", sound: SoundFormat(codec: .flac, speakers: 6)))
        #expect(OpenedFile(rows("H264 1280×720"), sounds: [])?.sound == nil)
        // What was stored again for Apple's player isn't what the file holds.
        #expect(OpenedFile(rows("HEVC 1920×1080", decoding: "Software, then stored again for Apple’s player"), sounds: [])?.codec == "")
        #expect(OpenedFile(rows("Not started", "Not started"), sounds: []) == nil)
        #expect(OpenedFile([], sounds: sounds) == nil)
    }

    @Test func soundIsKeptUnderItsName() throws {
        let kept = try JSONEncoder().encode(SoundFormat(codec: .flac, speakers: 2))
        #expect(String(decoding: kept, as: UTF8.self).contains(#""codec":"flac""#))
        for codec in SoundFormat.Codec.allCases {
            #expect(try JSONDecoder().decode(SoundFormat.self, from: JSONEncoder().encode(SoundFormat(codec: codec))).codec == codec)
        }
    }

    @Test func keepsTheNewestOnTheDevice() throws {
        let name = "PPlayTests." + UUID().uuidString, store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        let file = OpenedFile(width: 1920, height: 1080, range: "SDR", codec: "HEVC", sound: SoundFormat(codec: .flac, height: .atmos, speakers: 2))
        let one = Source(id: "a", kind: .link, file: "[Group] Dust Choir - 05.mkv", size: 900)
        OpenedFile.keep(file, for: OpenedFile.key(of: one), at: Date(timeIntervalSince1970: 1), in: store)
        #expect(OpenedFile.known(in: store)[one] == file)
        // The add-on says something else about the same file the next day.
        var later = one
        (later.id, later.description) = ("b", "👤 12")
        #expect(OpenedFile.known(in: store)[later] == file)
        // "05.mkv" could be anyone's.
        #expect(OpenedFile.key(of: Source(id: "a", kind: .link, file: "05.mkv")) != OpenedFile.key(of: Source(id: "b", kind: .link, file: "05.mkv")))
        for number in 0..<OpenedFile.most { OpenedFile.keep(file, for: "\(number)", at: Date(timeIntervalSince1970: Double(number + 2)), in: store) }
        #expect(OpenedFile.known(in: store)[one] == nil)
    }
}

struct SourceFactsTests {
    struct Sample: CustomTestStringConvertible {
        var name: String?, description: String?, file: String?
        var summary: String, tags: [String]
        var sound: String? = nil
        var testDescription: String { file ?? description ?? name ?? "" }
    }

    static let samples: [Sample] = [
        Sample(name: "Torrentio\n4k DV", description: "Kestrel.Station.S01.2160p.WEB-DL\nKestrel.Station.S01E02.2160p.WEB-DL.DDP5.1.Atmos.DV.HEVC-GRP.mkv\n👤 89 💾 14.2 GB ⚙️ TorrentGalaxy\n🇬🇧 / 🇮🇹",
               summary: "4K Dolby Vision", tags: ["WEB-DL", "Dolby Vision"], sound: "Dolby Digital Plus with Atmos, 5.1"),
        Sample(name: "[RD+] Torrentio\n4k HDR10+", description: "Dust.Choir.2024.UHD.BluRay.2160p.DTS-HD.MA.7.1.HDR10+.x265-GRP.mkv\n👤 12 💾 58.1 GB ⚙️ 1337x",
               summary: "4K HDR10+", tags: ["Blu-ray", "HDR10+"], sound: "DTS-HD MA, 7.1"),
        Sample(name: "[RD+] Comet 2160p", description: "📄 Dial.Tone.2023.2160p.HDR10.HEVC.DDP5.1\n📹 hevc • HDR10 • 10bit | 🔊 Dolby Digital Plus • 5.1\n⭐ WEB-DL\n👤 41 💾 9.8 GB 🔎 Comet|Zilean",
               summary: "4K HDR10", tags: ["WEB-DL", "HDR10"], sound: "Dolby Digital Plus, 5.1"),
        Sample(name: "[TORRENT🧲] Comet 1080p", description: "Moth Season 2021 1080p BluRay x264 AAC5 1\nSeeders: 7\nSize: 2.1 GB\nSource: Comet|YTS",
               summary: "1080p H.264", tags: ["Blu-ray", "H.264"], sound: "AAC, 5.1"),
        Sample(name: "MediaFusion RD ⚡️ 1080p", description: "📂 Velocity.Sundays.S02E05.1080p.AMZN.WEB-DL.DDP5.1.H.264-NTb.mkv\n💾 3.1 GB 👤 210\n🌐 English\n🔗 TorrentGalaxy",
               summary: "1080p H.264", tags: ["WEB-DL", "H.264"], sound: "Dolby Digital Plus, 5.1"),
        Sample(name: "[TB⚡] AIOStreams 2160p", description: "🎥 BluRay REMUX 🎞️ HEVC 🏷️ GRP\n📺 HDR10 | DV 🎧 Atmos | TrueHD 🔊 7.1\n📦 71.3 GB 👥 5 🔍 Knaben\n🌎 English | French",
               summary: "4K Dolby Vision", tags: ["Remux", "Dolby Vision"], sound: "Dolby TrueHD with Atmos, 7.1"),
        Sample(name: "🚀 FHD", description: "🎬 Half Past Never (2020)\n🎥 WEB-DL 🎞️ AV1 ⏱️ 1h:42m\n🎧 AAC 🔊 2.0\n📦 1.9 GB 📊 2.4 Mbps",
               summary: "1080p AV1", tags: ["WEB-DL", "AV1"], sound: "AAC, stereo"),
        Sample(name: "💿 HD", description: "🎬 Half Past Never\n📦 900 MB", summary: "720p", tags: ["💿 HD"]),
        Sample(name: "Archive Direct", description: "720p, H.264", summary: "720p H.264", tags: ["H.264"]),
        Sample(name: "Night Owl", file: "north_of_nothing_1975_576p_xvid_stereo.avi", summary: "576p XviD", tags: ["XviD"], sound: "stereo"),
        Sample(name: "Torrentio\nDVDRip", description: "Under Glass (1998) DVDRip XviD\n👤 3 💾 699.9 MB ⚙️ Rutor", summary: "480p XviD", tags: ["DVD", "XviD"]),
        Sample(name: "Torrentio\nHDRip", description: "Under.Glass.2019.HDRip.XviD.AC3-EVO\n👤 3 💾 1.37 GB", summary: "480p XviD", tags: ["Re-encode", "XviD"], sound: "Dolby Digital"),
        // Four more speakers overhead, and a codec that starts with the same letter.
        Sample(name: "Cloud", file: "Dust.Choir.2024.2160p.UHD.BluRay.DTS-X.7.1.HDR10.x265.mkv", summary: "4K HDR10", tags: ["Blu-ray", "HDR10"], sound: "DTS:X, 7.1"),
        Sample(name: "Cloud", description: "Dust Choir 2024 1080p BluRay DTS:X 7.1 x264", summary: "1080p H.264", tags: ["Blu-ray", "H.264"], sound: "DTS:X, 7.1"),
        Sample(name: "Cloud", file: "Dust.Choir.2024.1080p.BluRay.DTS.x.264.mkv", summary: "1080p H.264", tags: ["Blu-ray", "H.264"], sound: "DTS"),
        // A year, and a film called after one.
        Sample(name: "Cloud", file: "2160.1440.2009.mkv", summary: "2160 1440 2009", tags: ["2160 1440 2009"]),
        Sample(name: "Cloud", file: "2067.2020.1080p.BluRay.x265.mkv", summary: "1080p HEVC", tags: ["Blu-ray", "HEVC"]),
        // A restored film.
        Sample(name: "Torrentio\n1080p", file: "The.Glass.Regent.1979.4K.Remastered.1080p.BluRay.x264.DTS.mkv", summary: "1080p H.264", tags: ["Blu-ray", "H.264"], sound: "DTS"),
        Sample(name: "Cloud", file: "The.Glass.Regent.1979.UHD.BluRay.1080p.DDP.5.1.x264.mkv", summary: "1080p H.264", tags: ["Blu-ray", "H.264"], sound: "Dolby Digital Plus, 5.1"),
        // A wide picture with fewer lines, and frames per second.
        Sample(name: "Cloud", file: "Dust Choir (2024) 3840x1600 HLG 10-bit H.265.mp4", summary: "4K HDR", tags: ["HDR"]),
        Sample(name: "Cloud", description: "Picture 1920 × 1080, sound 5.1", summary: "1080p", tags: [], sound: "5.1"),
        Sample(name: "Cloud", file: "Velocity.Sundays.1x05.1080p60.VP9.webm", summary: "1080p VP9", tags: ["VP9"]),
        Sample(name: "Cloud", file: "Kestrel.Station.S01E04.1440p.WEB.HDR.10bit.HEVC.mkv", summary: "1440p HDR", tags: ["WEB-DL", "HDR"]),
        // 8K, also when the add-on's own label stops at 4K, and what was made from 8K.
        Sample(name: "Torrentio\n4k HDR", description: "Dust.Choir.2024.8K.AI.Upscale.HDR.10bit.x265-GRP\n👤 14 💾 92.1 GB ⚙️ 1337x",
               summary: "8K upscale HDR", tags: ["Upscaled", "HDR"]),
        Sample(name: "[RD+] Comet 2160p", description: "📄 Dust.Choir.2024.8K.Upscaled.DV.HEVC.DDP5.1", file: "Dust.Choir.2024.8K.Upscaled.DV.HEVC.DDP5.1.mkv",
               summary: "8K upscale Dolby Vision", tags: ["Upscaled", "Dolby Vision"], sound: "Dolby Digital Plus, 5.1"),
        Sample(name: "Torrentio\n4k", file: "Dust.Choir.2024.4320p.WEB.AV1.mkv", summary: "8K AV1", tags: ["WEB-DL", "AV1"]),
        Sample(name: "Torrentio\n4k", description: "Dust Choir (2024) 4320p HEVC\n👤 14", summary: "8K HEVC", tags: ["HEVC"]),
        Sample(name: "Cloud", file: "Dust.Choir.2024.2160p.Upscaled.8K.HEVC.mkv", summary: "8K upscale HEVC", tags: ["Upscaled", "HEVC"]),
        Sample(name: "Cloud", file: "Dust.Choir.2024.8K.upscaled.from.4K.HEVC.mkv", summary: "8K upscale HEVC", tags: ["Upscaled", "HEVC"]),
        Sample(name: "Cloud", file: "Dust Choir 2024 7680x4320 HEVC.mp4", summary: "8K HEVC", tags: ["HEVC"]),
        Sample(name: "Cloud", file: "Dust.Choir.1984.8K.Scan.2160p.HEVC.mkv", summary: "4K HEVC", tags: ["HEVC"]),
        Sample(name: "Cloud", file: "Dust.Choir.1984.2160p.8K.HEVC.mkv", summary: "4K HEVC", tags: ["HEVC"]),
        Sample(name: "Cloud", file: "Dust.Choir.1984.1080p.AI.Enhanced.4K.x265.mkv", summary: "4K upscale HEVC", tags: ["Upscaled", "HEVC"]),
        Sample(name: "Cloud", file: "Dust.Choir.1984.2160p.Not.Upscaled.HEVC.mkv", summary: "4K HEVC", tags: ["HEVC"]),
        // Said to be made plain.
        Sample(name: "Cloud", file: "Dust.Choir.2024.2160p.WEB-DL.SDR.HEVC.EAC3.5.1.mkv", summary: "4K HEVC", tags: ["WEB-DL", "HEVC"], sound: "Dolby Digital Plus, 5.1"),
        Sample(name: "Cloud", file: "Dust.Choir.2024.2160p.DoVi.HDR10Plus.DDPA5.1.mkv", summary: "4K Dolby Vision", tags: ["Dolby Vision"], sound: "Dolby Digital Plus with Atmos, 5.1"),
        Sample(name: "Cloud", file: "Dust.Choir.2024.2160p.Dolby.Vision.TrueHD.7.1.Atmos.mkv", summary: "4K Dolby Vision", tags: ["Dolby Vision"], sound: "Dolby TrueHD with Atmos, 7.1"),
        Sample(name: "WatchHub", description: "Night Owl\nSubscription", summary: "WatchHub", tags: ["WatchHub"]),
        // None of these numbers is about speakers.
        Sample(name: "Cloud 1080p", description: "⭐ 7.1/10 IMDb 7.1\n5.1 GB", summary: "1080p", tags: ["Cloud 1080p"]),
        Sample(name: "Cloud", file: "فيلم.2021.1080p.x264.mkv", summary: "1080p H.264", tags: ["H.264"]),
        // Between the number and the first word that is surely about the copy.
        Sample(name: "Cloud", file: "Kestrel.Station.S02E08.DV.2160p.WEB.H265-GRP.mkv", summary: "4K Dolby Vision", tags: ["WEB-DL", "Dolby Vision"]),
        Sample(name: "Cloud", file: "Kestrel.Station.S02E08.DV.HDR.2160p.mkv", summary: "4K Dolby Vision", tags: ["Dolby Vision"]),
        Sample(name: "Cloud", file: "Kestrel.Station.S01E01.H265.HDR.DV.UHD.mkv", summary: "4K Dolby Vision", tags: ["Dolby Vision"]),
        Sample(name: "Cloud", file: "[Group] Dust Choir - S01E01 [BD 1080p].mkv", summary: "1080p", tags: ["Blu-ray"]),
        Sample(name: "Cloud", file: "[Group] Dust Choir S04E01 [AV1][OPUS].mkv", summary: "AV1", tags: ["AV1"], sound: "Opus"),
        // Spelled as few do.
        Sample(name: "Cloud", file: "Dust.Choir.2014.WEBMux.1080p.iTA.ENG.mkv", summary: "1080p", tags: ["WEB-DL"]),
        Sample(name: "Cloud", file: "Dust.Choir.2014.DLMux.1080p.mkv", summary: "1080p", tags: ["WEB-DL"]),
        Sample(name: "Cloud", file: "Dust.Choir.2014.HD-Rip.720p.mkv", summary: "720p", tags: ["Re-encode"]),
        Sample(name: "Cloud", file: "Dust.Choir.2014.br-rip.720p.mkv", summary: "720p", tags: ["Re-encode"]),
        Sample(name: "Cloud", file: "Dust.Choir.2014.UHDRip.2160p.mkv", summary: "4K", tags: ["Blu-ray"]),
        Sample(name: "Cloud", file: "Dust.Choir.2006.HDDVD.1080p.mkv", summary: "1080p", tags: ["Blu-ray"]),
        Sample(name: "Cloud", file: "Dust.Choir.2006.1080p.Remux.VC-1.mkv", summary: "1080p VC-1", tags: ["Remux", "VC-1"]),
        Sample(name: "Cloud", file: "Dust.Choir.2006.m1080p.x264.mkv", summary: "1080p H.264", tags: ["H.264"]),
        Sample(name: "Cloud", file: "Dust.Choir.2023.BLURAY.1080p.AVC.DTS-HD.MA.5.1-GRP.m2ts", summary: "1080p H.264", tags: ["Full disc", "H.264"], sound: "DTS-HD MA, 5.1"),
        // What television and these codecs had before there was more.
        Sample(name: "Cloud", file: "Kestrel.Station.S01E02.HDTV.x264.mkv", summary: "480p H.264", tags: ["TV", "H.264"]),
        Sample(name: "Cloud", file: "Kestrel.Station.S01E02.XviD.MP3.avi", summary: "480p XviD", tags: ["XviD"], sound: "MP3"),
    ]

    @Test(arguments: samples) func whatItIs(sample: Sample) {
        let facts = read(sample.name, sample.description, file: sample.file)
        #expect(facts.summary == sample.summary)
        #expect(facts.tags == sample.tags)
        #expect(facts.sound?.words == sample.sound)
        #expect(!facts.isRecording && !facts.is3D && !facts.isNotReady)
    }

    /// From untouched to squeezed twice.
    @Test(arguments: [
        ("Dust.Choir.2024.COMPLETE.UHD.BLURAY-GRP", .disc), ("Dust Choir 2024 2160p BDMV", .disc), ("Dust.Choir.2024.1080p.BD50.AVC.DTS-HD.MA.5.1", .disc),
        ("Dust.Choir.2024.2160p.UHD.BluRay.REMUX.HEVC.mkv", .remux), ("Dust.Choir.2024.BDRemux.1080p.mkv", .remux), ("Dust Choir 2024 BD-Remux 1080p.mkv", .remux),
        ("Dust.Choir.2024.UHDRemux.mkv", .remux), ("Dust.Choir.1998.DVD.Remux.mkv", .remux),
        ("Dust.Choir.2024.1080p.Blu-Ray.x264.mkv", .encode), ("Dust.Choir.2024.1080p.BDRip.x265.mkv", .encode), ("[Group] Dust Choir - 01 (BD 1080p HEVC).mkv", .encode),
        ("Dust.Choir.1998.DVDRip.XviD.avi", .dvd),
        ("Dust.Choir.2024.2160p.WEB-DL.HEVC.mkv", .web), ("Dust.Choir.2024.1080p.WEBDL.mkv", .web), ("Kestrel.Station.S01E02.1080p.WEB.h264-GRP.mkv", .web),
        ("Kestrel.Station.S01E02.1080p.AMZN.WEB.DL.mkv", .web),
        ("Dust.Choir.2024.1080p.WEBRip.x265.mkv", .webRip), ("Dust.Choir.2024.1080p.WEB-Rip.x265.mkv", .webRip),
        ("Kestrel.Station.S01E02.720p.HDTV.x264.mkv", .tv), ("Kestrel.Station.S01E02.PDTV.XviD.avi", .tv),
        ("Dust.Choir.2024.720p.BRRip.x264.mkv", .copyOfCopy), ("Dust.Choir.2024.HDRip.XviD.avi", .copyOfCopy), ("Dust.Choir.2024.WEB-DLRip.avi", .copyOfCopy),
        ("Dust.Choir.2024.1080p.mkv", nil), ("The.Web.2024.1080p.mkv", nil), ("Web.of.Glass.2024.1080p.mkv", nil),
    ] as [(String, SourceFacts.Making?)])
    func howItWasMade(file: String, making: SourceFacts.Making?) {
        #expect(read("Cloud", file: file).making == making)
        #expect(read("Cloud", file).making == making)
    }

    @Test func theFileSaysHowItWasMadeBeforeTheAddonDoes() {
        #expect(read("Cloud BluRay", "WEBRip", file: "Dust.Choir.2024.1080p.WEB-DL.mkv").making == .web)
        #expect(read("Cloud BluRay REMUX", file: "Dust.Choir.2024.1080p.mkv").making == .remux)
        // The torrent's name, and one of its files.
        #expect(read("Torrentio", "Kestrel.Station.S01.BluRay.REMUX\nKestrel.Station.S01E02.BluRay.mkv").making == .remux)
    }

    /// From nothing lost to the most.
    @Test(arguments: [
        ("LPCM.2.0", "PCM, stereo"), ("FLAC.2.0", "FLAC, stereo"), ("TrueHD.7.1", "Dolby TrueHD, 7.1"), ("DTS-HD.MA.5.1", "DTS-HD MA, 5.1"),
        ("DTS-HDMA.7.1", "DTS-HD MA, 7.1"), ("DTSHD.MA.5.1", "DTS-HD MA, 5.1"), ("DTS-HD.5.1", "DTS-HD MA, 5.1"), ("DTS-X.7.1", "DTS:X, 7.1"),
        ("DTS-HD.HRA.5.1", "DTS-HD HRA, 5.1"), ("DTS-HD.HR.5.1", "DTS-HD HRA, 5.1"), ("DTS.5.1", "DTS, 5.1"), ("DTS-ES.6.1", "DTS"), ("DTS5.1", "DTS, 5.1"),
        ("DDP5.1", "Dolby Digital Plus, 5.1"), ("DD+5.1", "Dolby Digital Plus, 5.1"), ("E-AC-3.5.1", "Dolby Digital Plus, 5.1"), ("EAC3", "Dolby Digital Plus"),
        ("DDP51", "Dolby Digital Plus"), ("DD5.1", "Dolby Digital, 5.1"), ("AC3", "Dolby Digital"), ("AC-3", "Dolby Digital"), ("AAC2.0", "AAC, stereo"),
        ("Opus.5.1", "Opus, 5.1"), ("MP3", "MP3"), ("TrueHD.Atmos.7.1.DDP5.1", "Dolby TrueHD with Atmos, 7.1"),
        ("DTS", "DTS"), ("DTS.X7.1", "DTS:X, 7.1"), ("DTS:X.7.1", "DTS:X, 7.1"),
    ]) func whatIsHeard(words: String, sound: String) {
        #expect(read("Cloud", file: "Dust.Choir.2024.1080p.\(words).x264.mkv").sound?.words == sound)
    }

    /// The x of "x264" isn't the one of DTS:X.
    @Test(arguments: ["DTS.x264", "DTS.x265", "DTS x266", "DTS.x.264"]) func ordinaryDTS(words: String) {
        #expect(read("Cloud", file: "Dust.Choir.1995.1080p.BluRay.\(words)-GRP.mkv").sound?.words == "DTS")
    }

    @Test func soundInWholeWords() {
        #expect(read("Cloud", "🎧 Dolby Digital Plus | Dolby Digital").sound?.words == "Dolby Digital Plus")
        #expect(read("Cloud", "Dolby Digital 5.1").sound?.words == "Dolby Digital, 5.1")
        #expect(read("Cloud", "Dolby Vision").sound == nil)
        #expect(read("Cloud", file: "Opus.of.Glass.1995.1080p.mkv").sound == nil)
        // Discs have height in TrueHD, and streaming services in Dolby Digital Plus.
        #expect(read("Cloud", file: "Dust.Choir.2024.2160p.REMUX.Atmos.mkv").sound?.words == "Dolby TrueHD with Atmos")
        #expect(read("Cloud", file: "Dust.Choir.2024.2160p.WEB-DL.Atmos.mkv").sound?.words == "Dolby Digital Plus with Atmos")
        #expect(read("Cloud 1080p Atmos").sound?.words == "Dolby Atmos")
    }

    @Test func badges() {
        func badges(_ file: String) -> [FormatBadge] { read("Cloud", file: "Dust.Choir.2024.\(file).mkv").badges }
        let disc = badges("2160p.UHD.BluRay.REMUX.DV.HEVC.TrueHD.7.1.Atmos")
        #expect(disc.map(\.shape) == [.mark("mark-bluray"), .mark("mark-dolby"), .mark("mark-dolby")])
        #expect(disc.map(\.text) == ["Lossless", "Vision", "Lossless Atmos 7.1"])
        #expect(disc.map(\.words) == ["Lossless, Blu-ray remux", "Dolby Vision", "Dolby TrueHD with Atmos, 7.1, lossless"])
        #expect(badges("2160p.WEB-DL.HDR10+.FLAC.2.0").map(\.shape) == [.plain, .line, .plain])
        #expect(badges("1080p.BluRay.x265.DTS-HD.MA.5.1").map(\.text) == ["Encode", "HEVC", "Lossless 5.1"])
        #expect(badges("2160p.HDR.DTS-X").map(\.shape) == [.line, .mark("mark-dtsx")])
        #expect(badges("576p.DVD.Remux").map(\.shape) == [.mark("mark-dvd")])
        #expect(badges("2160p").map(\.shape) == [.plain])
        #expect(badges("1998.DVDRip.AC3").map(\.text) == ["Encode", "Digital"])
        // Only sound is known, and not of which kind.
        #expect(read("Cloud", "1080p, sound 5.1").badges.map(\.text) == ["5.1"])
    }

    @Test func fullNamesUnderThePointer() {
        func names(_ file: String) -> [String] { read("Cloud", file: "Dust.Choir.2024.\(file).mkv").badges.map(\.words) }
        #expect(names("1080p.BluRay.REMUX.AVC.DTS-HD.MA.5.1") == ["Lossless, Blu-ray remux", "H.264, AVC", "DTS-HD Master Audio, 5.1, lossless"])
        #expect(names("2160p.WEB-DL.HDR10+.DDP5.1.Atmos") == ["WEB-DL, as the service streams it", "HDR10+", "Dolby Digital Plus with Atmos, 5.1"])
        // Beside the badge, and never past the sides.
        func corner(_ badge: CGRect, outside: Bool = false) -> CGPoint {
            BadgeNamePlace.corner(of: CGSize(width: 100, height: 20), badge: badge, width: 300, standsOutside: outside)
        }
        #expect(corner(CGRect(x: 130, y: 60, width: 40, height: 16)) == CGPoint(x: 100, y: 34))
        #expect(corner(CGRect(x: 0, y: 10, width: 40, height: 16)) == CGPoint(x: 8, y: 32))
        #expect(corner(CGRect(x: 280, y: 10, width: 20, height: 16), outside: true) == CGPoint(x: 192, y: -16))
    }

    /// EJ's wish: "Lossless" where nothing is lost, and otherwise how it was compressed.
    @Test(arguments: [
        ("2160p.REMUX.HDR10.TrueHD.Atmos.7.1", ["Lossless", "HDR10", "Lossless Atmos 7.1"]), ("1080p.COMPLETE.BLURAY.LPCM.2.0", ["Lossless", "Lossless stereo"]),
        ("1080p.BluRay.x264.FLAC", ["Encode", "H.264", "Lossless sound"]), ("2160p.WEB-DL.HEVC.DDP5.1", ["WEB-DL", "HEVC", "Digital Plus 5.1"]),
        ("1080p.WEBRip.x265.AAC", ["WEBRip", "HEVC", "AAC"]), ("2160p.BluRay.HDR10.DTS-X.7.1", ["Encode", "HDR10", "Lossless 7.1"]),
        ("1080p.BluRay.x264.DTS.5.1", ["Encode", "H.264", "5.1"]),
    ]) func losslessOrHowItWasCompressed(file: String, badges: [String]) {
        #expect(read("Cloud", file: "Dust.Choir.2024.\(file).mkv").badges.map(\.text) == badges)
    }

    @Test func namesOfAnimeFiles() {
        func badges(_ file: String) -> [String] { read("Cloud", file: file).badges.map(\.words) }
        #expect(badges("[Coalgirls] Hunter x Hunter 131 (1920x1080 Blu-ray FLAC) [ABCD1234].mkv") == ["Blu-ray encode", "FLAC, lossless"])
        #expect(badges("[THORA] Dust Choir - 05 (BD1920x1080,x264-Hi10P,FLACx2).mkv") == ["Blu-ray encode", "H.264, AVC", "FLAC, lossless"])
        #expect(read("Cloud", file: "[THORA] Dust Choir - 05 (BD1920x1080,x264-Hi10P,FLACx2).mkv").quality == .p1080)
        #expect(badges("[Beatrice-Raws] Dust Choir 05 [BDRip 1920x1080 HEVC DTSx2].mkv") == ["Blu-ray encode", "HEVC, H.265", "DTS"])
        #expect(badges("[Group] Dust Choir [05][Hi10p_1080p][x264_2flac_ac3].mkv") == ["H.264, AVC", "FLAC, lossless"])
        let main10 = read("Cloud", file: "[Group] Dust Choir [05][Ma10p_1080p].mkv")
        #expect(main10.codec == .hevc && main10.bits == 10)
        #expect(read("Cloud", file: "[Group] Dust Choir - 05 [1080p][AVC-YUV420P10].mkv").bits == 10)
    }

    /// Some groups only work from discs, and others only from one streaming service. That is a guess, and says so.
    @Test func groupsThatDoOneThing() {
        let coalgirls = read("Cloud", file: "Coalgirls Hunter x Hunter 131")
        #expect(coalgirls.making == .encode && coalgirls.isLikelyMaking)
        #expect(coalgirls.badges.map(\.text) == ["Likely Blu-ray encode"])
        #expect(read("Cloud", file: "[SubsPlease] Dust Choir - 05 (1080p) [ABCD1234].mkv").badges.map(\.text) == ["Likely WEB-DL"])
        #expect(read("Cloud", "Dust.Choir.S01E05.1080p-VCB-Studio").making == .encode)
        // What it says itself counts more, and a title isn't a group.
        let dvd = read("Cloud", file: "[Coalgirls] Dust Choir 05 (704x480 DVD).mkv")
        #expect(dvd.making == .dvd && !dvd.isLikelyMaking)
        #expect(read("Cloud", file: "Thora.Rising.2024.1080p.mkv").making == nil)
        #expect(read("Cloud", file: "Dust.Choir.2024.1080p.mkv").making == nil)
    }

    @Test func whatSeaDexCallsTheFileCounts() {
        let bare = source("Cloud", file: "Hunter 131.mkv")
        let facts = SourceFacts(bare, on: best, pick: .automatic, listedAs: "[Group] Hunter - 131 (BD Remux 1080p AVC FLAC).mkv")
        #expect(facts.qualityName == "1080p" && facts.badges.map(\.text) == ["Lossless", "H.264", "Lossless sound"])
        // Its own name goes first.
        let named = SourceFacts(source("Cloud", file: "Hunter 131 720p x265.mkv"), on: best, pick: .automatic, listedAs: "[Group] Hunter - 131 (BD 1080p AVC).mkv")
        #expect(named.qualityName == "720p" && named.codec == .hevc && named.making == .encode)
    }

    /// Once it has played, the file itself says what is in it.
    @Test func whatTheOpenedFileSaysCounts() {
        let hevc = OpenedFile(width: 1920, height: 1080, range: "SDR", codec: "HEVC", sound: SoundFormat(codec: .flac, speakers: 2))
        let facts = SourceFacts(source("Cloud", file: "Coalgirls Hunter x Hunter 131"), on: best, pick: .automatic, opened: hevc)
        #expect(facts.qualityName == "1080p" && facts.codec == .hevc && facts.badges.map(\.text) == ["Likely Blu-ray encode", "HEVC", "Lossless stereo"])
        // A wrong promise is put right, and what only the name can know stays.
        let vision = OpenedFile(width: 3840, height: 1600, range: "HDR10", codec: "HEVC", sound: SoundFormat(codec: .trueHD, speakers: 8))
        let promised = SourceFacts(source("Cloud", file: "Dust.Choir.2024.1080p.BluRay.REMUX.HDR10+.TrueHD.Atmos.5.1.mkv"), on: best, pick: .automatic, opened: vision)
        #expect(promised.qualityName == "4K" && promised.picture == .hdr10Plus && promised.making == .remux)
        #expect(promised.sound == SoundFormat(codec: .trueHD, height: .atmos, speakers: 8))
        let flat = SourceFacts(source("Cloud", file: "Dust.Choir.2024.2160p.HDR.mkv"), on: best, pick: .automatic, opened: hevc)
        #expect(flat.picture == .plain && flat.quality == .p1080)
    }

    @Test func nothingKnownStillHasWords() {
        #expect(read(nil).tags == ["No details"])
        #expect(read("", "\n \n").tags == ["No details"])
        #expect(read(nil, file: "My_home.movie.mkv").tags == ["My home movie"])
        #expect(read(nil, file: String(repeating: "word ", count: 40)).tags[0].count <= 49)
        #expect(read("Play").quality == .unknown && !read("Play").isHeavy)
    }

    @Test(arguments: ["Cam.2018.1080p.WEB-DL.x264.mkv", "Cam.1080p.mkv", "Kestrel.Station.S01E03.The.Cam.1080p.WEB.mkv",
                      "Kestrel.Station.S01E03.TS.mkv", "Dust.Choir.2024.1080p.DTS.ts", "Dust.Choir.2024.1080p.DTS.m2ts",
                      "Camera.Hearts.Scripts.2024.mkv", "The.Screener.2019.720p.mkv", "3D.Dreams.2015.1080p.mkv", "Cam.Girl.2023.1080p.mkv", "The.Ts.Diary.2021.1080p.mkv",
                      "Step.Up.3D.2010.1080p.BluRay.mkv", "Running.Man.S01E600.1080p.SBS.WEB-DL.mkv", "Dust.Choir.2019.1080p.SBS.WEB-DL.mkv",
                      "Dust.Choir.2018.2160p.UHD.BluRay.REMUX.HDR.HEVC.Auro-3D.DTS-HD.MA.5.1.mkv"])
    func notARecording(file: String) {
        #expect(!read("Cloud", file: file).isRecording)
        #expect(!read("Cloud", file: file).is3D)
        #expect(!read("Cloud", file).isRecording)
    }

    @Test(arguments: ["Dust.Choir.2024.HDCAM.1080p.x264.mkv", "Dust.Choir.2024.1080p.HD-TS.x264.mkv", "Dust Choir 2024 TELESYNC",
                      "Dust.Choir.2024.DVDSCR.XviD.avi", "Dust.Choir.2024.TC.720p.mkv", "Dust.Choir.CAM.mkv",
                      "Kestrel.Station.S01E03.1080p.WEB.SCREENER.mkv"]
          + ["HDCAMRip", "HQCAMRip", "CAMV2", "HDCAMv3", "TSv2", "HDTSRip", "QCAM", "PDVDRip", "WEBSCREENER", "S-Print", "R5", "WORKPRINT"].map { "Dust.Choir.2024.1080p.\($0).x264.mkv" })
    func recording(file: String) { #expect(read("Cloud", file: file).isRecording) }

    /// The list says it first, and not how the copy claims to be made.
    @Test func whatIsWrongWithItComesFirst() {
        let cam = read("Cloud", file: "Dust.Choir.2024.1080p.HDCAM.WEB-DL.x264.mkv"), early = read("Cloud", file: "Dust.Choir.2024.DVDSCR.XviD.avi")
        #expect(cam.tags == ["Filmed in a cinema", "H.264"] && cam.described == "Filmed in a cinema, 1080p H.264")
        #expect(early.tags.first == "Early copy")
        #expect(read("Torrentio\nCam").tags.first == "Filmed in a cinema")
        #expect(read("Cloud", file: "Dust.Choir.2012.1080p.3D.HSBS.x264.mkv").tags.first == "3D")
        for words in ["HC", "HARDSUB", "HARDCODED", "KORSUB"] {
            #expect(read("Cloud", file: "Dust.Choir.2024.1080p.WEB-DL.\(words).x264.mkv").tags == ["WEB-DL", "H.264", "Burned-in subtitles"])
        }
        #expect(!read("Cloud", file: "Dust.Choir.2024.1080p.WEB-DL.x264.mkv").hasBurnedInSubtitles)
    }

    @Test(arguments: [("Dust.Choir.2002.EXTENDED.1080p.BluRay.mkv", "Extended"), ("Dust.Choir.1981.DC.1080p.mkv", "Director’s Cut"),
                      ("Dust.Choir.1982.Directors.Cut.1080p.mkv", "Director’s Cut"), ("Dust.Choir.1982.The.Final.Cut.2160p.mkv", "Final Cut"),
                      ("Dust.Choir.2002.Theatrical.1080p.mkv", "Theatrical"), ("Dust.Choir.2002.UNRATED.1080p.mkv", "Uncut"),
                      ("Dust.Choir.2002.Special.Edition.1080p.mkv", "Special Edition"), ("Dust.Choir.2021.IMAX.2160p.mkv", "IMAX"),
                      ("Dust.Choir.2021.Open.Matte.1080p.mkv", "Open Matte"), ("Dust.Choir.2021.IMAX.Enhanced.DSNP.2160p.mkv", nil),
                      ("The.Extended.Family.2023.1080p.mkv", nil), ("Kestrel.Station.S01E02.EXTENDED.1080p.mkv", nil)] as [(String, String?)])
    func whichCutItIs(file: String, name: String?) {
        let facts = read("Cloud", file: file)
        #expect(facts.edition?.name == name)
        if let name { #expect(facts.badges.last?.text == name) }
    }

    @Test func whatIsNotTheWholeFilm() {
        #expect(read("Cloud", file: "Dust.Choir.2002.EXTENDED.1080p.CD1.mkv").isHalf && read("Cloud", "Dust.Choir.2002.1080p.CD2.mkv\n8 GB").isHalf)
        for file in ["Harry.Potter.and.the.Deathly.Hallows.Part.1.2010.1080p.mkv", "Dune.Part.One.2021.1080p.mkv", "Dust.Choir.2002.1080p.Part1.mkv"] {
            #expect(!read("Cloud", file: file).isHalf, "\(file)")
        }
        for ending in ["exe", "rar", "zip", "scr", "iso"] { #expect(read("Cloud", file: "Dust.Choir.2024.2160p.\(ending)").isNoFilm, "\(ending)") }
        #expect(!read("Cloud", "Dust.Choir.2024.SCR").isNoFilm && !read("Cloud", file: "Dust.Choir.2024.2160p.mkv").isNoFilm)
        #expect(read("Cloud", file: "sample-dust.choir.2024.2160p.mkv").extraWord == "sample")
        #expect(read("Cloud", file: "Dust.Choir.2024.Trailer.2160p.mkv").extraWord == "trailer")
        #expect(read("Cloud", "Dust Choir 2024 + trailer", file: "Dust.Choir.2024.2160p.mkv").extraWord == nil)
    }

    /// A film from Hollywood, for someone who hears films in English.
    @Test(arguments: ["Dust.Choir.2023.German.2160p.UHD.BluRay.REMUX.mkv", "Dust.Choir.2023.iTA.2160p.REMUX.mkv", "Dust.Choir.2023.Hindi.2160p.WEB-DL.mkv",
                      "Kestrel.Station.S02E01.iTA.1080p.WEB.mkv", "Dust.Choir.2023.TRUEFRENCH.1080p.mkv"])
    func onlyInALanguageNobodyAskedFor(file: String) {
        #expect(read("Cloud", file: file).isForeign(to: ["en"]))
        #expect(!read("Cloud", file: file).isForeign(to: []))
    }

    @Test(arguments: ["Dust.Choir.2023.2160p.WEB-DL.mkv", "Dust.Choir.2023.iTA-ENG.1080p.mkv", "Dust.Choir.2023.MULTi.VFF.1080p.mkv", "Dust.Choir.2023.German.DL.1080p.mkv",
                      "Dust.Choir.2023.1080p.WEB-DL.SUB.iTA.mkv", "Dust.Choir.2023.1080p.HC.Korean.Subs.mkv", "Dust.Choir.2023.VOSTFR.1080p.mkv", "The.German.Doctor.2013.1080p.mkv",
                      "Kestrel.Station.S01E03.The.German.1080p.WEB.mkv", "Kestrel.Station.S02E01.iTA.ENG.1080p.mkv"])
    func nobodyKnowsThatItIsForeign(file: String) { #expect(!read("Cloud", file: file).isForeign(to: ["en"])) }

    @Test func aFlagOnlyClearsASuspicion() {
        #expect(read("Cloud", "Dust.Choir.2023.German.1080p.mkv\n🇩🇪").isForeign(to: ["en"]))
        #expect(!read("Cloud", "Dust.Choir.2023.German.1080p.mkv\n🇬🇧 / 🇩🇪").isForeign(to: ["en"]))
        #expect(!read("Cloud", "Dust.Choir.2023.1080p.mkv\n🇩🇪").isForeign(to: ["en"]))
    }

    @Test func whatTheViewerCanFollow() {
        #expect(SourceTaste.tongues(countries: ["United States"], isAnime: false, sound: "it", wantsJapaneseAnime: true) == ["en", "it"])
        #expect(SourceTaste.tongues(countries: ["France"], isAnime: false, sound: "en", wantsJapaneseAnime: true) == ["fr", "en"])
        #expect(SourceTaste.tongues(countries: [], isAnime: false, sound: "en", wantsJapaneseAnime: true).isEmpty)
        #expect(SourceTaste.tongues(countries: [], isAnime: true, sound: "en", wantsJapaneseAnime: true) == ["ja"])
        #expect(SourceTaste.tongues(countries: ["Japan"], isAnime: true, sound: "en", wantsJapaneseAnime: false) == ["ja", "en"])
    }

    @Test func recordingInTheName() {
        #expect(read("Torrentio\nCAM", "Dust Choir\n👤 900 💾 1.2 GB").isRecording)
        #expect(read("Torrentio\nTS").isRecording)
    }

    @Test(arguments: ["Dust.Choir.2012.1080p.3D.HSBS.x264.mkv", "Dust Choir (2012) 1080p Half-SBS.mkv", "Dust.Choir.2012.BD3D.mkv",
                      "Dust.Choir.2009.1080p.SBS.BluRay.mkv", "Dust.Choir.2009.1080p.HOU.BluRay.mkv", "Dust.Choir.2009.HTAB.1080p.mkv", "Dust.Choir.2009.1080p.Half-OU.mkv"])
    func threeD(file: String) { #expect(read(nil, file: file).is3D) }

    @Test func wordsInsideWordsDoNotCount() {
        for file in ["Dust.Choir.2024.DVDRip.mkv", "Dust.Choir.2024.HDRip.mkv", "Advent.2024.1080p.mkv", "DV.2019.1080p.mkv"] {
            #expect(read("Cloud", file: file).picture == .plain, "\(file)")
        }
        #expect(read("Cloud", file: "Dust.Choir.2024.WEBDL.Atmosphere.Hevca.mkv").tags == ["WEB-DL"])
        #expect(read("Cloud", file: "Dust.Choir.2024.Remuxed.Atmosphere.Hevca.mkv").tags == ["Dust Choir 2024 Remuxed Atmosphere Hevca"])
    }

    @Test func sizes() {
        #expect(read("A", "👤 1 💾 14.2 GB").size == gigabytes(14.2))
        #expect(read("A", "Size: 2.4GB").size == gigabytes(2.4))
        #expect(read("A", "📦 1,5 GiB").size == gigabytes(1.5))
        #expect(read("A", "1,400 MB").size == 1400 << 20)
        #expect(read("A", "DDP5.1 4 GB").size == gigabytes(4))
        #expect(read("A", "💾2.1 GB / 💾30.5 GB").size == gigabytes(2.1))
        #expect(read("A", "12 MB/s").size == nil)
        #expect(read("A", "2.1 GB", size: 700).size == 700)
        #expect(read("A", "2.1 GB", size: 0).size == gigabytes(2.1))
        #expect(read("A", "99999999999999999999999 TB").size == nil)
    }

    @Test func seeders() {
        #expect(read("A", "👤 89 💾 14.2 GB").seeders == 89)
        #expect(read("A", "🌱 1,204").seeders == 1204)
        #expect(read("A", "Seeders: 7\nSize: 2 GB").seeders == 7)
        #expect(read("A", "7 seeders, 3 leechers").seeders == 7)
        #expect(read("A", "👤 💾 14.2 GB").seeders == nil)
        #expect(read("A", "Bad.Seeds.2019.mkv").seeders == nil)
    }

    @Test func heavyWithoutADecoder() {
        #expect(!read("1080p AV1").isHeavy)
        #expect(read("1080p AV1", on: plain).isHeavy)
        #expect(read("1080p", file: "Show.S01E01.1080p.Hi10P.mkv").isHeavy)
        #expect(read("1080p", file: "Show.S01E01.1080p.x264.10bit.mkv").isHeavy)
        let able = Screen(decodesDeepH264: true), deep = read("1080p", file: "Show.S01E01.1080p.Hi10P.mkv", on: able)
        #expect(!deep.isHeavy && deep.usesApplePlayer)
        #expect(read("1080p VP9").isHeavy)
        for name in ["2160p.H.266.VVC", "2160p.x266", "2160p.VP09"] { #expect(read("4K", file: "Film.2022.\(name).mkv").isHeavy) }
        #expect(read("4K", file: "Film.2023.2160p.AV01.10bit.mkv", on: plain).isHeavy)
        #expect(!read("1080p HEVC 10bit").isHeavy)
        #expect(!read("1080p 10bit", on: plain).isHeavy)
    }

    @Test func whichPlayer() {
        #expect(read("4K DV HEVC", file: "A.2020.2160p.DV.HEVC.mkv").usesApplePlayer)
        #expect(read("4K HDR").usesApplePlayer)
        #expect(!read("4K HDR", on: plain).usesApplePlayer)
        #expect(read("1080p HEVC Atmos").usesApplePlayer)
        #expect(read("1080p HEVC").usesApplePlayer)
        #expect(read("4K HDR", file: "A.2020.2160p.HDR.ts").usesApplePlayer)
        #expect(!read("4K HDR", file: "A.2020.2160p.HDR.webm").usesApplePlayer)
        #expect(SourceFacts(source("4K HDR", file: "A.2020.2160p.HDR.webm"), on: best, pick: .apple).usesApplePlayer)
        #expect(SourceFacts(source("1080p", file: "Show.S01E01.1080p.Hi10P.mkv"), on: best, pick: .apple).usesApplePlayer)
        #expect(!read("4K HDR", kind: .page).usesApplePlayer)
        #expect(!SourceFacts(source("4K HDR"), on: best, pick: .mpv).usesApplePlayer)
    }

    @Test func notReady() {
        #expect(read("[RD download] Torrentio\n4k").isNotReady)
        #expect(read("[RD⬇️] Comet 2160p").isNotReady)
        #expect(read("🔥4K UHD", "❌ Not Ready (RD) 🔍Torrentio").isNotReady)
        #expect(!read("[RD+] Torrentio\n4k").isNotReady)
        #expect(!read("Direct Download 1080p").isNotReady)
        #expect(!read("Cloud", file: "Not.Ready.2019.1080p.mkv").isNotReady)
    }
}

struct SourceChooserTests {
    private let taste = SourceTaste(aim: .quality)

    private func sources(_ items: [Source], last: String? = nil, state: LoadState = .ready) -> Sources {
        Sources(video: "v", groups: [Sources.Group(id: "one", addon: "Home Cloud", state: state, items: items)], last: last)
    }

    private func order(_ items: [Source], for aim: SourceAim = .quality, last: String? = nil, on screen: Screen = best) -> [String] {
        SourceChooser.ranked(sources(items, last: last), on: screen, taste: SourceTaste(aim: aim, keepsLast: true)).map(\.id)
    }

    @Test func words() throws {
        let choice = try #require(SourceChooser.ranked(sources([source("4K DV", "14.2 GB")]), on: best, taste: taste).first)
        #expect(choice.summary == "4K Dolby Vision from Home Cloud")
        #expect(choice.short == "4K Dolby Vision, 14.2 GB")
        #expect(read("Cloud", file: "Dust.Choir.2024.2160p.WEB-DL.HDR10.mkv").described == "4K HDR10 WEB-DL")
        #expect(read("Cloud", file: "Dust.Choir.2024.2160p.REMUX.HDR10.mkv").described == "4K HDR10 lossless")
        #expect(read("Cloud", file: "Dust.Choir.2024.1080p.BluRay.x264.mkv").described == "1080p H.264 Blu-ray encode")
        #expect(read("Cloud", file: "Dust.Choir.2024.REMUX.mkv").described == "Lossless")
        #expect(read("Cloud", file: "Coalgirls Hunter x Hunter 131").described == "Likely Blu-ray encode")
        #expect(SourceChooser.ranked(sources([source("1080p HEVC")]), on: best, taste: taste).first?.short == "1080p HEVC")
    }

    @Test(arguments: [(640 << 20, "640 MB"), (1010 << 20, "1 GB"), (2 << 30, "2 GB"), (3 << 29, "1.5 GB"), (130 << 30, "130 GB"),
                      (5, "1 MB")] as [(Int64, String)])
    func sizeNames(size: Int64, name: String) {
        #expect(SourceChooser.ranked(sources([source("4K", size: size)]), on: best, taste: taste).first?.sizeName == name)
    }

    @Test func higherQualityFirst() {
        let items = [source("Play", id: "other"), source("480p", id: "sd"), source("1080p", id: "hd"), source("4K", id: "4k"), source("720p", id: "720")]
        #expect(order(items) == ["4k", "hd", "720", "sd", "other"])
    }

    @Test func eightKIsAPartOnlyWhenThereIsSome() {
        var shown = ShownSources()
        shown.take(SourceChooser.listed(sources([source("4K", id: "4k")]), on: best, taste: taste).all, isDone: false)
        #expect(shown.parts == [.all, .p4K, .p1080, .smaller])
        shown.take(SourceChooser.listed(sources([source("4K", id: "4k"), source("8K", id: "8k")]), on: best, taste: taste).all, isDone: true)
        #expect(shown.parts == [.all, .p8K, .p4K, .p1080, .smaller])
        #expect(shown.part(.p8K).map(\.id) == ["8k"] && shown.part(.p4K).map(\.id) == ["4k"])
        shown.take(SourceChooser.listed(sources([source("1440p", id: "1440"), source("Play", id: "unsaid")]), on: best, taste: taste).all, isDone: true)
        #expect(shown.parts == [.all, .p4K, .p1440, .p1080, .smaller])
        #expect(shown.part(.p1440).map(\.id) == ["1440"] && shown.part(.smaller).map(\.id) == ["unsaid"] && !shown.has(.p4K))
    }

    @Test func whatComesLateWaitsForTheViewer() {
        func listed(_ items: [Source]) -> [SourceChoice] { SourceChooser.listed(sources(items), on: best, taste: taste).all }
        let first = [source("1080p", id: "hd"), source("480p", id: "sd")], more = first + [source("4K", id: "4k"), source("Play", id: "unsaid")]
        var shown = ShownSources()
        shown.take(listed(first), isDone: false)
        #expect(shown.newAbove(listed(first)) == 0)
        shown.take(listed(more), isDone: true)
        #expect(shown.all.map(\.id) == ["hd", "sd", "4k", "unsaid"] && shown.newAbove(listed(more)) == 1)
        #expect(shown.newAbove(listed(more), besides: ["4k"]) == 0)
        shown.sort(like: listed(more))
        #expect(shown.all.map(\.id) == ["4k", "hd", "sd", "unsaid"] && shown.newAbove(listed(more)) == 0)
    }

    private func film(_ name: String, _ gigabytes: Double, from addon: String = "Home Cloud") -> SourceChoice {
        let source = source(addon, "👤 \(name.count)", file: name, size: PPlayTests.gigabytes(gigabytes), id: addon + name + "\(gigabytes)")
        return SourceChoice(source: source, facts: SourceFacts(source, on: best, pick: .automatic), addon: addon)
    }

    private func group(_ choices: [SourceChoice]) -> Sources {
        Sources(video: "v", groups: Set(choices.map(\.addon)).sorted().map { addon in
            Sources.Group(id: addon, addon: addon, state: .ready, items: choices.filter { $0.addon == addon }.map(\.source))
        }, last: nil)
    }

    @Test func oneFileFromThreeAddonsIsOneRow() throws {
        let a = "Dust.Choir.2024.2160p.REMUX.mkv", b = "Dust.Choir.2024.2160p.WEB-DL.mkv"
        let all = [film(a, 60, from: "A"), film(a, 60, from: "B"), film(a, 60, from: "C"), film(b, 14, from: "A"), film(a, 71, from: "B")]
        let list = SourceChooser.listed(group(all), on: best, taste: taste)
        #expect(list.all.map(\.addons) == [["B"], ["A", "B", "C"], ["A"]], "One with another size is another file")
        let row = list.all[1]
        #expect(row.holds(all[2].id) && !row.holds(all[3].id))
        // Used before from an add-on that doesn't lead the row.
        var again = group(all)
        again.last = all[2].id
        let kept = SourceChooser.listed(again, on: best, taste: SourceTaste(aim: .quality, keepsLast: true)).all
        #expect(kept.count == 3 && kept[0].id == all[2].id && kept[0].addons.sorted() == ["A", "B", "C"])
        var shown = ShownSources()
        shown.take(list.all, isDone: false)
        shown.take(kept, isDone: true)
        #expect(shown.all.count == 3 && shown.part(.all, .init(addon: "C")).count == 1)
    }

    @Test func aDeadFileIsntTriedAgainAndAgain() {
        let a = "Dust.Choir.2024.2160p.REMUX.mkv", b = "Dust.Choir.2024.2160p.WEB-DL.mkv", c = "Dust.Choir.2024.1080p.WEB-DL.mkv"
        func order(_ all: [SourceChoice], after dead: Int) -> [String] {
            var taste = taste, tried: Set<String> = []
            for choice in all.prefix(dead) {
                taste.givenUp.died(choice)
                tried.insert(choice.id)
            }
            return SourceChooser.ranked(group(all), on: best, taste: taste, without: tried).map(\.id)
        }
        let copies = [film(a, 60, from: "A"), film(a, 60, from: "B"), film(a, 60, from: "C")]
        #expect(order(copies + [film(b, 14)], after: 1).first == film(b, 14).id, "Another file of the same size of picture")
        #expect(order(copies + [film(c, 6)], after: 1).first == copies[1].id, "The same one in 4K from elsewhere, before 1080p")
        #expect(order(copies + [film(c, 6)], after: 2).first == film(c, 6).id)

        // The add-on is asked again and says another number of people, so its source has another id.
        var given = GivenUp()
        given.died(copies[0])
        var later = copies[0]
        later.source.id = "new"
        #expect(given.level(of: later) == 2 && given.level(of: copies[1]) == 1 && given.hasDied(later) && !given.hasDied(copies[1]))
        given.died(copies[1])
        #expect(given.dead == 1, "One file, however many have it")
        var left = GivenUp()
        left.wasLeft(copies[0])
        #expect(left.level(of: copies[1]) == 2 && left.dead == 0 && left.level(of: film(b, 14)) == 0)
    }

    @Test func theViewerCanSortAndLeaveOut() {
        var shown = ShownSources()
        let items = [source("4K HDR", size: gigabytes(9), id: "a"), source("4K", "👤 3", size: gigabytes(4), kind: .torrent, id: "b"), source("1080p", "👤 90", size: gigabytes(2), kind: .torrent, id: "c"),
                     source("1080p", id: "d")]
        shown.take(SourceChooser.listed(sources(items), on: best, taste: taste).all, isDone: true)
        func ids(_ wish: ShownSources.Wish, _ part: ShownSources.Part = .all) -> [String] { shown.part(part, wish).map(\.id) }
        #expect(ids(.init()) == shown.all.map(\.id))
        #expect(ids(.init(order: .smallest)) == ["c", "b", "a", "d"] && ids(.init(order: .largest)) == ["a", "b", "c", "d"])
        #expect(ids(.init(order: .shared)).prefix(2) == ["c", "b"] && ids(.init(order: .smallest), .p4K) == ["b", "a"])
        #expect(ids(.init(needsHDR: true)) == ["a"] && ids(.init(addon: "Nobody")).isEmpty)
        #expect(shown.orders == ShownSources.Order.allCases && shown.hasBothPictures && shown.addons.isEmpty)
        var some = shown.all
        for at in some.indices where some[at].id == "c" { some[at].isStray = true }
        shown.take(some, isDone: true)
        #expect(ids(.init(order: .smallest)) == ["b", "a", "d", "c"], "What is from another series stays last")
        #expect(ShownSources.Wish().name == nil && ShownSources.Wish(order: .smallest, needsHDR: true).name == "Smallest first, HDR")
    }

    @Test func aReal4KStartsBeforeALargerOne() {
        let items = [source("8K", id: "8k"), source("4K AI upscaled", id: "up"), source("4K", id: "4k"), source("1080p", id: "hd")]
        #expect(order(items) == ["4k", "8k", "hd", "up"])
        #expect(order(items, last: "8k").first == "8k")
    }

    @Test func hdrOnlyCountsWhereItShows() {
        let items = [source("4K", id: "plain"), source("4K HDR", id: "hdr"), source("1080p DV", id: "low")]
        #expect(order(items) == ["hdr", "plain", "low"])
        #expect(order(items, on: plain) == ["plain", "hdr", "low"])
    }

    @Test func linksThenWellSharedTorrents() {
        let items = [source("4K", "👤 1", kind: .torrent, id: "few"), source("4K", "👤 0", kind: .torrent, id: "none"),
                     source("4K", "👤 300", kind: .torrent, id: "many"), source("4K", kind: .torrent, id: "unsaid"),
                     source("4K", id: "link"), source("1080p", "👤 50", kind: .torrent, id: "low")]
        #expect(order(items) == ["link", "many", "unsaid", "low", "few", "none"])
    }

    @Test func aTorrentNeedsEnoughPeopleForItsSize() {
        let items = [source("4K", "👤 12 💾 60 GB", kind: .torrent, id: "huge"), source("4K", "👤 3 💾 9 GB", kind: .torrent, id: "few"),
                     source("4K", "👤 0", kind: .torrent, id: "dead"), source("1080p", "👤 80 💾 3 GB", kind: .torrent, id: "hd"),
                     source("4K", "👤 90 💾 15 GB", kind: .torrent, id: "4k")]
        #expect(order(items) == ["4k", "hd", "huge", "few", "dead"])
        #expect(order(Array(items.prefix(2))) == ["huge", "few"])
    }

    @Test func recordingsAnd3DLast() {
        let items = [source("4K CAM", id: "cam"), source("1080p 3D", id: "3d"), source("480p", id: "sd")]
        #expect(order(items) == ["sd", "cam", "3d"])
        let new = [source("Cloud", file: "Dust.Choir.2024.1080p.CAMV2.mkv", id: "camv2"), source("Cloud", file: "Dust.Choir.2024.HDCAMRip.1080p.mkv", id: "camrip"),
                   source("Cloud", file: "Dust.Choir.2024.720p.WEB-DL.mkv", id: "web")]
        #expect(order(new).first == "web")
        // Nobody stays with one, unless there is nothing else.
        #expect(order(new, last: "camrip").first == "web" && order(Array(new.prefix(2)), last: "camrip").first == "camrip")
        // What this device decodes by itself doesn't lead for that.
        #expect(order([source("1080p AV1 WEB-DL", id: "av1"), source("1080p HDCAM", id: "cam")], on: plain).first == "av1")
        let written = [copy("WEB-DL.HC", 14, id: "hc"), copy("WEB-DL", 9, id: "clean"), source("1080p", id: "hd")]
        #expect(order(written) == ["clean", "hc", "hd"])
    }

    @Test func theFilmGoesBeforeWhatIsNone() {
        let real = source("Cloud", file: "Dust.Choir.2024.1080p.WEB-DL.mkv", size: gigabytes(8), id: "real")
        let others = [source("Cloud", file: "Dust.Choir.2024.2160p.exe", size: gigabytes(1.2), id: "exe"), source("Cloud", file: "Dust.Choir.2024.Trailer.2160p.WEB-DL.mkv", size: gigabytes(0.9), id: "trailer"),
                      source("Cloud", file: "sample-dust.choir.2024.2160p.mkv", size: gigabytes(0.5), id: "sample"), source("Cloud", file: "Dust.Choir.2024.2160p.CD1.mkv", size: gigabytes(9), id: "half"),
                      source("Cloud", file: "Dust.Choir.2024.2160p.mkv", size: gigabytes(0.2), id: "tiny")]
        func first(_ items: [Source], of film: WantedFile?) -> String? {
            SourceChooser.ranked(sources(items), on: best, taste: SourceTaste(aim: .quality, film: film)).first?.id
        }
        for other in others { #expect(first([other, real], of: WantedFile("Dust Choir", year: 2024)) == "real", "\(other.id)") }
        // A film can be called so, and a short episode can be this small.
        let trailer = source("Cloud", file: "Trailer.Park.Boys.2006.Trailer.Park.2160p.mkv", size: gigabytes(9), id: "park")
        #expect(first([real, trailer], of: WantedFile("Trailer Park Boys", year: 2006)) == "park")
        let episodes = [source("Cloud", file: "Dust.Choir.S01E02.The.Trailer.1080p.WEB.mkv", size: gigabytes(0.2), id: "short"), source("Cloud", file: "Dust.Choir.S01E02.720p.WEB.mkv", size: gigabytes(0.2), id: "720")]
        #expect(first(episodes, of: WantedFile("Dust Choir", season: 1, episode: 2)) == "short")
    }

    @Test func theOriginalGoesBeforeALargerDub() {
        func order(_ items: [Source], in tongues: Set<String>, for aim: SourceAim = .quality) -> [String] {
            SourceChooser.ranked(sources(items), on: best, taste: SourceTaste(aim: aim, tongues: tongues)).map(\.id)
        }
        let discs = [source("Cloud", file: "Dust.Choir.2023.German.2160p.HDR.REMUX.mkv", size: gigabytes(90), id: "de"), source("Cloud", file: "Dust.Choir.2023.iTA.2160p.HDR.REMUX.mkv", size: gigabytes(88), id: "it"),
                     source("Cloud", file: "Dust.Choir.2023.2160p.HDR.REMUX-GRP.mkv", size: gigabytes(84), id: "own"), source("Cloud", file: "Dust.Choir.2023.1080p.WEB-DL.mkv", size: gigabytes(6), id: "hd")]
        #expect(order(discs, in: ["en"]) == ["own", "hd", "de", "it"])
        #expect(order(discs, in: ["en", "it"]) == ["it", "own", "hd", "de"])
        #expect(order(discs, in: []) == ["de", "it", "own", "hd"], "Nobody knows where it is from")
        let web = [source("Cloud", file: "Dust.Choir.2023.Hindi.2160p.WEB-DL.mkv", size: gigabytes(18), id: "hi"), source("Cloud", file: "Dust.Choir.2023.2160p.WEB-DL.mkv", size: gigabytes(15), id: "own")]
        for aim in SourceAim.allCases { #expect(order(web, in: ["en"], for: aim) == ["own", "hi"]) }
        let anime = [source("Cloud", file: "[Yameii] Dust Choir - 05 [English Dub] [CR WEB-DL 1080p].mkv", size: gigabytes(1.4), id: "dub"), source("Cloud", file: "[SubsPlease] Dust Choir - 05 (1080p).mkv", size: gigabytes(1.3), id: "ja"),
                     source("Cloud", file: "[Group] Dust Choir - 05 (WEB 1080p DUAL).mkv", size: gigabytes(1.2), id: "dual")]
        #expect(order(anime, in: ["ja"]).last == "dub")

        let taste = SourceTaste(aim: .compatibility, tongues: ["en"])
        var asking = sources([web[0]])
        asking.groups.append(Sources.Group(id: "two", addon: "Archive Direct", state: .loading, items: []))
        let hindi = SourceChooser.ranked(asking, on: best, taste: taste)[0]
        #expect(hindi.isForeign && hindi.spoken == "Only in Hindi" && !SourceChooser.isSettled(asking, with: hindi, taste: taste))
    }

    /// Nearly every 4K disc has HDR, whether its name says so or not.
    @Test func anUntouchedDiscGoesBeforeASmallStreamWithHDR() {
        func order(_ words: String) -> [String] {
            self.order([source("Cloud", file: "Dust.Choir.2018.2160p.WEB-DL.HDR.HEVC.mkv", size: gigabytes(13), id: "web"),
                        source("Cloud", file: "Dust.Choir.2018.UHD.BluRay.2160p.\(words).mkv", size: gigabytes(62), id: "other")])
        }
        #expect(order("TrueHD.Atmos.7.1.HEVC.REMUX") == ["other", "web"])
        #expect(order("SDR.TrueHD.Atmos.7.1.HEVC.REMUX") == ["web", "other"])
        #expect(order("TrueHD.x264.REMUX") == ["web", "other"])
        #expect(order("TrueHD.x265") == ["web", "other"])
        let opened = OpenedFile(width: 3840, height: 2160, range: "SDR", codec: "HEVC", sound: nil)
        let disc = source("Cloud", file: "Dust.Choir.2018.UHD.BluRay.2160p.HEVC.REMUX.mkv")
        #expect(SourceFacts(disc, on: best).isLikelyHDR && !SourceFacts(disc, on: best, opened: opened).isLikelyHDR)
    }

    /// A long film, as its add-ons list it.
    private let long = [source("4K DV", "47 GB", id: "47"), source("4K HDR10 TrueHD Atmos", "120 GB", id: "120"), source("4K HDR10", "18 GB", id: "18"),
                        source("4K", "130 GB", id: "plain"), source("1080p", "9 GB", id: "hd"), source("480p", "1 GB", id: "sd")]

    @Test func qualityTakesTheLargestAndCompatibilityALightOne() {
        #expect(order(long) == ["120", "47", "18", "plain", "hd", "sd"])
        #expect(order(long, for: .compatibility) == ["18", "hd", "47", "120", "plain", "sd"])
    }

    @Test func afterOneThatWasTooSlowASmallerOneOfTheSameSizeOfPicture() {
        func order(_ items: [Source], after gigabytes: Double, tried: Set<String> = []) -> [String] {
            let taste = SourceTaste(aim: .quality, tooLarge: Int64(gigabytes * Double(1 << 30)))
            return SourceChooser.ranked(sources(items), on: best, taste: taste, without: tried).map(\.id)
        }
        // What fits best leads, and every smaller 4K one goes before 1080p. What is larger still has no chance.
        #expect(order(long, after: 120, tried: ["120"]) == ["47", "18", "hd", "sd", "plain"])
        #expect(order(long, after: 47, tried: ["120", "47"]) == ["18", "hd", "sd", "plain"])
        let near = [source("4K HDR10", "40 GB", id: "40"), source("4K HDR10", "34 GB", id: "34"), source("4K HDR10", "8 GB", id: "8"),
                    source("4K HDR10", "20 GB", id: "20"), source("4K HDR10", id: "unsaid"), source("1080p", "9 GB", id: "hd")]
        #expect(order(near, after: 50) == ["20", "8", "34", "40", "unsaid", "hd"])
    }

    @Test func whatIsKeptOnTheDeviceIsTheBetterOneOfTwoLightOnes() {
        func order(_ items: [Source], room: Int64 = 0, light: Int64 = 25, cap: Int64? = nil) -> [String] {
            let taste = SourceTaste(aim: .compatibility, isKept: true, room: room << 30, light: light << 30, cap: cap.map { $0 << 30 })
            return SourceChooser.ranked(sources(items), on: best, taste: taste).map(\.id)
        }
        let copies = [source("4K HDR10", "8 GB", id: "8"), source("4K HDR10", "24 GB", id: "24"), source("4K HDR10", "12 GB", id: "12"), source("1080p", "20 GB", id: "hd")]
        #expect(order(copies) == ["24", "12", "8", "hd"])
        // Each episode of a season takes less.
        #expect(order(copies, light: 12) == ["12", "8", "24", "hd"])
        // A film that has only large ones in 4K, with and without the room for it.
        let films = [source("1080p", "9 GB", id: "hd"), source("4K HDR10", "80 GB", id: "80"), source("4K HDR10", "45 GB", id: "45")]
        #expect(order(films, room: 100) == ["45", "80", "hd"])
        #expect(order(films, room: 60) == ["45", "hd", "80"])
        #expect(order(films) == ["hd", "45", "80"])
        // For who wants small files: 4K for as long as it is one, and never the large ones first.
        #expect(order(copies, cap: 12) == ["12", "8", "hd", "24"])
        #expect(order(films, room: 100, cap: 12).first == "hd")
        #expect(!SourceChooser.isSettled(sources(copies, state: .loading), with: SourceChooser.ranked(sources(copies), on: best, taste: taste)[0],
                                         taste: SourceTaste(aim: .compatibility, isKept: true)))
    }

    @Test func aSourceThatDidNotOpenIsForgottenAfterADay() {
        let video = "tt-only-in-this-test:1:1", now = Date()
        KeptSources.setLately(video, now: now.addingTimeInterval(-25 * 60 * 60))
        #expect(!KeptSources.hasLately(video, now: now))
        KeptSources.setLately(video, now: now)
        #expect(KeptSources.hasLately(video, now: now) && !KeptSources.hasLately("tt-only-in-this-test:1:2", now: now))
        #expect(!KeptSources.has("tt-only-in-this-test"))
        #expect(!KeptSources.hasLately(video, now: now.addingTimeInterval(25 * 60 * 60)))
    }

    @Test func pictureAndSoundMakeUpForASomewhatSmallerFile() {
        let items = [source("4K HDR10", "50 GB", id: "hdr"), source("4K DV", "46 GB", id: "dv"), source("4K HDR10 DTS-HD MA 5.1", "49 GB", id: "sound")]
        #expect(order(items) == ["sound", "dv", "hdr"])
        #expect(order([source("4K HDR10", "80 GB", id: "hdr"), source("4K DV Atmos", "46 GB", id: "dv")]) == ["hdr", "dv"])
    }

    private func copy(_ words: String, _ gigabytes: Double? = nil, id: String, kind: Source.Kind = .link) -> Source {
        source("Cloud", gigabytes.map { "\($0) GB" }, file: "Dust.Choir.2024.2160p.HDR10.\(words).mkv", kind: kind, id: id)
    }

    @Test func theLeastCompressedPictureLeads() {
        let items = [copy("BRRip", 9, id: "brrip"), copy("HDTV", 9, id: "tv"), copy("WEBRip", 9, id: "webrip"), copy("WEB-DL", 9, id: "web"),
                     copy("BluRay.x265", 9, id: "encode"), copy("BluRay.REMUX", 9, id: "remux")]
        #expect(order(items) == ["remux", "encode", "web", "webrip", "tv", "brrip"])
        #expect(order(items, for: .compatibility) == ["remux", "encode", "web", "webrip", "tv", "brrip"])
        // The same without any size.
        #expect(order([copy("WEBRip", id: "webrip"), copy("WEB-DL", id: "web"), copy("BluRay.REMUX", id: "remux")]) == ["remux", "web", "webrip"])
        // A film isn't larger because more was lost.
        #expect(order([copy("BluRay.x265", 40, id: "encode"), copy("BluRay.REMUX", 38, id: "remux")]) == ["remux", "encode"])
        // Nothing was lost in a torrent of many either.
        let torrent = source("Cloud", "👤 300 💾 60 GB", file: "Dust.Choir.2024.2160p.HDR10.BluRay.REMUX.mkv", kind: .torrent, id: "torrent")
        #expect(order([copy("WEB-DL", 20, id: "web"), torrent]) == ["torrent", "web"])
    }

    @Test func aBluRaySqueezedHarderThanADownloadComesAfterIt() {
        let items = [copy("BluRay.x265", 6, id: "tiny"), copy("WEB-DL.HEVC", 20, id: "web"), copy("BluRay.x265", 14, id: "encode"), copy("WEBRip.x265", 20, id: "webrip")]
        #expect(order(items) == ["encode", "web", "tiny", "webrip"])
        // HEVC needs less for the same picture.
        func hd(_ words: String, _ size: String, _ id: String) -> Source { source("Cloud", size, file: "Dust.Choir.2024.1080p.\(words).mkv", id: id) }
        #expect(order([hd("WEB-DL.H.264", "8 GB", "web"), hd("BluRay.x265", "3 GB", "encode")]) == ["encode", "web"])
        #expect(order([hd("WEB-DL.H.264", "8 GB", "web"), hd("BluRay.x264", "3 GB", "encode")]) == ["web", "encode"])
    }

    @Test func whatDoesntSayHowItWasMadeGoesByItsSize() {
        let items = [copy("WEB-DL", 20, id: "web"), copy("BluRay.REMUX", 60, id: "remux"), copy("BluRay.x265", 25, id: "encode")]
        #expect(order(items + [copy("HEVC", 120, id: "unsaid")]) == ["unsaid", "remux", "encode", "web"])
        #expect(order(items + [copy("HEVC", 50, id: "unsaid")]) == ["remux", "unsaid", "encode", "web"])
        #expect(order(items + [copy("HEVC", 22, id: "unsaid")]) == ["remux", "encode", "unsaid", "web"])
        #expect(order(items + [copy("HEVC", 5, id: "unsaid")]) == ["remux", "encode", "web", "unsaid"])
        #expect(order(items + [copy("HEVC", id: "unsaid")]) == ["remux", "encode", "web", "unsaid"])
    }

    @Test func theLeastCompressedSoundLeadsAmongEqualPictures() {
        let words = ["MP3", "Opus", "AAC", "DD5.1", "DDP5.1", "DTS.5.1", "DTS-HD.HRA.5.1", "TrueHD.5.1"]
        let ordered = Array(words.reversed())
        for size in [nil, 9.0] {
            #expect(order(words.map { copy("WEB-DL.\($0)", size, id: $0) }) == ordered)
            #expect(order(words.map { copy("BluRay.REMUX.\($0)", size, id: $0) }) == ordered)
        }
        // Height, then more speakers, where equally little was lost.
        let lossless = ["FLAC.2.0", "DTS-HD.MA.5.1", "TrueHD.7.1", "TrueHD.7.1.Atmos"]
        #expect(order(lossless.map { copy("BluRay.REMUX.\($0)", id: $0) }) == lossless.reversed())
        // The pictures of two remuxes are the same, so a larger one with poorer sound isn't better.
        #expect(order([copy("REMUX.DD5.1", 70, id: "large"), copy("REMUX.DTS-HD.MA.5.1", 60, id: "sound")]) == ["sound", "large"])
        // Elsewhere good sound doesn't make up for half the picture.
        #expect(order([copy("BluRay.DTS-HD.MA.5.1", 14, id: "sound"), copy("BluRay.DD5.1", 28, id: "picture")]) == ["picture", "sound"])
    }

    /// It has no more detail than what it was made from.
    @Test func anUpscaleComesAfterARealPictureOneSizeSmaller() {
        let items = [source("4K AI upscaled REMUX TrueHD", "90 GB", id: "up4k"), source("8K upscale", "95 GB", id: "up8k"),
                     source("1080p WEBRip", "3 GB", id: "hd"), source("1080p upscaled", "12 GB", id: "uphd"), source("720p WEBRip", "1 GB", id: "720")]
        #expect(order(items) == ["hd", "up4k", "up8k", "720", "uphd"])
    }

    @Test(arguments: ["Dust.Choir.1984.2160p.AI.Upscale.mkv", "Dust.Choir.1984.UPSUHD.2160p.mkv", "Dust.Choir.1984.2160p.AIEnhanced.mkv",
                      "Dust.Choir.1984.2160p.AI-Enhanced.x265.mkv", "Dust.Choir.1984.2160p.UpRez.mkv", "Dust.Choir.1984.2160p.ESRGAN.x265.mkv",
                      "Dust.Choir.1984.2160p.UPS.x265.mkv", "Dust.Choir.1984.2160p.HEVC-TheUpscaler.mkv"])
    func upscales(file: String) { #expect(read("Cloud", file: file).isUpscaled) }

    @Test(arguments: ["[Group] Ai Yori Aoshi - 01 (BD 1080p HEVC).mkv", "[Group] Ups and Downs - 01 (1080p).mkv", "AI.2024.2160p.WEB-DL.mkv",
                      "Dust.Choir.1984.4K.Remastered.2160p.BluRay.mkv"])
    func notUpscales(file: String) { #expect(!read("Cloud", file: file).isUpscaled) }

    @Test func anImageOfADiscComesLast() {
        let image = source("Cloud", "80 GB", file: "Dust.Choir.2024.2160p.COMPLETE.UHD.BLURAY.iso", id: "iso")
        #expect(order([image, copy("WEBRip", 9, id: "webrip")]) == ["webrip", "iso"])
    }

    @Test func theListLeadsWithBothPicks() {
        let list = SourceChooser.listed(sources(long), on: best, taste: taste)
        #expect(list.picks(for: .quality) == ["120", "18"] && list.picks(for: .compatibility) == ["18", "120"])
        #expect(list.pickName("120") == "Best quality" && list.pickName("18") == "Best compatibility" && list.pickName("47") == nil)
        let two = SourceChooser.listed(sources([source("4K", "9 GB", id: "4k"), source("720p", id: "small")]), on: best, taste: taste)
        #expect(two.picks(for: .quality) == ["4k"] && two.pickName("4k") == "Best quality and compatibility")
        #expect(SourceChooser.listed(sources([source("4K")]), on: best, taste: taste).picks(for: .quality).isEmpty)
    }

    @Test func onlyWhatWasPickedIsKept() {
        let all = sources([source("4K", id: "4k"), source("1080p", id: "used")], last: "used")
        #expect(SourceChooser.ranked(all, on: best, taste: taste).first?.id == "4k")
        let title = UUID().uuidString
        #expect(!KeptSources.has(title))
        KeptSources.set(title, true)
        #expect(KeptSources.has(title))
        KeptSources.set(title, false)
        #expect(!KeptSources.has(title))
    }

    @Test func heavyNeverLeadsWhileAnotherWillDo() {
        let items = [source("4K AV1", id: "heavy"), source("720p H.264", id: "easy")]
        #expect(order(items, on: plain) == ["easy", "heavy"])
        #expect(order(items) == ["heavy", "easy"])
        #expect(order([items[0]], on: plain) == ["heavy"])
        #expect(order(items, last: "heavy", on: plain) == ["easy", "heavy"])
        #expect(order([items[0], source("4K VP9", id: "other")], last: "other", on: plain) == ["other", "heavy"])
        // The processor keeps up with 1080p, and a blurry picture isn't worth the battery.
        let old = [source("Cloud", file: "[A] Dust Choir (480p DVDRip XviD).avi", id: "sd"), source("Cloud", file: "[B] Dust Choir (1920x1080 Hi10P BD FLAC).mkv", id: "deep")]
        #expect(order(old, on: plain) == ["deep", "sd"])
        #expect(order([source("480p", id: "sd"), items[0]], on: plain) == ["heavy", "sd"])
        #expect(order([items[0], source("1080p AV1", id: "hd")], on: plain) == ["hd", "heavy"])
    }

    /// The longer it takes, the less will do.
    @Test func whatMayStartBeforeAllHaveAnswered() throws {
        func least(_ item: Source, on screen: Screen = best, limit: DataLimit = .none, tongues: Set<String> = []) throws -> Int? {
            let taste = SourceTaste(aim: .quality, limit: limit, tongues: tongues)
            let choice = try #require(SourceChooser.ranked(sources([item]), on: screen, taste: taste).first)
            return (0...3).first { SourceChooser.mayStart(choice, patience: $0, taste: taste) }
        }
        #expect(try least(source("4K")) == 1 && least(source("1080p")) == 1 && least(source("1080p", "👤 90 💾 9 GB", kind: .torrent)) == 1)
        #expect(try least(source("720p")) == 2 && least(source("720p"), limit: .p720) == 1)
        #expect(try least(source("1080p CAM")) == 2 && least(source("1080p", "👤 1 💾 9 GB", kind: .torrent)) == 2)
        #expect(try least(source("Cloud", file: "Dust.Choir.2023.Hindi.1080p.mkv"), tongues: ["en"]) == 2)
        #expect(try least(source("4K AV1"), on: plain) == 3 && least(source("[RD download] 4K")) == nil)
    }

    @Test func aSlowEveningIsOverTheNextDay() {
        let title = "tt-slow-" + UUID().uuidString, now = Date()
        KeptSources.set(title, true)
        SlowSizes.set(title, 40 << 30, now: now)
        #expect(SlowSizes.of(title, now: now) == 40 << 30 && SlowSizes.of(title, now: now.addingTimeInterval(25 * 60 * 60)) == nil)
        // "Always take the best"
        let changes = UserDefaults.standard.integer(forKey: KeptSources.changeKey)
        KeptSources.free(title, video: title + ":1:1")
        #expect(!KeptSources.has(title) && SlowSizes.of(title) == nil)
        #expect(UserDefaults.standard.integer(forKey: KeptSources.changeKey) != changes)
    }

    @Test func theOneUsedBeforeLeads() {
        let items = [source("4K", id: "4k"), source("1080p", id: "hd"), source("720p", id: "used")]
        #expect(order(items, last: "used") == ["used", "4k", "hd"])
        #expect(order(items, last: "gone") == ["4k", "hd", "used"])
        #expect(SourceChooser.ranked(sources(items, last: "used"), on: best, taste: SourceTaste(aim: .quality, keepsLast: true), without: ["used"]).map(\.id) == ["4k", "hd"])
    }

    @Test func mobileDataHasALimit() throws {
        let items = [source("4K", "60 GB", id: "4k"), source("1080p", "30 GB", id: "remux"), source("1080p", "6 GB", id: "hd"),
                     source("720p", "2 GB", id: "720"), source("4K", id: "unknown")]
        func order(_ limit: DataLimit, _ items: [Source], aim: SourceAim = .quality, last: String? = nil, on screen: Screen = best) -> [String] {
            SourceChooser.ranked(sources(items, last: last), on: screen, taste: SourceTaste(aim: aim, keepsLast: true, limit: limit)).map(\.id)
        }
        #expect(order(.none, items).first == "4k")
        #expect(order(.p1080, items) == ["hd", "720", "unknown", "remux", "4k"])
        #expect(order(.p720, items).first == "720")
        #expect(order(.p1080, items, aim: .compatibility).first == "hd")
        // The one from home is too large here, and the one from before isn't.
        #expect(order(.p1080, items, last: "4k").first == "hd")
        #expect(order(.p1080, items, last: "720").first == "720")
        // Where nothing keeps to it, the smallest.
        #expect(order(.p720, [items[0], items[1], items[2]]).first == "hd")
        #expect(order(.p1080, [items[0]]) == ["4k"])
        #expect(order(.p1080, [source("4K", id: "easy"), source("1080p AV1", id: "heavy")], on: plain).first == "heavy")

        // Untouched and without a size, it is a large one.
        let unsized = [source("1080p REMUX", id: "remux"), source("1080p WEB-DL", "6 GB", id: "web"), source("1080p WEB-DL", id: "unsaid")]
        #expect(order(.p1080, unsized).last == "remux" && order(.none, unsized).first == "remux")

        let list = SourceChooser.listed(sources(items), on: best, taste: SourceTaste(aim: .quality, limit: .p1080))
        #expect(list.picks(for: .quality) == ["hd"] && list.pickName("hd") == "Best for mobile data" && list.pickName("4k") == nil)

        let taste = SourceTaste(aim: .compatibility, limit: .p1080)
        var all = sources([items[2]])
        all.groups.append(Sources.Group(id: "two", addon: "Archive Direct", state: .loading, items: []))
        let first = try #require(SourceChooser.ranked(all, on: best, taste: taste).first)
        #expect(SourceChooser.isSettled(all, with: first, taste: taste))
        #expect(!SourceChooser.isSettled(all, with: first, taste: SourceTaste(aim: .compatibility)))
    }

    @Test func aLinkThatStillFetchesComesLast() {
        let items = [source("[RD download] Torrentio\n4k", id: "later"), source("[RD+] Torrentio\n720p", id: "now")]
        #expect(order(items, last: "later") == ["now", "later"])
    }

    @Test func otherwiseTheAddonsOrder() {
        #expect(order((0..<30).map { source("1080p", id: "\($0)") }) == (0..<30).map(String.init))
        #expect(order([]).isEmpty)
    }

    @Test func theListHasEverything() {
        let items = [source("Broken", kind: .unsupported, id: "no"), source("Shop", kind: .page, id: "page"), source("720p", id: "yes")]
        #expect(order(items) == ["yes"])
        #expect(SourceChooser.listed(sources(items), on: best, taste: taste).all.map(\.id) == ["yes", "page", "no"])
    }

    @Test func whenToStopWaiting() throws {
        func settled(_ item: Source, for aim: SourceAim = .compatibility, last: String? = nil, state: LoadState = .loading,
                     on screen: Screen = best) throws -> Bool {
            let taste = SourceTaste(aim: aim, keepsLast: true)
            var all = sources([item], last: last)
            all.groups.append(Sources.Group(id: "two", addon: "Archive Direct", state: state, items: []))
            let choice = try #require(SourceChooser.ranked(all, on: screen, taste: taste).first)
            return SourceChooser.isSettled(all, with: choice, taste: taste)
        }
        #expect(try settled(source("4K")))
        #expect(try !settled(source("4K", "40 GB")))
        // Another add-on can have a larger one.
        #expect(try !settled(source("4K"), for: .quality))
        #expect(try settled(source("4K"), for: .quality, last: "a"))
        #expect(try settled(source("4K"), for: .quality, state: .ready))
        #expect(try !settled(source("1080p")))
        #expect(try settled(source("1080p"), last: "a"))
        #expect(try settled(source("1080p"), state: .failed))
        #expect(try !settled(source("4K", "👤 900", kind: .torrent)))
        #expect(try !settled(source("4K CAM")))
        #expect(try !settled(source("4K AV1"), on: plain))
        #expect(try !settled(source("4K AV1"), last: "a", on: plain))
        #expect(try !settled(source("[RD download] 4K")))
    }

    @Test func whoStillHasToAnswer() {
        var all = sources([], state: .empty)
        #expect(SourceChooser.hasAnswered(all))
        let more: [(String, LoadState)] = [("A", .waiting), ("B", .loading), ("B", .loading), ("C", .failed), ("D", .ready)]
        for (at, (addon, state)) in more.enumerated() { all.groups.append(Sources.Group(id: "\(at)", addon: addon, state: state, items: [])) }
        #expect(!SourceChooser.hasAnswered(all))
        #expect(SourceChooser.stillAsking(all) == ["A", "B"])
        #expect(SourceChooser.hasAnswered(Sources(video: "v", groups: [])))
    }

    @Test func quickWithManySources() {
        let sample = SourceFactsTests.samples[0]
        let many = sources((0..<500).map { source(sample.name, sample.description, file: "Kestrel.Station.S01E02.2160p.DV.HEVC.mkv", id: "\($0)") })
        var count = 0
        let time = ContinuousClock().measure { count = SourceChooser.ranked(many, on: best, taste: taste).count }
        #expect(count == 500)
        #expect(time < .seconds(2), "It took \(time)")
    }
}

struct NextUpTests {
    @Test func saysWhenTheNextOneComes() {
        let now = Date(timeIntervalSince1970: 1_780_000_000)
        func coming(_ season: Int?, _ number: Int?, days: Double) -> Episode {
            var one = episode(season, number, upcoming: true)
            one.released = now.addingTimeInterval(days * 24 * 60 * 60)
            return one
        }
        let out = episode(1, 1)
        #expect(TitleWords.coming([out], now: now) == nil)
        #expect(TitleWords.coming([out, episode(1, 2, upcoming: true)], now: now) == nil)       // nobody knows when
        #expect(TitleWords.coming([out, coming(1, 3, days: 8), coming(1, 2, days: 1)], now: now) == "New episode tomorrow")
        #expect(TitleWords.coming([coming(0, 1, days: 1)], now: now) == nil)
        #expect(TitleWords.coming([out, coming(2, 1, days: 1)], now: now) == "Season 2 begins tomorrow")
        #expect(TitleWords.coming([coming(1, 2, days: 9)], now: now)?.hasPrefix("New episode on ") == true)
        #expect(TitleWords.coming(now.addingTimeInterval(24 * 60 * 60), now: now) == "Comes out tomorrow")
        #expect(TitleWords.coming(now.addingTimeInterval(20 * 24 * 60 * 60), now: now)?.hasPrefix("Comes out on ") == true)
        #expect(TitleWords.coming(now.addingTimeInterval(-60), now: now) == nil)
    }

    @Test(arguments: [("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"), ("https://youtu.be/dQw4w9WgXcQ", "dQw4w9WgXcQ"),
                      ("https://example.com/watch?v=dQw4w9WgXcQ", nil), ("https://www.youtube.com/watch?v=a/b", nil), ("https://www.youtube.com/", nil)])
    func trailersOnYouTubePlayInTheApp(page: String, id: String?) throws {
        let trailer = Trailer(page: try #require(URL(string: page)), name: "One")
        #expect(trailer?.id == id)
        #expect(trailer.map { $0.request?.value(forHTTPHeaderField: "Referer")?.hasPrefix("https://com.pplay") == true } ?? true)
    }

    @Test func aTrailerThatOnlyStaysWhereItIsIsNotLost() {
        #expect(!TrailerState.isLost(URLError(.cancelled)) && !TrailerState.isLost(NSError(domain: "WebKitErrorDomain", code: 102)))
        #expect(TrailerState.isLost(URLError(.notConnectedToInternet)) && TrailerState.isLost(NSError(domain: "WebKitErrorDomain", code: 101)))
    }

    private func episode(_ season: Int?, _ number: Int?, watched: Bool = false, upcoming: Bool = false) -> Episode {
        Episode(id: "\(season ?? -1):\(number ?? -1)", title: "Night Shift", season: season, episode: number, watched: watched, upcoming: upcoming)
    }

    private func series(_ videos: [Episode], last: String? = nil, progress: Double = 0) -> Title.Details {
        Title.Details(name: "Kestrel Station", shape: .poster, genres: [], cast: [], directors: [], inLibrary: false, watched: false,
                      lastVideo: last, progress: progress, videos: videos)
    }

    private func next(_ videos: [Episode], last: String? = nil, progress: Double = 0) -> NextUp? { NextUp.of(series(videos, last: last, progress: progress)) }

    /// What Play starts, whether that is once more, and where the page opens.
    private func opened(_ videos: [Episode], last: String? = nil, progress: Double = 0) -> [String] {
        let details = series(videos, last: last, progress: progress)
        return NextUp.of(details).map { [$0.id, $0.isAgain ? "again" : "new", $0.opensAt(in: details)] } ?? []
    }

    @Test func filmsNeedNone() {
        #expect(next([]) == nil)
        #expect(next([], last: "tt1", progress: 0.4) == nil)
        let film = next([episode(nil, nil)], last: "-1:-1", progress: 0.4)
        #expect(film?.id == "-1:-1" && film?.label == nil && film?.short == nil && film?.isContinued == true)
    }

    @Test func words() {
        let first = next([episode(1, 2)])
        #expect(first?.label == "S1 E2, Night Shift" && first?.short == "S1 E2" && first?.isContinued == false)
    }

    @Test func continuesTheUnfinishedOne() {
        let all = [episode(1, 1, watched: true), episode(1, 2), episode(1, 3)]
        let found = next(all, last: "1:2", progress: 0.5)
        #expect(found?.id == "1:2" && found?.isContinued == true)
        #expect(next(all, last: "1:2", progress: 0.95)?.id == "1:3")
        // The core moved on to it, but it wasn't started.
        #expect(next(all, last: "1:2")?.id == "1:2" && next(all, last: "1:2")?.isContinued == false)
    }

    @Test func aFilmEndsAfterWhatIsLeftOfIt() {
        var film = Title.Details(name: "", shape: .poster, genres: [], cast: [], directors: [], inLibrary: false, watched: false, progress: 0, videos: [])
        #expect(TitleWords.rest(of: film) == nil)
        film.runtime = "1h 34min"
        #expect(TitleWords.rest(of: film) == 5640)
        (film.progress, film.left) = (0.5, 2460)
        #expect(TitleWords.rest(of: film) == 2460)
        film.released = Date(timeIntervalSinceNow: 40 * 86_400)
        #expect(TitleWords.rest(of: film) == nil, "not out yet")
    }

    @Test func saysHowMuchIsLeft() {
        func place(_ videos: [Episode], last: String?, _ progress: Double, left: TimeInterval?) -> (part: Double, words: String)? {
            var details = Title.Details(name: "", shape: .poster, genres: [], cast: [], directors: [], inLibrary: false, watched: false,
                                        lastVideo: last, progress: progress, videos: videos)
            details.left = left
            return TitleWords.place(NextUp.of(details), details)
        }
        let all = [episode(1, 1, watched: true), episode(1, 2)]
        #expect(place(all, last: "1:2", 0.5, left: 29 * 60)?.words == "29 min left in Night Shift")
        #expect(place(all, last: "1:2", 0.5, left: nil)?.words == "Night Shift")
        // VoiceOver says all of it in full words.
        var series = Title.Details(name: "", shape: .poster, genres: [], cast: [], directors: [], inLibrary: false, watched: false,
                                   lastVideo: "1:2", progress: 0.5, videos: all)
        series.left = 29 * 60
        #expect(TitleWords.place(NextUp.of(series), series, isSpoken: true)?.words == "29 minutes left in Night Shift")
        #expect(TitleWords.play(NextUp.of(series), series, isSpoken: true) == "Continue season 1 episode 2" && TitleWords.play(NextUp.of(series), series) == "Continue S1 E2")
        #expect(place([], last: "tt1", 0.4, left: 10)?.words == "1 min left" && place([], last: "tt1", 0.4, left: 10)?.part == 0.4)
        // Play begins something here.
        #expect(place(all, last: "1:2", 0, left: nil) == nil && place(all, last: "1:2", 0.95, left: 60) == nil && place([], last: "tt1", 0.95, left: 60) == nil)
    }

    @Test func thenTheFirstUnwatchedAfterIt() {
        let all = [episode(0, 1), episode(2, 1), episode(1, 3), episode(1, 2, watched: true), episode(1, 1)]
        #expect(next(all, last: "1:2")?.id == "1:3")
        let again = next(all, last: "1:2", progress: 0.8)
        #expect(again?.id == "1:2" && again?.isContinued == true)
        #expect(next(all)?.id == "1:1")
        #expect(next([episode(1, 1), episode(1, 2, watched: true), episode(1, 3, watched: true)], last: "1:3")?.id == "1:1")
    }

    @Test func specialsNeverComeByThemselves() {
        let all = [episode(0, 1), episode(0, 2), episode(1, 1)]
        #expect(next(all)?.id == "1:1")
        #expect(next(all, last: "0:1", progress: 0.4)?.id == "0:1")
        #expect(next(all, last: "0:1", progress: 1)?.id == "1:1")
        #expect(next(Array(all[..<2]))?.id == "0:1")
    }

    @Test func notWhatIsStillToCome() {
        let all = [episode(1, 1, watched: true), episode(1, 2, watched: true), episode(1, 3, upcoming: true)]
        #expect(next(all, last: "1:2", progress: 1)?.id == "1:1")
        #expect(next(all, last: "1:3")?.id == "1:1")
        #expect(next([all[2]])?.id == "1:3")
    }

    @Test func aFinishedLastEpisodeStartsOver() {
        #expect(opened([episode(1, 1, watched: true), episode(1, 2)], last: "1:2", progress: 0.97) == ["1:1", "again", "1:1"])
        #expect(opened([episode(1, 1)], last: "1:1", progress: 0.97) == ["1:1", "again", "1:1"])
    }

    @Test func whoeverIsUpToDateIsWhereItGoesOn() {
        let seen = (1...3).map { episode(1, $0, watched: true) } + (1...3).map { episode(2, $0, watched: true) }, coming = [episode(2, 4, upcoming: true), episode(2, 5, upcoming: true)]
        #expect(opened(seen + coming, last: "2:3", progress: 1) == ["1:1", "again", "2:4"])
        // The core has already moved on, or nobody knows where they were last.
        #expect(opened(seen + coming, last: "2:4") == ["1:1", "again", "2:4"])
        #expect(opened(seen + coming) == ["1:1", "again", "2:4"])
        #expect(opened(seen, last: "2:3", progress: 1) == ["1:1", "again", "1:1"], "the series is over")
        // They began late, and the ones before are still unwatched.
        let late = (1...15).map { episode(1, $0) } + (16...19).map { episode(1, $0, watched: true) }
        #expect(opened(late + [episode(1, 20, upcoming: true)], last: "1:19", progress: 1) == ["1:1", "new", "1:20"])
        #expect(opened(late, last: "1:19", progress: 1) == ["1:1", "new", "1:1"])
        #expect(opened(late + [episode(1, 20), episode(1, 21, upcoming: true)], last: "1:19", progress: 1) == ["1:20", "new", "1:20"])
        // In the middle of one, or before the first one.
        #expect(opened(seen + coming, last: "1:2", progress: 0.4) == ["1:2", "new", "1:2"])
        #expect(opened([episode(1, 1, watched: true), episode(1, 2), episode(1, 3, upcoming: true)], last: "1:1", progress: 1) == ["1:2", "new", "1:2"])
        #expect(opened(coming) == ["2:4", "new", "2:4"])
        #expect(opened([episode(0, 1)], last: "0:1") == ["0:1", "new", "0:1"], "nothing of it was seen")
    }

    @Test func playSaysThatItIsOnceMore() {
        let again = series([episode(1, 1, watched: true)], last: "1:1", progress: 1)
        #expect(TitleWords.play(NextUp.of(again), again) == "Watch again")
        #expect(TitleWords.play(NextUp.of(again), again, isSpoken: true) == "Watch again season 1 episode 1")
        var soon = episode(1, 2, upcoming: true)
        soon.released = Date(timeIntervalSinceNow: 12 * 86_400)
        #expect(TitleWords.coming([soon], isUpToDate: true)?.hasPrefix("You’re up to date. New episode on ") == true)
        #expect(TitleWords.coming([soon], isUpToDate: false)?.hasPrefix("New episode on ") == true && TitleWords.coming([], isUpToDate: true) == nil)
    }

    @Test func aYearIsOnlySaidWhereItHelps() throws {
        let calendar = Calendar.current, now = try #require(calendar.date(from: DateComponents(year: 2026, month: 12, day: 29, hour: 12)))
        func out(_ days: Int) throws -> [String?] {
            let day = try #require(calendar.date(byAdding: .day, value: days, to: now))
            var one = episode(1, 2, upcoming: true)
            one.released = day
            return [TitleWords.coming(day, now: now, calendar: calendar), TitleWords.note(on: one, in: series([one]), now: now)]
        }
        for words in try out(7) { #expect(words?.contains("2027") == false && words?.contains("5") == true) }
        for words in try out(200) { #expect(words?.contains("2027") == true) }
    }

    @Test func whatFollows() {
        func after(_ id: String, _ videos: [Episode]) -> String? {
            Title.Details(name: "", shape: .poster, genres: [], cast: [], directors: [], inLibrary: false, watched: false, progress: 0, videos: videos)
                .episode(after: id)?.id
        }
        let all = [episode(0, 1), episode(2, 1), episode(1, 2, watched: true), episode(1, 1), episode(2, 2, upcoming: true)]
        #expect(after("1:1", all) == "1:2")         // also one that was seen before
        #expect(after("1:2", all) == "2:1")
        #expect(after("2:1", all) == nil)
        #expect(after("0:1", all) == nil)
        #expect(after("x", all) == nil)
        #expect(after("x", ["x", "y"].map { Episode(id: $0, title: $0, watched: false, upcoming: false) }) == nil)
    }

    @Test func manyFollowAsOneAfterTheOther() {
        var all = [episode(0, 1), episode(0, 2)] + (1...1100).reversed().map { episode(1, $0, watched: $0 < 20) }
        all += [episode(2, 1), episode(2, nil), episode(2, 3), episode(3, 1, upcoming: true), episode(3, 2)]
        let details = series(all)
        for start in ["1:1", "1:1080", "1:1099", "1:1100", "2:1", "2:3", "3:1", "0:1", "x"] {
            var one: [String] = [], last = start
            while one.count < 30, let next = details.episode(after: last) { one.append(next.id); last = next.id }
            #expect(details.episodes(after: start, 30).map(\.id) == one, "after \(start)")
        }
        #expect(details.episodes(after: "1:1080", 30).map(\.id) == (1081...1100).map { "1:\($0)" } + ["2:1", "2:3"], "one without a number ends it")
        #expect(details.episodes(after: "1:1", 30).count == 30)
    }

    @Test func aSeasonCanGoOnInAnotherSeries() {
        func details(_ videos: [Episode]) -> Title.Details {
            Title.Details(name: "", shape: .poster, genres: [], cast: [], directors: [], inLibrary: false, watched: false, progress: 0, videos: videos)
        }
        let all = details([episode(1, 1), episode(1, 2), episode(0, 1)])
        #expect(all.isLast("1:2") && !all.isLast("1:1") && !all.isLast("0:1"))
        #expect(!details([episode(1, 1), episode(1, 2, upcoming: true)]).isLast("1:1"), "it goes on here")
        var first = episode(1, 1)
        #expect(details([first]).opening == nil, "it may only be announced")
        first.released = Date(timeIntervalSinceNow: 3600)
        #expect(details([first]).opening == nil)
        first.released = Date(timeIntervalSinceNow: -3600)
        #expect(details([episode(1, 2), episode(0, 1), first]).opening?.id == "1:1")
    }

    @Test func spoilersAreCovered() {
        var one = episode(1, 2)
        one.overview = "Who did it"
        #expect(one.covered(true).title == "" && one.covered(true).overview == nil)
        #expect(TitleWords.name(of: one.covered(true)) == "Episode 2" && one.covered(true).label == "S1 E2")
        #expect(one.covered(false) == one)
        #expect(episode(1, 2, watched: true).covered(true).title == "Night Shift")
    }

    @Test func aStoryIsOnOneLineOrThereIsNone() {
        var one = episode(1, 2)
        #expect(one.story == nil)
        one.overview = " \n"
        #expect(one.story == nil)
        one.overview = "Who did it?\n\nThey  did."
        #expect(one.story == "Who did it? They did.")
        #expect(one.covered(true).story == nil)
    }

    @Test func aPageEndsWithWhoAndWhere() {
        var details = Title.Details(name: "Kestrel Station", shape: .poster, genres: ["Drama", "drama", " ", "Mystery"], cast: [], directors: [],
                                    inLibrary: false, watched: false, progress: 0, videos: [])
        #expect(TitleAbout.facts(details).map(\.name) == ["Genres"])
        #expect(TitleAbout.facts(details).map(\.value) == ["Drama, Mystery"])
        (details.genres, details.countries) = (["Drama"], ["Japan", "France"])
        #expect(TitleAbout.facts(details).map(\.name) == ["Genre", "Made in"] && TitleAbout.facts(details).last?.value == "Japan, France")
        details.released = Date(timeIntervalSince1970: 922_838_400)  // midnight between two days, 31 March 1999
        let all = TitleAbout.facts(details, awards: "Won 4 Oscars. 42 wins")
        #expect(all.map(\.name) == ["Genre", "Came out", "Awards", "Made in"] && all[1].value.contains("31"))
        #expect(TitleAbout.columns(all).map { $0.map(\.name) } == [["Genre"], ["Came out"], ["Made in", "Awards"]])
        #expect(TitleAbout.columns(Array(all.prefix(2))).count == 2 && TitleAbout.columns([]).isEmpty)
        details.released = Date(timeIntervalSinceNow: 86_400)
        #expect(!TitleAbout.facts(details).contains { $0.name == "Came out" }, "not yet")
        #expect(TitleAbout.names((0..<40).map { "Person \($0)" }).count == 15)
        #expect(TitleAbout.names(["Marit Oduya", "Marit Oduya", "marit oduya\n", "Safiya Lind"]) == ["Marit Oduya", "Safiya Lind"])
    }

    @Test func onlyWhatIMDbNumbersHasAPageToShare() {
        #expect(TitleRef(type: "movie", id: "tt0111161", name: "").page?.absoluteString == "https://www.imdb.com/title/tt0111161/")
        for id in ["kitsu:7442", "tt", "tt1/../x", "home:secret"] { #expect(TitleRef(type: "movie", id: id, name: "").page == nil) }
    }

    @Test func withoutNumbersTheirOwnOrder() {
        var all = ["x", "y", "z"].map { Episode(id: $0, title: $0, watched: false, upcoming: false) }
        all[0].watched = true
        #expect(next(all)?.id == "y")
        #expect(next(all)?.label == "y")
    }
}

struct FramePairTests {
    private func choice(_ id: String, _ name: String, kind: Source.Kind = .link, opened: String? = nil) -> SourceChoice {
        let item = source(name, kind: kind, id: id)
        let file = opened.map { OpenedFile(width: 3840, height: 2160, range: $0, codec: "HEVC") }
        return SourceChoice(source: item, facts: SourceFacts(item, on: best, pick: .automatic, opened: file), addon: "Archive")
    }

    @Test func choosesTheFirstRankedBluRayAndGenericHDR() throws {
        let list = SourceList(all: [choice("a", "1080p BluRay HEVC 10bit"), choice("b", "4K BluRay HDR"),
                                    choice("c", "1080p BluRay HEVC")])
        let pair = try #require(list.framePair)
        #expect(pair.ordinary.id == "a")
        #expect(pair.hdr.id == "b")
    }

    @Test func prefersExplicitRangesAndAcceptsDualFormats() throws {
        let list = SourceList(all: [choice("a", "4K HDR"), choice("b", "1080p"), choice("c", "2160p DV HDR10+"),
                                    choice("d", "1080p SDR"), choice("e", "2160p HDR10")])
        let pair = try #require(list.framePair)
        #expect(pair.ordinary.id == "d")
        #expect(pair.hdr.id == "c")
    }

    @Test func skipsUnusableOrUnsupportedCopies() {
        let list = SourceList(all: [choice("a", "1080p"), choice("b", "4K HDR10", kind: .page),
                                    choice("c", "4K HDR10", kind: .unsupported), choice("d", "4K HLG"),
                                    choice("e", "4K Dolby Vision"), choice("f", "4K HDR10", opened: "Dolby Vision 5"),
                                    choice("g", "2160p HDR10 upscale"), choice("h", "4K HDR10", opened: "HLG"),
                                    choice("i", "2160p HDR10 uncached"), choice("j", "4K HDR10 3D"),
                                    choice("k", "2160p HDR10", opened: "SDR")])
        #expect(list.framePair == nil)
    }

    @Test func picturesComeFromTheBestOrdinary1080pCopy() {
        let web = choice("w", "1080p WEB-DL"), disc = choice("r", "1080p BluRay REMUX"), torrent = choice("t", "1080p BluRay REMUX", kind: .torrent)
        let others = [choice("a", "2160p BluRay REMUX"), choice("b", "720p BluRay"), choice("c", "1080p HDR10"), choice("d", "1080p upscale")]
        #expect(SourceList(all: others).pictureCopy() == nil)
        let list = SourceList(all: others + [torrent, web, disc])
        #expect(list.pictureCopy()?.id == "r")
        #expect(list.pictureCopy(excludingIDs: ["r"])?.id == "w")
        #expect(list.pictureCopy(excludingIDs: ["r", "w"])?.id == "t")
    }

    @Test func requiresDistinctCopiesAndBothRanges() {
        let sdr = choice("a", "1080p")
        let hdr = choice("a", "2160p HDR10")
        #expect(SourceList(all: [sdr, hdr]).framePair == nil)
        #expect(SourceList(all: [sdr, choice("b", "SDR")]).framePair == nil)
        #expect(SourceList(all: [hdr, choice("b", "HDR")]).framePair == nil)
    }

    @Test func skipsTheSameFileListedByTwoProviders() throws {
        var sdr = choice("a", "1080p SDR")
        var hdr = choice("b", "2160p HDR10")
        sdr.source.file = "Dust.Choir.2024.BluRay.mkv"
        hdr.source.file = sdr.source.file
        let list = SourceList(all: [sdr, hdr, choice("c", "1080p")])
        let pair = try #require(list.framePair)
        #expect(pair.ordinary.id == "c")
        #expect(pair.hdr.id == "b")
    }

    @Test func prefersDirectLinksAndUsesAvailableTorrentsAsFallback() throws {
        let sdr = choice("a", "1080p SDR", kind: .torrent)
        let hdr = choice("b", "4K HDR10", kind: .torrent)
        let list = SourceList(all: [sdr, hdr, choice("c", "1080p"), choice("d", "4K HDR")])
        let pair = try #require(list.framePair)
        #expect(pair.ordinary.id == "c")
        #expect(pair.hdr.id == "d")
        #expect(SourceList(all: [sdr, hdr]).framePair != nil)
    }

    @Test func fallbackSkipsFailedSourcesFilesAndPairs() throws {
        var hdr1 = choice("h1", "2160p HDR10")
        var hdr1Dup = choice("h1-dup", "2160p HDR10")
        hdr1.source.file = "Movie.2024.2160p.HDR10.mkv"
        hdr1Dup.source.file = hdr1.source.file
        let hdr2 = choice("h2", "2160p HDR10")
        let sdr1 = choice("s1", "1080p SDR")
        let sdr2 = choice("s2", "1080p BluRay")

        let list = SourceList(all: [sdr1, hdr1, hdr1Dup, sdr2, hdr2])
        let first = try #require(list.framePair)
        #expect(first.ordinary.id == "s1" && first.hdr.id == "h1")

        // When h1 fails to fetch, excluding its id and file skips BOTH h1 and h1-dup, moving straight to h2 while keeping s1.
        let hdr1Key = OpenedFile.key(of: hdr1.source)
        let second = try #require(list.framePair(excludingIDs: ["h1"], excludingFiles: [hdr1Key]))
        #expect(second.ordinary.id == "s1" && second.hdr.id == "h2")

        // When only the (s1, h2) pairing is incompatible (e.g. aspect ratio mismatch), excluding that pair switches to (s2, h2).
        let third = try #require(list.framePair(excludingIDs: ["h1"], excludingFiles: [hdr1Key],
                                                excludingPairs: [SourceList.framePairKey(second.ordinary, second.hdr)]))
        #expect(third.ordinary.id == "s2" && third.hdr.id == "h2")
    }

    @Test func prefersFastStreamingEncodesOverGiantRemuxesWithFallback() throws {
        let hugeHDR = choice("h-remux", "2160p BluRay REMUX HDR10 💾 72 GB")
        let fastHDR = choice("h-enc", "2160p BluRay HDR10 💾 14 GB")
        let hugeSDR = choice("s-remux", "1080p BluRay REMUX SDR 💾 34 GB")
        let fastSDR = choice("s-enc", "1080p BluRay SDR 💾 6.5 GB")

        let list = SourceList(all: [hugeHDR, hugeSDR, fastHDR, fastSDR])
        let first = try #require(list.framePair)
        #expect(first.hdr.id == "h-enc" && first.ordinary.id == "s-enc")

        // If the encode fails to fetch, it seamlessly falls back to the Remux.
        let fallback = try #require(list.framePair(excludingIDs: ["h-enc"]))
        #expect(fallback.hdr.id == "h-remux" && fallback.ordinary.id == "s-enc")
    }
}
