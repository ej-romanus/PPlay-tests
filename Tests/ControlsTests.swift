import QuartzCore
import Testing
@testable import PPlay

@Suite struct PlayerLayoutTests {
    @Test func phoneOnItsSide() {
        let layout = PlayerLayout(size: CGSize(width: 844, height: 390), safe: .init(leading: 47, bottom: 21, trailing: 47))
        #expect(!layout.isBig && !layout.isTall && layout.hasWords)
        #expect(layout.side == 51 && layout.top == 16 && layout.dockTop == 112 && abs(layout.middle - 179.4) < 0.01)
        #expect(layout.panel == .card && layout.isLow && layout.stacksPanels)
    }

    @Test func phoneUpright() {
        let layout = PlayerLayout(size: CGSize(width: 390, height: 844), safe: .init(top: 47, bottom: 34))
        #expect(layout.isCompact && !layout.hasWords)
        #expect(layout.side == 14 && layout.top == 52 && layout.dockTop == 140 && layout.middle == 422)
        #expect(layout.panel == .sheet)
    }

    @Test func tablet() {
        let wide = PlayerLayout(size: CGSize(width: 1194, height: 834), safe: .init(top: 24, bottom: 20))
        #expect(wide.isBig && !wide.isLow && wide.side == 34 && wide.top == 30 && wide.dockGap == 26 && wide.panel == .card)
        let upright = PlayerLayout(size: CGSize(width: 834, height: 1194), safe: .init(top: 24, bottom: 20))
        #expect(upright.panel == .sheet && !upright.stacksPanels)
        #expect(upright.isTall && !upright.isCompact && upright.hasWords && upright.top == 34)
    }

    /// A card at the side leaves most of a wide film in sight, and the title, the dock and a Mac's window buttons too where there is room.
    @Test(arguments: [(1194.0, 834.0, 24.0), (1366, 1024, 24), (1280, 674, 40), (1512, 865, 40), (1000, 620, 40), (1024, 768, 24)])
    func cardsStandBesideTheFilm(width: Double, height: Double, top: Double) {
        let layout = PlayerLayout(size: CGSize(width: width, height: height), safe: .init(top: top))
        #expect(layout.panel == .card && layout.cardLeavesBars)
        #expect(layout.cardWidth() >= 340 && (layout.cardWidth() + layout.side) / width < 0.41)
        #expect(layout.tallestCard >= 360)
        #expect(layout.cardGap > layout.dockTop && layout.size.height - layout.cardGap - layout.tallestCard >= layout.top + 50)
    }

    /// There it takes the height of the screen, or it would have room for three lines.
    @Test(arguments: [(844.0, 390.0, 47.0), (667, 375, 0), (956, 440, 62), (800, 500, 0)])
    func cardsOnALowScreenTakeItsHeight(width: Double, height: Double, side: Double) {
        let layout = PlayerLayout(size: CGSize(width: width, height: height), safe: .init(leading: side, bottom: 21, trailing: side))
        #expect(layout.panel == .card && !layout.cardLeavesBars)
        #expect(layout.tallestCard + layout.cardGap + 16 == height && layout.tallestCard > 330)
        #expect(layout.cardWidth() <= width / 2 + 10)
    }

    /// On an upright screen the film goes up, and the sheet ends below it.
    @Test(arguments: [(390.0, 844.0, 47.0), (440, 956, 62), (834, 1194, 24), (800, 865, 40)])
    func sheetsStandBelowTheFilm(width: Double, height: Double, top: Double) {
        var layout = PlayerLayout(size: CGSize(width: width, height: height), safe: .init(top: top))
        #expect(layout.filmGoesUp == 0, "nobody knows yet how high it is")
        layout.picture = width * 9 / 16
        let film = (height - layout.picture) / 2 - layout.filmGoesUp
        #expect(abs(film - top) < 0.01)
        #expect(layout.tallestSheet >= 340 && film + layout.picture < height - layout.tallestSheet)
        #expect(layout.tracksHeight <= layout.tallestSheet)
        // One that fills the screen stays where it is.
        layout.picture = height
        #expect(layout.filmGoesUp == 0 && layout.tallestSheet >= min(390, height / 2))
    }

    /// Or the field would leave the screen.
    @Test func thePanelStaysAboveTheKeyboard() {
        var phone = PlayerLayout(size: CGSize(width: 390, height: 844), safe: .init(top: 47, bottom: 336))
        phone.picture = 220
        #expect(phone.tallestSheet == 844 - 47 - 20)
        let tablet = PlayerLayout(size: CGSize(width: 1194, height: 834), safe: .init(top: 24, bottom: 400))
        #expect(!tablet.cardLeavesBars && tablet.cardGap == 400 && tablet.tallestCard == 418)
    }

    /// Back and forward are where the thumbs are, and never lie over play.
    @Test(arguments: [(320.0, 568.0), (393, 852), (852, 393), (1194, 834), (834, 1194), (1366, 1024), (600, 400)])
    func theButtonsInTheMiddle(width: Double, height: Double) {
        let layout = PlayerLayout(size: CGSize(width: width, height: height))
        let back = width / 2 - layout.play / 2 - layout.middleGap - layout.skip / 2
        #expect(abs(back / width - 0.22) < 0.001)
        #expect(layout.middleGap >= 16)
        // By itself it stands in the same place.
        #expect(abs(layout.skipPlace(-1) - back) < 0.001)
        #expect(abs(layout.skipPlace(1) - (width - back)) < 0.001)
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

    /// It is upright on the screen, however the picture was turned.
    @Test func theShadeStaysUpright() {
        let shade = FilmShade(stops: [], shape: 16.0 / 9), wide = CGRect(x: 0, y: 0, width: 800, height: 400), tall = CGRect(x: 0, y: 0, width: 400, height: 800)
        func turned(_ turns: Int, in bounds: CGRect) -> (frame: CGRect, start: CGPoint, end: CGPoint) {
            var shade = shade
            shade.turns = turns
            return shade.place(in: bounds)
        }
        func ends(_ turns: Int, in bounds: CGRect) -> [CGPoint] { [turned(turns, in: bounds).start, turned(turns, in: bounds).end] }
        let top = CGPoint(x: 0.5, y: 0), bottom = CGPoint(x: 0.5, y: 1), left = CGPoint(x: 0, y: 0.5), right = CGPoint(x: 1, y: 0.5)
        #expect(turned(0, in: wide).frame == wide && turned(1, in: tall).frame == tall)
        #expect(ends(0, in: wide) == [top, bottom])
        #expect(ends(2, in: wide) == [bottom, top])
        // Turned to the left, the right side of the view is at the top of the screen.
        #expect(ends(1, in: tall) == [right, left])
        #expect(ends(3, in: tall) == [left, right])
        // Upright, only the picture gets it, with the colours it has there.
        let part = turned(0, in: tall)
        #expect(part.frame == CGRect(x: 0, y: 287.5, width: 400, height: 225))
        #expect(abs(part.start.y * 225 + 287.5) < 0.01 && abs(part.end.y * 225 + 287.5 - 800) < 0.01)
    }

    /// Nobody can judge colours through a shade.
    @Test func theFilmIsBrightWhereItIsLookedAt() {
        let shade = FilmShade(stops: Theme(.cinema).scrim, shape: 2), ends = shade.atEnds.stops
        #expect(shade.stops.contains { $0.at > 0.2 && $0.at < 0.7 && $0.tone.opacity > 0 })
        #expect(ends.map(\.at) == shade.stops.map(\.at) && ends.first == shade.stops.first && ends.last == shade.stops.last)
        #expect(ends.dropFirst().dropLast().allSatisfy { $0.tone.opacity == 0 })
    }

    @Test @MainActor func theShadeIsBelowTheSubtitles() throws {
        let view = LayerView(frame: CGRect(x: 0, y: 0, width: 80, height: 40)), film = CALayer(), top = CALayer()
        (film.frame, film.backgroundColor) = (view.bounds, CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
        (top.frame, top.backgroundColor) = (CGRect(x: 0, y: 0, width: 20, height: 10), CGColor(srgbRed: 1, green: 0, blue: 0, alpha: 1))
        view.canvas.addSublayer(film)
        // Black at the top, nothing at the bottom.
        let shade = FilmShade(stops: [.init(tone: .black, at: 0), .init(tone: .black.opacity(0), at: 1)], shape: 2)
        view.shade.show(shade, in: view.canvas, animated: false)
        #expect(view.shade.zPosition > film.zPosition && view.shade.zPosition < FilmShadeLayer.aboveIt)
        // It says where the top is, because either end of the bytes can be that. Drawing into a picture ignores `zPosition`, so it is added last.
        view.canvas.addSublayer(top)
        let context = try #require(CGContext(data: nil, width: 80, height: 40, bitsPerComponent: 8, bytesPerRow: 320, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                             bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        view.canvas.render(in: context)
        let bytes = try #require(context.data).assumingMemoryBound(to: UInt8.self)
        func dot(_ x: Int, _ y: Int) -> [UInt8] { (0..<3).map { bytes[y * 320 + x * 4 + $0] } }
        let isFlipped = dot(5, 38) == [255, 0, 0], high = isFlipped ? 38 : 1, low = isFlipped ? 1 : 38
        #expect(dot(5, high) == [255, 0, 0])
        #expect(dot(60, high)[1] < 30 && dot(60, low)[1] > 225, "\(dot(60, high)) \(dot(60, low))")
        view.shade.show(nil, in: view.canvas, animated: false)
        #expect(view.shade.opacity == 0)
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

    /// On an upright iPhone the picture is so low that letters made for it would be 10 points.
    @Test func lettersCanBeReadOnAnUprightPhone() {
        let phone = CGSize(width: 402, height: 874)
        for shape in [16.0 / 9, 2.39] {
            let scale = SubtitleArea.enlarges(shape: shape, in: phone, fills: false)
            let letters = SubtitleSample.letters(picture: SubtitleArea.picture(shape: shape, in: phone, fills: false), scale: scale)
            #expect(scale > 1 && abs(letters - SubtitleArea.leastLetters) < 0.5, "\(shape): \(letters)")
        }
        for size in [CGSize(width: 874, height: 402), CGSize(width: 1210, height: 834), CGSize(width: 834, height: 1210)] {
            #expect(SubtitleArea.enlarges(shape: 16.0 / 9, in: size, fills: false) == 1, "\(size)")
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
            == "Playing in mpv, because Apple’s player can’t play this one.")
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
        #expect(PlayerModel.pictureName("Dune: Part/Two", at: 3723, as: .png) == "Dune  Part Two, 1.02.03.00.png")
        // The next one of a film with 24 a second.
        #expect(PlayerModel.pictureName("Dune", at: 3723 + 1 / 24, as: .jpeg) == "Dune, 1.02.03.04.jpg")
        #expect(PlayerModel.pictureName("Dune", at: 65.999, as: .heic) == "Dune, 1.05.99.heic")
    }

    @Test func failures() {
        #expect(PlayerWords.failure("It broke.", at: 1104, hasMore: true)
            == "It broke. Your place at 18:24 is saved. Another source can continue from there.")
        #expect(PlayerWords.failure("It broke.", at: 0, hasMore: true) == "It broke. Another source may work.")
        #expect(PlayerWords.failure("It broke.", at: 1104, hasMore: false) == "It broke. Your place at 18:24 is saved.")
        #expect(PlayerWords.failure("It broke.", at: 3, hasMore: false) == "It broke.")
    }
}
