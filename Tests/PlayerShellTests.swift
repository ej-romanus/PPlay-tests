import Foundation
import Testing
@testable import PPlay

@Suite struct FilmLabelsTests {
    private func labels(_ rows: (String, String)...) -> [String] { FilmLabels.all(rows.map { .init(name: $0.0, value: $0.1) }) }

    @Test func whatTheFilmIs() {
        #expect(labels(("Video", "HEVC 3840×1600"), ("Range", "Dolby Vision 8"), ("Sound", "Dolby Atmos")) == ["4K", "Dolby Vision", "Atmos"])
        #expect(labels(("Video", "H264 1920×804"), ("Range", "SDR"), ("Sound", "AAC stereo")) == ["1080p"])
        #expect(labels(("Video", "HEVC 1920×1080"), ("Range", "HDR10"), ("Sound", "TRUEHD 7.1")) == ["1080p", "HDR", "7.1"])
        #expect(labels(("Video", "HEVC 3840×2160"), ("Sound", "DTS:X")) == ["4K", "DTS:X"])
        #expect(labels(("Range", "Not started")).isEmpty)
        #expect(labels().isEmpty)
    }

    @Test(arguments: [("7680×4320", "8K"), ("3840×2160", "4K"), ("2160×3840", "4K"), ("2560×1440", "1440p"), ("1440×1080", "1080p"),
                      ("1280×536", "720p"), ("720×576", "SD")])
    func sizes(_ size: String, _ word: String) { #expect(FilmLabels.size("HEVC \(size)") == word) }

    @Test func nothingFromNothing() {
        #expect(FilmLabels.size("") == nil)
        #expect(FilmLabels.size("HEVC") == nil)
        #expect(FilmLabels.size("HEVC 0×0") == nil)
    }
}

@Suite struct StallTests {
    @Test func connectsAgainOnceAndThenGivesUp() {
        var stall = Stall()
        #expect(stall.waits(quiet: 7, isAfterSkip: false, at: 100) == .wait)
        #expect(stall.waits(quiet: 8, isAfterSkip: false, at: 101) == .reconnect)
        #expect(stall.waits(quiet: 8, isAfterSkip: false, at: 120) == .otherSource)
        #expect(stall.waits(quiet: 8, isAfterSkip: false, at: 101 + Stall.forgets) == .reconnect)
    }

    @Test func aSkipMayTakeLonger() {
        var stall = Stall()
        #expect(stall.waits(quiet: 19, isAfterSkip: true, at: 0) == .wait)
        #expect(stall.waits(quiet: 20, isAfterSkip: true, at: 1) == .reconnect)
    }

    @Test func runningDryOften() {
        var stall = Stall()
        #expect([0, 60, 120].allSatisfy { stall.ranDry(at: $0) == .wait })
        #expect(stall.ranDry(at: 180) == .otherSource)
        #expect(stall.ranDry(at: 181) == .wait)
        var slowly = Stall()
        #expect([0, 200, 400, 600, 800].allSatisfy { slowly.ranDry(at: $0) == .wait })
    }
}

@Suite struct PlayerButtonsTests {
    @Test func theUsualOnesAreNotKept() {
        #expect(PlayerButtons().kept.isEmpty)
        var buttons = PlayerButtons()
        buttons.set(.sleep, true)
        #expect(PlayerButtons(buttons.kept) == buttons)
        buttons.set(.sleep, false)
        #expect(buttons.kept.isEmpty)
    }

    @Test func noneAtAllStaysNone() {
        var buttons = PlayerButtons()
        for button in PlayerButton.allCases { buttons.set(button, false) }
        #expect(PlayerButtons(buttons.kept).shown.isEmpty)
    }

    @Test func theLessNeededGiveWay() {
        let all = Set(PlayerButton.allCases)
        #expect(PlayerButtons().row(of: all, most: 11) == [.speed, .lock, .episodes, .tracks, .picture, .chapters, .next])
        #expect(PlayerButtons().row(of: all, most: 6) == [.speed, .lock, .episodes, .tracks, .picture, .next])
        #expect(PlayerButtons().row(of: [.tracks, .fill], most: 6) == [.tracks])
    }

    /// They had one button each before.
    @Test func soundAndSubtitlesBecameOne() {
        #expect(PlayerButtons("own,speed,sound").shown == [.speed, .tracks])
        #expect(PlayerButtons("own,sound,subtitles,next").shown == [.tracks, .next])
        #expect(PlayerButtons("own,speed").shown == [.speed])
    }

    @Test func everyButtonHasOnePlace() {
        #expect(PlayerButton.row.count + PlayerButton.top.count == PlayerButton.allCases.count)
    }
}

@Suite struct StandInClipTests {
    @Test func whatIsOnlyAClip() {
        #expect(StandInClip.isOne("downloading_v2.mp4", length: 20, isKnown: true))
        #expect(StandInClip.isOne("Torrent_Downloading.mp4", length: 50, isKnown: false))
        #expect(StandInClip.isOne("not-cached.mp4", length: 45, isKnown: true))
        #expect(!StandInClip.isOne("The Downloading Game.mkv", length: 50, isKnown: false))
        #expect(!StandInClip.isOne("downloading.mp4", length: 5400, isKnown: true))
        #expect(!StandInClip.isOne("trailer.mp4", length: 20, isKnown: false))
        #expect(!StandInClip.isOne("downloading.mp4", length: 0, isKnown: true))
    }
}

@Suite @MainActor struct EpisodeSearchTests {
    private static let list: [(Int, Int, String)] = [(1, 1, "Pilot"), (1, 2, "Night Shift"), (2, 1, "The Night Before"), (2, 12, "Twelve")]
    private let episodes = list.map { season, number, name in
        Episode(id: "\(season):\(number)", title: name, season: season, episode: number, watched: false, upcoming: false)
    }

    private func found(_ words: String, hidesSpoilers: Bool = false) -> [String]? {
        EpisodesPanel.found(words, in: episodes, hidesSpoilers: hidesSpoilers)?.map(\.id)
    }

    @Test func byNameAndNumber() {
        #expect(found("  ") == nil)
        #expect(found("night") == ["1:2", "2:1"])
        #expect(found("1") == ["1:1", "2:1"])
        #expect(found("s2e12") == ["2:12"])
        #expect(found("2x01") == ["2:1"])
        #expect(found("S2 E1") == ["2:1"])
        #expect(found("zebra") == [])
    }

    @Test func aHiddenNameIsNotGivenAway() { #expect(found("night", hidesSpoilers: true) == []) }
}
