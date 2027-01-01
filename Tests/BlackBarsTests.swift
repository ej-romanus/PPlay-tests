import AVFoundation
import Foundation
import Testing
@testable import PPlay

/// Bars that are part of a film's pictures.
@Suite(.serialized) @MainActor final class BlackBarsTests {
    private static let blu = BlackBars(top: 139.0 / 1080, bottom: 139.0 / 1080)

    /// - Parameter lit: how bright each dot is, of 255.
    private func picture(_ width: Int = 1920, _ height: Int = 1080, isDeep: Bool = false, _ lit: (Int, Int) -> Int) throws -> CVPixelBuffer {
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, width, height, isDeep ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, nil, &made)
        let picture = try #require(made)
        CVPixelBufferLockBaseAddress(picture, [])
        defer { CVPixelBufferUnlockBaseAddress(picture, []) }
        let base = try #require(CVPixelBufferGetBaseAddressOfPlane(picture, 0)), stride = CVPixelBufferGetBytesPerRowOfPlane(picture, 0)
        for y in 0..<height {
            for x in 0..<width {
                if isDeep { (base + y * stride).storeBytes(of: UInt16(lit(x, y) << 8), toByteOffset: x * 2, as: UInt16.self) }
                    else { (base + y * stride).storeBytes(of: UInt8(lit(x, y)), toByteOffset: x, as: UInt8.self) }
            }
        }
        return picture
    }

    @Test(arguments: [false, true]) func barsAreFoundToTheLine(isDeep: Bool) throws {
        let wide = try picture(isDeep: isDeep) { x, y in (138..<942).contains(y) ? 60 + x % 90 : 16 + (x + y) % 3 }
        let bars = try #require(BlackBars(of: wide))
        #expect(bars == Self.blu)
        let film = bars.film(in: CGSize(width: 1920, height: 1080))
        #expect(film.minX == 0 && film.width == 1920 && abs(film.minY - 139) < 0.01 && abs(film.height - 802) < 0.01)
        #expect(bars.hold(in: wide))
        let old = try #require(BlackBars(of: try picture(1280, 720, isDeep: isDeep) { x, _ in (160..<1120).contains(x) ? 90 : 16 }))
        #expect(old == BlackBars(left: 161.0 / 1280, right: 161.0 / 1280))
        #expect(BlackBars(of: try picture(isDeep: isDeep) { _, _ in 70 }) == .nothing)
    }

    @Test func onlyStraightEdgesCount() throws {
        #expect(BlackBars(of: try picture { _, _ in 16 }) == nil, "a black picture")
        #expect(BlackBars(of: try picture { x, y in (700..<1200).contains(x) && (300..<780).contains(y) ? 235 : 16 }) == nil, "a title on black")
        #expect(BlackBars(of: try picture { _, y in y > 300 ? 80 : 16 }) == nil, "a dark sky")
        #expect(BlackBars(of: try picture { x, y in (138..<942).contains(y) ? 60 : (970..<1010).contains(y) && (800..<1100).contains(x) ? 200 : 16 }) == nil, "subtitles in the lower bar")
    }

    @Test func somethingInTheBarsIsNoticed() throws {
        #expect(!Self.blu.hold(in: try picture { _, _ in 70 }))
        #expect(!Self.blu.hold(in: try picture { x, y in (138..<942).contains(y) ? 60 : (970..<1010).contains(y) && (800..<1100).contains(x) ? 200 : 16 }))
        #expect(Self.blu.hold(in: try picture { _, y in (136..<944).contains(y) ? 60 : 17 }))
    }

    @Test func severalPicturesHaveToAgree() {
        var judge = BarsJudge()
        judge.see(Self.blu, at: 0)
        for time in 1...20 { judge.see(BlackBars(top: 0.1 + Double(time % 2) / 20, bottom: 0.1), at: Double(time)) }
        #expect(judge.bars == .nothing)
        for time in 0..<6 { judge.see(Self.blu, at: 30 + Double(time) / 4) }
        #expect(judge.bars == .nothing, "too soon")
        judge.see(nil, at: 31.5)
        judge.see(Self.blu, at: 31.6)
        #expect(judge.bars == Self.blu)
        // A card with a frame of its own before the film.
        judge.giveBack()
        #expect(judge.bars == .nothing && !judge.isDone)
        for time in 0..<100 { judge.see(Self.blu, at: 40 + Double(time)) }
        #expect(judge.bars == .nothing, "sooner than it should trust them again")
        for time in 100..<250 { judge.see(Self.blu, at: 40 + Double(time)) }
        #expect(judge.bars == Self.blu)
        judge.giveBack()
        #expect(judge.bars == .nothing && judge.isDone, "it changes its shape")
    }

    @Test func aFilmWithoutBarsIsSoonLeftAlone() {
        var judge = BarsJudge(), looks = 0
        while !judge.isDone, looks < 5000 { judge.see(.nothing, at: Double(looks) / 4); looks += 1 }
        #expect(judge.isDone && looks < 200)
    }

    @Test func theFilmTakesTheRoom() {
        let film = CGSize(width: 1920, height: 1080), phone = CGRect(x: 0, y: 0, width: 852, height: 393), pad = CGRect(x: 0, y: 0, width: 1210, height: 834)
        let surface = AppleSurface(frame: phone)
        surface.film = film
        #expect(abs(surface.picture(for: film).width - 698.7) < 0.1)
        surface.bars = Self.blu
        // As wide as the phone, and in the middle.
        let whole = surface.picture(for: film)
        #expect(abs(whole.width - 852) < 0.1 && abs(whole.midY - 196.5) < 0.1)
        #expect(surface.video.videoGravity == .resize && abs(surface.video.frame.minY - whole.minY) <= 0.5 && surface.video.frame.minY.rounded() == surface.video.frame.minY)
        // On an iPad it is as wide as the screen anyway.
        surface.frame = pad
        surface.place()
        #expect(!surface.isLarger(without: Self.blu) && surface.video.frame == pad && surface.video.videoGravity == .resizeAspect)
        // Filled, no black is left above and below.
        surface.fills = true
        let filled = surface.picture(for: film)
        #expect(filled.minY + filled.height * Self.blu.top <= 0.01 && filled.maxY - filled.height * Self.blu.bottom >= 833.99 && filled.height > 1100)
        surface.fills = false
        // An old series is nearly as large as the whole iPad.
        surface.bars = BlackBars(left: 0.125, right: 0.125)
        #expect(abs(surface.picture(for: film).height - 834) < 0.1)
        surface.shape = 4 / 3.0
        #expect(surface.picture(for: film).width < 1113, "the viewer's own shape counts")
    }

    /// Apple's player jumps ahead a little when it loses an output while it plays.
    @Test func theFilmIsOnlyLetGoWhileItStandsStill() {
        var plays = true
        let item = AVPlayerItem(url: URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/bars.mp4"))
        let watch = BarsWatch(item, isDeep: false) { plays }
        #expect(item.outputs.isEmpty)
        watch.set(on: true)
        plays = false
        watch.rest()
        #expect(item.outputs.count == 1, "it still looks")
        plays = true
        watch.set(on: false)
        watch.rest()
        #expect(item.outputs.count == 1)
        watch.set(on: true)
        watch.set(on: false)
        #expect(item.outputs.count == 1, "not twice")
        plays = false
        watch.rest()
        #expect(item.outputs.isEmpty)
        watch.set(on: true)
        plays = true
        watch.stop()
        #expect(item.outputs.isEmpty, "the film closes")
    }

    /// The film has bars for seven seconds, fills its picture for two, and has them again.
    @Test func barsGoAndComeBack() async throws {
        let surfaceSize = CGSize(width: 640, height: 280)
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/bars.mp4")
        UserDefaults.standard.register(defaults: ["silent": true])
        let model = PlayerModel(item: PlayerItem(url: film, title: "Bars"), pick: .apple, reader: { AppleFilmReader() })
        #if os(macOS)
        let window = NSWindow(contentRect: CGRect(origin: .zero, size: surfaceSize), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        #endif
        defer {
            model.picture?.removeFromSuperview()
            model.close()
        }
        var said: [String] = [], wide = false, back = false, placed: PlatformView?
        model.start(outOfSight: false)
        let began = ContinuousClock.now
        while !back, ContinuousClock.now - began < .seconds(60) {
            if let view = model.picture, view.window == nil {
                placed?.removeFromSuperview()
                placed = view
                view.frame = CGRect(origin: .zero, size: surfaceSize)
                #if os(macOS)
                window.contentView = view
                try TestWindow.show(window)
                #else
                let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
                try #require(windows.first).addSubview(view)
                #endif
            }
            if let surface = model.picture as? AppleSurface {
                let now = "\(surface.bars) \(surface.video.frame) \(surface.bounds.size)"
                if said.last != now { said.append(now); print("RESULT bars at \(model.time): \(now)") }
                if surface.bars != .nothing { wide = wide || surface.video.frame.height > surface.bounds.height * 1.2 }
                back = wide && surface.bars == .nothing && model.time > 6.9
            }
            // Slow Macs can need a while before the first picture.
            if model.showing, model.time > 13 || model.paused { model.seek(to: 0); model.play() }
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(wide && back, "\(said.joined(separator: "\n")) \(model.phase) at \(model.time)")
    }
}
