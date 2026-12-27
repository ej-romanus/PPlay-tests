import Foundation
import Testing
@testable import PPlay

@Suite struct PlayerLayoutTests {
    @Test func phoneOnItsSide() {
        let layout = PlayerLayout(size: CGSize(width: 844, height: 390), safe: .init(leading: 47, bottom: 21, trailing: 47))
        #expect(!layout.isBig && !layout.isTall && layout.hasWords)
        #expect(layout.side == 51 && layout.top == 16 && layout.dockTop == 112 && abs(layout.middle - 179.4) < 0.01)
        #expect(layout.panel == .wide)
    }

    @Test func phoneUpright() {
        let layout = PlayerLayout(size: CGSize(width: 390, height: 844), safe: .init(top: 47, bottom: 34))
        #expect(layout.isCompact && !layout.hasWords)
        #expect(layout.side == 14 && layout.top == 52 && layout.dockTop == 140 && layout.middle == 422)
        #expect(layout.panel == .sheet)
    }

    @Test func tablet() {
        let wide = PlayerLayout(size: CGSize(width: 1194, height: 834), safe: .init(top: 24, bottom: 20))
        #expect(wide.isBig && wide.side == 34 && wide.top == 30 && wide.dockGap == 26 && wide.panel == .card)
        let upright = PlayerLayout(size: CGSize(width: 834, height: 1194), safe: .init(top: 24, bottom: 20))
        #expect(wide.tallestCard == 834 - 2 * (wide.dockTop + 10))
        #expect(PlayerLayout(size: CGSize(width: 900, height: 720)).tallestCard >= 390)
        #expect(upright.isTall && !upright.isCompact && upright.hasWords && upright.top == 34)
    }

    /// Back and forward are where the thumbs are, and never lie over play.
    @Test(arguments: [(320.0, 568.0), (393, 852), (852, 393), (1194, 834), (834, 1194), (1366, 1024), (600, 400)])
    func theButtonsInTheMiddle(width: Double, height: Double) {
        let layout = PlayerLayout(size: CGSize(width: width, height: height))
        let back = width / 2 - layout.play / 2 - layout.middleGap - layout.skip / 2
        #expect(abs(back / width - 0.22) < 0.001)
        #expect(layout.middleGap >= 16)
    }

    @Test func smallWindowWithoutCamera() { #expect(PlayerLayout(size: CGSize(width: 600, height: 400)).side == 20) }
}

@Suite struct SubtitleAreaTests {
    @Test func theShadeLeavesTheBlackAlone() {
        let upright = CGSize(width: 390, height: 844)
        #expect(SubtitleArea.shade(shape: 16.0 / 9, in: upright, fills: false) == 220)
        #expect(SubtitleArea.shade(shape: 16.0 / 9, in: upright, fills: true) == 844)
        #expect(SubtitleArea.shade(shape: 16.0 / 9, in: CGSize(width: 844, height: 390), fills: false) == 390)
    }

    @Test func linesDoNotStandHalfOnThePicture() {
        let pad = CGSize(width: 1210, height: 834), phone = CGSize(width: 844, height: 390)
        func edge(_ shape: Double, _ size: CGSize, _ place: SubtitleLook.Place = .init(), fills: Bool = false) -> Int {
            SubtitleArea.edge(shape: shape, in: size, place: place, fills: fills)
        }
        // A series leaves 9 hundredths of black on an iPad, and with the players' own margin of 4 the lines end just above.
        #expect(edge(16.0 / 9, pad) == 8 && edge(2, pad) == 12)
        // The black under a wide film has room for two lines, and a phone on its side has none below the picture.
        #expect(edge(2.39, pad) == 0 && edge(16.0 / 9, phone) == 0 && edge(4.0 / 3, pad) == 0)
        #expect(edge(2.39, pad, .init(scale: 1.6)) > 0)
        #expect(edge(16.0 / 9, pad, .init(up: 10)) == 0 && edge(16.0 / 9, pad, fills: true) == 0)
        #expect(edge(16.0 / 9, CGSize(width: 834, height: 1210)) == 0 && SubtitleArea.edge(shape: nil, in: pad, place: .init(), fills: false) == 0)
    }

    private let phone = CGSize(width: 390, height: 844), tablet = CGSize(width: 834, height: 1194)

    @Test(arguments: [(4.0 / 3, 1.0), (16.0 / 9, 1), (16.0 / 9, 2), (2.39, 1), (2.39, 2)])
    func isUnderThePictureAndAboveTheDock(shape: Double, scale: Double) {
        for (size, below) in [(phone, 34.0), (tablet, 20)] {
            let area = SubtitleArea.canvas(shape: shape, in: size, below: below, place: .init(scale: scale), fills: false)
            let picture = size.width / shape, dock = PlayerLayout(size: size, safe: .init(bottom: below)).dockTop
            #expect(area.midY == size.height / 2)
            #expect(area.maxY > size.height / 2 + picture / 2)
            #expect(area.maxY < size.height - dock)
        }
    }

    /// Rather below the controls, which go away again, than on the picture.
    @Test func hugeSubtitlesGetAllTheBlack() {
        #expect(SubtitleArea.canvas(shape: 4.0 / 3, in: tablet, below: 20, place: .init(scale: 2), fills: false).maxY == tablet.height)
    }

    /// What libass makes of four lines, with the margins of MPVSubtitleStyle.
    @Test func fourLinesStayOffThePicture() {
        for size in [phone, tablet] {
            let area = SubtitleArea.canvas(shape: 16.0 / 9, in: size, below: 20, place: .init(scale: 1), fills: false), picture = size.width * 9 / 16
            let lowest = area.minY + area.height * 0.96 - picture * 28 / 720
            #expect(lowest - 4 * picture * 52 / 720 > size.height / 2 + picture / 2)
        }
    }

    @Test func otherwiseTheWholeView() {
        let whole = CGRect(origin: .zero, size: phone)
        #expect(SubtitleArea.canvas(shape: nil, in: phone, below: 34, place: .init(scale: 1), fills: false) == whole)
        #expect(SubtitleArea.canvas(shape: 1.78, in: phone, below: 34, place: .init(scale: 1), fills: true) == whole)
        #expect(SubtitleArea.canvas(shape: 0.4, in: phone, below: 34, place: .init(scale: 1), fills: false) == whole)
        let side = CGSize(width: 844, height: 390)
        #expect(SubtitleArea.canvas(shape: 1.78, in: side, below: 21, place: .init(scale: 1), fills: false) == CGRect(origin: .zero, size: side))
    }
}

@Suite struct TimelinePlaceTests {
    @Test func places() {
        #expect(TimelinePlace.part(50, of: 200) == 0.25)
        #expect(TimelinePlace.part(300, of: 200) == 1)
        #expect(TimelinePlace.part(50, of: 0) == 0)
        #expect(TimelinePlace.part(.nan, of: 200) == 0)
        #expect(TimelinePlace.time(at: 50, width: 200, duration: 1000) == 250)
        #expect(TimelinePlace.time(at: -9, width: 200, duration: 1000) == 0)
        #expect(TimelinePlace.time(at: 900, width: 200, duration: 1000) == 1000)
        #expect(TimelinePlace.time(at: 9, width: 0, duration: 1000) == 0)
    }

    @Test func staysNearTheStart() {
        #expect(TimelinePlace.stays(from: 1000, to: 1010, duration: 1000 * 3))
        #expect(!TimelinePlace.stays(from: 1000, to: 1100, duration: 1000 * 3))
    }

    @Test func end() {
        let now = Date(timeIntervalSinceReferenceDate: 0)
        #expect(TimelinePlace.end(from: now, time: 100, duration: 700, speed: 1.5) == now.addingTimeInterval(400))
        #expect(TimelinePlace.end(from: now, time: 800, duration: 700, speed: 1) == now)
        #expect(TimelinePlace.end(from: now, time: 0, duration: 0, speed: 1) == nil)
    }
}

@Suite struct PlayerWordsTests {
    @Test func tracks() {
        #expect(PlayerWords.parts(of: "English, Dolby Atmos, 7.1") == ("English", ", Dolby Atmos, 7.1"))
        #expect(PlayerWords.parts(of: "Commentary") == ("Commentary", ""))
    }

    @Test(arguments: [("S1 E2, Night Shift", "S1:E2 “Night Shift”", "Season 1, episode 2: Night Shift"), ("S12 E3", "S12:E3", "Season 12, episode 3"),
                      ("E7, Seven, or Eight", "E7 “Seven, or Eight”", "Episode 7: Seven, or Eight"), ("Extended, 2025", "Extended, 2025", "Extended, 2025"),
                      ("S3 E12, South End", "S3:E12 “South End”", "Season 3, episode 12: South End")])
    func episodes(detail: String, short: String, spelled: String) {
        #expect(PlayerWords.episode(detail) == short)
        #expect(PlayerWords.spelled(detail) == spelled)
    }

    @Test func whichPlayer() {
        #expect(PlayerWords.now(player: nil, range: nil, sound: nil, pick: .automatic) == nil)
        #expect(PlayerWords.now(player: "Apple’s", range: "Dolby Vision 8", sound: "Dolby Atmos", pick: .automatic)
            == "Playing in Apple’s player, for Dolby Vision and Dolby Atmos.")
        #expect(PlayerWords.now(player: "Apple’s", range: "SDR", sound: "DTS:X", pick: .automatic) == "Playing in Apple’s player, for DTS:X.")
        #expect(PlayerWords.now(player: "Apple’s", range: "HDR10", sound: "AC3", pick: .automatic) == "Playing in Apple’s player, for HDR.")
        #expect(PlayerWords.now(player: "Apple’s", range: "SDR", sound: "AC3", pick: .automatic) == "Playing in Apple’s player.")
        #expect(PlayerWords.now(player: "mpv", range: "HDR10", sound: nil, pick: .apple)
            == "Playing in mpv, because Apple’s player can’t play this film.")
        #expect(PlayerWords.now(player: "mpv", range: nil, sound: nil, pick: .mpv) == "Playing in mpv, because you chose it.")
        #expect(PlayerWords.now(player: "mpv", range: "SDR", sound: nil, pick: .automatic, isLent: true)
            == "Playing in mpv, for a shader or a sound option that Apple’s player can’t do.")
    }

    @Test func thePicturesButton() {
        #expect(PlayerWords.picture(PictureLook(), usual: .plain) == "Original")
        #expect(PlayerWords.picture(PictureLook(), usual: .anime) == PicturePreset.anime.name)
        var look = PictureLook()
        look.reducesNoise = true
        #expect(PlayerWords.picture(look, usual: .plain) == "Adjusted")
    }

    @Test func whatASavedPictureIsCalled() {
        #expect(PlayerModel.pictureName("Dune: Part/Two", at: 3723) == "Dune  Part Two, 1.02.03.png")
    }

    @Test func failures() {
        #expect(PlayerWords.failure("It broke.", at: 1104, hasMore: true)
            == "It broke. Your place at 18:24 is saved. Another source carries on from there.")
        #expect(PlayerWords.failure("It broke.", at: 0, hasMore: true) == "It broke. Another source may work.")
        #expect(PlayerWords.failure("It broke.", at: 1104, hasMore: false) == "It broke. Your place at 18:24 is saved.")
        #expect(PlayerWords.failure("It broke.", at: 3, hasMore: false) == "It broke.")
    }
}
