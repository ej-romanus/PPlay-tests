import CoreGraphics
import Foundation
import ImageIO
import os
import SwiftUI
import Testing
import UniformTypeIdentifiers
@testable import PPlay

struct PicturesTests {
    private let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
    private let address = URL(string: "https://films.example/poster.jpg")!

    /// A poster in one colour.
    fileprivate static func poster(_ tone: Tone, width: Int = 480, height: Int = 720) -> Data {
        let canvas = Cut.canvas(width, height, isWhole: true)!
        canvas.setFillColor(red: Double(tone.red) / 255, green: Double(tone.green) / 255, blue: Double(tone.blue) / 255, alpha: 1)
        canvas.fill(CGRect(x: 0, y: 0, width: width, height: height))
        let data = NSMutableData()
        let target = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil)!
        CGImageDestinationAddImage(target, canvas.makeImage()!, nil)
        CGImageDestinationFinalize(target)
        return data as Data
    }

    /// Red, green, blue and how much is there, from 0 to 255, counted from the upper left.
    fileprivate func pixel(_ picture: CGImage, _ x: Int, _ y: Int) -> [UInt8] {
        var pixel = [UInt8](repeating: 0, count: 4)
        let canvas = CGContext(data: &pixel, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                               bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        canvas.draw(picture, in: CGRect(x: -x, y: y - picture.height + 1, width: picture.width, height: picture.height))
        return pixel
    }

    @Test func aPictureIsFetchedAndMadeOnceHoweverManyAsk() async throws {
        let asked = OSAllocatedUnfairLock(initialState: 0)
        let pictures = Pictures(folder: folder) { _ in
            asked.withLock { $0 += 1 }
            try await Task.sleep(for: .milliseconds(500))      // a busy device asks late
            return Self.poster(Tone("#2F6FB0"))
        }
        let small = Cut(size: CGSize(width: 116, height: 174), scale: 3, corner: 8), large = Cut(size: CGSize(width: 148, height: 222), scale: 2)
        #expect(pictures.ready(address, small) == nil)
        async let one = pictures.picture(address, small)
        async let two = pictures.picture(address, small)
        async let other = pictures.picture(address, large)
        let found = await (one, two, other)
        #expect(found.0 != nil && found.0 === found.1)
        #expect(found.0?.width == 348 && found.0?.height == 522)
        #expect(found.2?.width == 296 && found.2?.height == 444)
        #expect(asked.withLock { $0 } == 1)
        #expect(pictures.ready(address, small) === found.0)
        #expect(pictures.ready(nil, small) == nil)
    }

    @Test func aPictureThatNobodyWaitsForStops() async throws {
        let started = OSAllocatedUnfairLock(initialState: 0), stopped = OSAllocatedUnfairLock(initialState: 0)
        let pictures = Pictures(folder: folder) { _ in
            started.withLock { $0 += 1 }
            do { try await Task.sleep(for: .milliseconds(300)) } catch {
                stopped.withLock { $0 += 1 }
                throw error
            }
            return Self.poster(Tone("#2F6FB0"))
        }
        let cut = Cut(size: CGSize(width: 116, height: 174), scale: 2)
        let one = Task { await pictures.picture(address, cut) }, two = Task { await pictures.picture(address, cut) }
        while started.withLock({ $0 }) == 0 { try await Task.sleep(for: .milliseconds(5)) }
        try await Task.sleep(for: .milliseconds(50))        // both wait now
        one.cancel()
        #expect(await two.value != nil)
        #expect(stopped.withLock { $0 } == 0)

        let other = URL(string: "https://pictures.example/other.jpg")!, alone = Task { await pictures.picture(other, cut) }
        while started.withLock({ $0 }) == 1 { try await Task.sleep(for: .milliseconds(5)) }
        alone.cancel()
        #expect(await alone.value == nil)
        #expect(stopped.withLock { $0 } == 1)
        // It can be asked for again.
        #expect(await pictures.picture(other, cut) != nil)
    }

    /// How many pictures are on disk.
    private var stored: Int { ((try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []).filter { $0.hasSuffix(".heic") }.count }

    private func wait(_ what: Comment, until done: () async -> Bool) async throws {
        for _ in 0..<300 {
            if await done() { return }
            try await Task.sleep(for: .milliseconds(50))
        }
        Issue.record(what)
    }

    @Test func whatWasScrolledAwayIsNotReadAnyMore() async throws {
        let cut = Cut(size: CGSize(width: 40, height: 60), scale: 1), addresses = (0..<12).map { URL(string: "https://films.example/\($0).jpg")! }
        let first = Pictures(folder: folder) { _ in Self.poster(Tone("#2F6FB0"), width: 40, height: 60) }
        for address in addresses { #expect(await first.picture(address, cut) != nil) }
        try await wait("They weren't stored") { stored == addresses.count }

        let asked = OSAllocatedUnfairLock(initialState: 0), gate = DispatchSemaphore(value: 0)
        let pictures = Pictures(folder: folder) { _ in
            asked.withLock { $0 += 1 }
            throw URLError(.notConnectedToInternet)
        }
        // Every place is taken, as after a quick flick.
        for _ in 0..<3 { pictures.add(.veryHigh) { gate.wait() } }
        let asking = addresses.map { address in Task { await pictures.picture(address, cut) } }
        try await Task.sleep(for: .milliseconds(200))
        for one in asking.dropLast(3) { one.cancel() }
        for _ in 0..<3 { gate.signal() }
        for one in asking.dropLast(3) { #expect(await one.value == nil) }
        for one in asking.suffix(3) { #expect(await one.value != nil) }
        #expect(asked.withLock { $0 } == 0)
        // It can be asked for again.
        #expect(await pictures.picture(addresses[0], cut) != nil)
    }

    @Test func whatComesNextIsReadyBeforeItIsLookedAt() async {
        let pictures = Pictures(folder: folder) { _ in Self.poster(Tone("#2F6FB0"), width: 40, height: 60) }
        let cut = Cut(size: CGSize(width: 40, height: 60), scale: 1), addresses = (0..<4).map { URL(string: "https://films.example/\($0).jpg")! }
        await pictures.ahead(addresses, cut)
        #expect(addresses.allSatisfy { pictures.ready($0, cut) != nil })
    }

    @Test func onlyUprightPicturesAreAskedForTheirColour() async throws {
        let pictures = Pictures(folder: folder) { _ in Self.poster(Tone("#2F6FB0")) }
        let wide = URL(string: "https://films.example/still.jpg")!
        #expect(await pictures.picture(wide, Cut(size: CGSize(width: 212, height: 119), scale: 2)) != nil)
        #expect(await pictures.picture(address, Cut(size: CGSize(width: 116, height: 174), scale: 2)) != nil)
        try await wait("The poster has no colour") { pictures.isTinted(address) }
        #expect(!pictures.isTinted(wide))
        // Whoever asks gets it all the same.
        #expect(await pictures.tint(of: wide) == pictures.knownTint(of: address))
    }

    #if DEBUG
    @Test func theMemoryKnowsHowMuchIsInIt() async throws {
        let pictures = Pictures(folder: folder) { _ in Self.poster(Tone("#2F6FB0")) }
        #expect(pictures.bytesInMemory == 0)
        let picture = try #require(await pictures.picture(address, Cut(size: CGSize(width: 116, height: 174), scale: 2)))
        #expect(pictures.bytesInMemory == picture.bytesPerRow * picture.height)
        pictures.forget()
        try await wait("It still counts what is gone") { pictures.bytesInMemory == 0 }
    }
    #endif

    @Test func cornersAreCutOutAndTheRestIsThere() async throws {
        let pictures = Pictures(folder: folder) { _ in Self.poster(Tone("#C08040")) }
        for cut in [Cut(size: CGSize(width: 100, height: 150), scale: 2, corner: 12), Cut(size: CGSize(width: 100, height: 150), scale: 2, notch: 9)] {
            let picture = try #require(await pictures.picture(address, cut))
            for (x, y) in [(0, 0), (199, 0), (0, 299), (199, 299)] { #expect(pixel(picture, x, y)[3] < 60) }
            #expect(pixel(picture, 100, 150) == [192, 128, 64, 255])
            #expect(pixel(picture, 100, 1)[3] == 255)
        }
    }

    @Test func theBorderLiesInsideThePicture() async throws {
        let pictures = Pictures(folder: folder) { _ in Self.poster(.black) }
        let cut = Cut(size: CGSize(width: 100, height: 150), scale: 2, corner: 6, border: Theme.Border(width: 2, tone: Tone("#FFF3DC")))
        let picture = try #require(await pictures.picture(address, cut))
        #expect(pixel(picture, 1, 150) == [255, 243, 220, 255])
        #expect(pixel(picture, 6, 150) == [0, 0, 0, 255])
    }

    @Test func aDarkPosterHasAnEdgeOnADarkPage() async throws {
        let pictures = Pictures(folder: folder) { _ in Self.poster(.black) }
        let cut = Cut(poster: CGSize(width: 100, height: 150), scale: 2, theme: Theme(.blackout))
        let picture = try #require(await pictures.picture(address, cut)), edge = pixel(picture, 0, 150)
        #expect((20...32).contains(edge[0]) && edge[3] == 255)
        #expect(pixel(picture, 1, 150) == [0, 0, 0, 255])
        // Drive-in's frame is a thicker one, and Ticket stub's paper needs none.
        #expect(Cut(poster: cut.size, scale: 2, theme: Theme(.drivein)).border == Theme(.drivein).posterBorder)
        #expect(Cut(poster: cut.size, scale: 2, theme: Theme(.ticket)).border == nil)
        var bolder = cut
        bolder.border?.tone.opacity = 0.2
        #expect(bolder.key != cut.key)
    }

    @Test func whatWasMadeComesBackWithoutAsking() async throws {
        let cut = Cut(size: CGSize(width: 116, height: 174), scale: 2, corner: 8)
        let first = Pictures(folder: folder) { _ in Self.poster(Tone("#2F6FB0")) }
        #expect(await first.picture(address, cut) != nil)
        let tint = try #require(await first.tint(of: address))
        #expect(tint.blue > tint.red)
        // It writes a moment later, and on a busy Mac later still.
        var second: Pictures
        var tries = 0
        repeat {
            try await Task.sleep(for: .milliseconds(500))
            second = Pictures(folder: folder) { _ in throw URLError(.notConnectedToInternet) }
            tries += 1
        } while (second.knownTint(of: address) == nil || stored == 0) && tries < 30
        #expect(second.knownTint(of: address) == tint)
        let picture = try #require(await second.picture(address, cut))
        #expect(picture.width == 232)
        #expect(pixel(picture, 0, 0)[3] < 60)
    }

    /// Bars on an empty picture of 800 by 300, in the place of letters.
    private static func lettering(_ tone: Tone, isWhole: Bool = false) -> Data {
        let canvas = Cut.canvas(800, 300, isWhole: false)!
        canvas.setFillColor(red: Double(tone.red) / 255, green: Double(tone.green) / 255, blue: Double(tone.blue) / 255, alpha: 1)
        if isWhole { canvas.fill(CGRect(x: 0, y: 0, width: 800, height: 300)) }
        else { for bar in 0..<10 { canvas.fill(CGRect(x: 200 + bar * 40, y: 100, width: 20, height: 100)) } }
        let data = NSMutableData()
        let target = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil)!
        CGImageDestinationAddImage(target, canvas.makeImage()!, nil)
        CGImageDestinationFinalize(target)
        return data as Data
    }

    @Test func letteringLosesTheEmptyRoomAroundItAndFillsItsBox() async throws {
        let pictures = Pictures(folder: folder) { _ in Self.lettering(Tone("#E0B040")) }
        let logo = try #require(await pictures.picture(address, Cut(size: CGSize(width: 200, height: 150), scale: 2, isLogo: true)))
        // The bars are 380 by 100.
        #expect(logo.width == 400 && (100...112).contains(logo.height))
        #expect(pixel(logo, 12, 50) == [224, 176, 64, 255])
        #expect(pixel(logo, 32, 50)[3] == 0)
        // It isn't made much larger than it is.
        let large = try #require(await pictures.picture(address, Cut(size: CGSize(width: 900, height: 900), scale: 2, isLogo: true)))
        #expect((600...630).contains(large.width))
    }

    @Test func darkLetteringTurnsWhite() async throws {
        let logo = try #require(await Pictures(folder: folder) { _ in Self.lettering(Tone("#0E1628")) }
            .picture(address, Cut(size: CGSize(width: 200, height: 150), scale: 2, isLogo: true)))
        #expect(pixel(logo, 12, 50) == [255, 255, 255, 255])
        #expect(pixel(logo, 32, 50)[3] == 0)
    }

    @Test func aPictureWithABackgroundIsNoLettering() async {
        let cut = Cut(size: CGSize(width: 200, height: 150), scale: 2, isLogo: true)
        #expect(await Pictures(folder: folder) { _ in Self.lettering(.black, isWhole: true) }.picture(address, cut) == nil)
        #expect(await Pictures(folder: folder) { _ in Self.poster(Tone("#2F6FB0")) }.picture(address, cut) == nil)
        #expect(TitleLettering.look(at: [UInt8](repeating: 0, count: 400), width: 10) == nil)
        #expect(TitleLettering.look(at: [], width: 0) == nil)
    }

    @Test func aBrokenAnswerIsNoPicture() async {
        let cut = Cut(size: CGSize(width: 10, height: 10), scale: 1)
        #expect(await Pictures(folder: folder) { _ in Data("<html>".utf8) }.picture(address, cut) == nil)
        #expect(await Pictures(folder: folder) { _ in throw URLError(.timedOut) }.picture(address, cut) == nil)
        #expect(await Pictures(folder: folder) { _ in throw URLError(.timedOut) }.tint(of: address) == nil)
    }

    @Test func aWidePictureKeepsThePartThatWasAskedFor() async throws {
        // The left half is red, the right one blue.
        let canvas = Cut.canvas(200, 100, isWhole: true)!
        canvas.setFillColor(red: 1, green: 0, blue: 0, alpha: 1)
        canvas.fill(CGRect(x: 0, y: 0, width: 100, height: 100))
        canvas.setFillColor(red: 0, green: 0, blue: 1, alpha: 1)
        canvas.fill(CGRect(x: 100, y: 0, width: 100, height: 100))
        let data = NSMutableData()
        let target = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil)!
        CGImageDestinationAddImage(target, canvas.makeImage()!, nil)
        CGImageDestinationFinalize(target)
        let source = try #require(CGImageSourceCreateWithData(data as CFData, nil))
        let left = try #require(Cut(size: CGSize(width: 50, height: 100), scale: 1, anchor: CGPoint(x: 0, y: 0.5)).make(from: source))
        let right = try #require(Cut(size: CGSize(width: 50, height: 100), scale: 1, anchor: CGPoint(x: 1, y: 0.5)).make(from: source))
        #expect(pixel(left, 25, 50) == [255, 0, 0, 255])
        #expect(pixel(right, 25, 50) == [0, 0, 255, 255])
    }
}

#if os(iOS) && DEBUG
/// The system takes the store's memory back whenever it likes, also while a page is open.
@MainActor struct ShownPicturesTests {
    @Test func whatIsOnScreenStaysWhenTheStoreLetsGoOfIt() async throws {
        let file = URL.temporaryDirectory.appending(path: "\(UUID().uuidString).png"), size = CGSize(width: 100, height: 150)
        try PicturesTests.poster(Tone("#2F6FB0")).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        // It is there from the first moment, as on the way back to a page.
        #expect(await Pictures.shared.picture(file, Artwork.cut(size, .plain, scale: 2, Theme(.cinema))) != nil)
        func page(_ theme: Theme.Name) -> AnyView {
            AnyView(Artwork(address: file, size: size).environment(\.theme, Theme(theme)).environment(\.displayScale, 2).ignoresSafeArea())
        }
        let window = UIWindow(windowScene: try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first))
        window.frame = CGRect(origin: .zero, size: size)
        let host = UIHostingController(rootView: page(.cinema))
        window.rootViewController = host
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        func middle() throws -> [UInt8] {
            let format = UIGraphicsImageRendererFormat()
            format.scale = 1
            let image = UIGraphicsImageRenderer(size: size, format: format).image { _ in host.view.drawHierarchy(in: host.view.bounds, afterScreenUpdates: true) }
            return PicturesTests().pixel(try #require(image.cgImage), 50, 75)
        }
        func isBlue(_ pixel: [UInt8]) -> Bool { pixel[2] > 150 && pixel[0] < 80 }
        try await Task.sleep(for: .milliseconds(500))
        let before = try middle()
        #expect(isBlue(before))
        Pictures.shared.forget()
        host.rootView = page(.blackout)
        host.view.layoutIfNeeded()
        let after = try middle()
        #expect(isBlue(after), "The picture went with the store's memory")
    }
}
#endif
