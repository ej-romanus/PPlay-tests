import Foundation
import ImageIO
import Testing
@testable import PPlay

/// What stands beside Play on a title's page, and what waits in the menu.
@MainActor
struct TitleActionTests {
    private func action(_ slot: Int, isOn: Bool = false, isOnItsWay: Bool = false) -> TitleAction {
        TitleAction(name: "A", icon: .eye, isOn: isOn, slot: slot, isOnItsWay: isOnItsWay) {}
    }

    @Test func theLibraryAndTheTrailerAreAlwaysThere() {
        #expect(!action(0).isInMenu)
        #expect(!action(1).isInMenu)
    }

    @Test(arguments: 2...5) func theOthersComeOutOnceTheySaySomething(slot: Int) {
        #expect(action(slot).isInMenu)
        #expect(!action(slot, isOn: true).isInMenu)
        #expect(!action(slot, isOnItsWay: true).isInMenu)
    }
}

/// What large artwork and long stories lose.
@MainActor
struct CutOffTests {
    @Test func wideArtworkLosesNothingAtItsTop() {
        let window = Measures(window: CGSize(width: 1512, height: 948)), size = CGSize(width: window.titleArt.width, height: window.titleHero)
        #expect(window.titleAnchor.y == 0)
        let cut = Cut(size: size, scale: 2, anchor: CGPoint(x: window.titleAnchor.x, y: window.titleAnchor.y))
        #expect(cut.anchor(of: CGSize(width: 1920, height: 1080)).y == 0)
        // The top of a poster is no picture of anyone.
        #expect(cut.anchor(of: CGSize(width: 580, height: 859)).y == 0.4)
        #expect(Cut(size: CGSize(width: 100, height: 150), scale: 2, anchor: CGPoint(x: 0.5, y: 0)).anchor(of: CGSize(width: 580, height: 859)).y == 0)
    }

    @Test func aStoryWithOneLineMoreIsShownWhole() {
        #expect(Synopsis.fits(88, short: 66, lines: 3))
        #expect(!Synopsis.fits(110, short: 66, lines: 3))
        #expect(Synopsis.fits(44, short: 44, lines: 3))
    }
}

/// All of a title's artwork, over its page.
@MainActor
struct WholeArtworkTests {
    private let film = CGSize(width: 1920, height: 1080)

    private func unroll(_ picture: CGSize, in window: CGSize) -> Unroll {
        let measures = Measures(window: window), anchor = CGPoint(x: measures.titleAnchor.x, y: measures.titleAnchor.y)
        return Unroll(of: picture, from: measures.titleArt, anchor: Cut(size: measures.titleArt.size, scale: 1, anchor: anchor).anchor(of: picture), in: measures.artRoom)
    }

    private func isNear(_ a: CGRect, _ b: CGRect) -> Bool {
        abs(a.minX - b.minX) < 0.01 && abs(a.minY - b.minY) < 0.01 && abs(a.width - b.width) < 0.01 && abs(a.height - b.height) < 0.01
    }

    @Test func itOnlyComesOutFromUnderThePageWhereThereIsRoom() {
        let measures = Measures(window: CGSize(width: 1512, height: 982)), way = unroll(film, in: measures.window)
        #expect(way.to.origin == measures.titleArt.origin)
        #expect(way.to.width == measures.titleArt.width)
        #expect(way.to.height > measures.titleArt.height + 100)
        // The picture itself doesn't move at all.
        #expect(isNear(way.at(0).all, way.to))
        #expect(isNear(way.at(0.5).all, way.to))
    }

    @Test(arguments: [CGSize(width: 1900, height: 1050), CGSize(width: 834, height: 1210), CGSize(width: 1210, height: 834), CGSize(width: 393, height: 852), CGSize(width: 852, height: 393)],
          [CGSize(width: 1920, height: 1080), CGSize(width: 580, height: 859)])
    func allOfItIsBetweenTheBarsInItsOwnShape(window: CGSize, picture: CGSize) {
        let room = Measures(window: window).artRoom, way = unroll(picture, in: window)
        #expect(room.insetBy(dx: -0.01, dy: -0.01).contains(way.to))
        #expect(abs(way.to.width / way.to.height - picture.width / picture.height) < 0.001)
        // It begins as the page has it, and what is seen is never more than there is.
        #expect(way.at(0).seen == Measures(window: window).titleArt)
        for part in [0, 0.3, 0.8, 1] {
            let now = way.at(part)
            #expect(now.all.insetBy(dx: -0.01, dy: -0.01).contains(now.seen))
        }
        #expect(isNear(way.at(1).seen, way.to))
        #expect(isNear(way.at(1).all, way.to))
    }

    @Test func thePictureKeepsItsShapeAndIsNeverMadeLarger() throws {
        let data = NSMutableData(), canvas = try #require(Cut.canvas(320, 180, isWhole: true))
        let target = try #require(CGImageDestinationCreateWithData(data, "public.png" as CFString, 1, nil))
        CGImageDestinationAddImage(target, try #require(canvas.makeImage()), nil)
        #expect(CGImageDestinationFinalize(target))
        let source = try #require(CGImageSourceCreateWithData(data, nil))
        let small = try #require(Cut(size: CGSize(width: 80, height: 80), scale: 2, keepsShape: true).make(from: source))
        #expect((small.width, small.height) == (160, 90))
        let large = try #require(Cut(size: CGSize(width: 900, height: 900), scale: 2, keepsShape: true).make(from: source))
        #expect((large.width, large.height) == (320, 180))
        #expect(Cut(size: film, scale: 1, keepsShape: true).key != Cut(size: film, scale: 1).key)
    }
}

/// Artwork that goes over into the page below it.
@MainActor
struct MeltTests {
    @Test func itShowsNearlyAllOfAFilmsArtwork() throws {
        let large = Measures(window: CGSize(width: 1512, height: 982)), high = try #require(large.titleSpread)
        #expect(high == (large.column * 9 / 16).rounded(.down))
        let aside = Measures(window: CGSize(width: 1210, height: 834)), low = try #require(aside.titleSpread)
        #expect(low > aside.titleHero && low <= aside.titleHero + 190)
        #expect(Measures(window: CGSize(width: 800, height: 532)).titleSpread == nil)
        // An upright iPad and a phone show it another way.
        #expect(Measures(window: CGSize(width: 834, height: 1210)).titleSpread == nil)
        #expect(Measures(window: CGSize(width: 393, height: 852)).titleSpread == nil)
        #expect(Measures(window: CGSize(width: 852, height: 393)).titleSpread == nil)
    }

    @Test func onlyDarkThemesWithoutFramesHaveIt() {
        let melting = Theme.Name.allCases.filter { Theme($0).meltsArt }
        #expect(melting == [.cinema, .blackout])
    }

    @Test func thePictureItselfGoesOver() throws {
        let data = NSMutableData(), canvas = try #require(Cut.canvas(160, 90, isWhole: true))
        canvas.setFillColor(red: 1, green: 1, blue: 1, alpha: 1)
        canvas.fill(CGRect(x: 0, y: 0, width: 160, height: 90))
        let target = try #require(CGImageDestinationCreateWithData(data, "public.png" as CFString, 1, nil))
        CGImageDestinationAddImage(target, try #require(canvas.makeImage()), nil)
        #expect(CGImageDestinationFinalize(target))
        let source = try #require(CGImageSourceCreateWithData(data, nil)), cut = Cut(size: CGSize(width: 160, height: 90), scale: 1, melts: true)
        let made = try #require(cut.make(from: source)), pixels = try #require(made.dataProvider?.data as Data?)
        // Blue, green, red and then how much of it there is, from the upper left.
        func alpha(_ x: Int, _ y: Int) -> Double { Double(pixels[y * made.bytesPerRow + x * 4 + 3]) / 255 }
        #expect(alpha(150, 5) > 0.98)
        #expect(alpha(150, 40) > 0.95)
        #expect(alpha(150, 88) < 0.06)
        #expect(alpha(2, 5) < 0.1)
        #expect((0.25...0.45).contains(alpha(60, 5)))
        #expect(cut.key != Cut(size: cut.size, scale: 1).key)
    }
}
