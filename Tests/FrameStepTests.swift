import AVFoundation
import CoreGraphics
import Foundation
import ImageIO
import Testing
@testable import PPlay

/// One picture on and back while a film is paused. Every picture of these films says which one it is.
@Suite(.serialized) @MainActor final class FrameStepTests {
    private let name = "FrameStepTests-\(UUID().uuidString)"
    #if os(macOS)
    /// Almost entirely beside the screen, but not quite, or its clock would stop.
    private let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 960, height: 540), styleMask: .borderless, backing: .buffered, defer: false)
    #endif

    init() {
        // Tests are never heard.
        UserDefaults.standard.register(defaults: ["silent": true])
    }

    private func show(_ view: PlatformView) throws {
        #if os(macOS)
        window.isReleasedWhenClosed = false
        window.contentView = view
        window.setFrameOrigin(try TestWindow.corner)
        window.orderFrontRegardless()
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        view.frame = CGRect(x: 0, y: 0, width: 960, height: 540)
        try #require(windows.first).addSubview(view)
        #endif
    }

    private func wait(_ seconds: Double, _ what: Comment, of model: PlayerModel? = nil, until done: () -> Bool) async throws {
        let start = ContinuousClock.now
        while !done() {
            if let model, ContinuousClock.now - start >= .seconds(seconds) { say("steps waited in vain for \(what.rawValue): \(state(of: model))") }
            try #require(ContinuousClock.now - start < .seconds(seconds), what)
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    private func state(of model: PlayerModel) -> String {
        PlayerLog.finish()
        let log = ((try? String(contentsOf: PlayerLog.file, encoding: .utf8)) ?? "").split(separator: "\n").suffix(6).joined(separator: " / ")
        let layer = (model.picture as? AppleSurface)?.video, item = layer?.player?.currentItem
        let there = "layer ready \(layer?.isReadyForDisplay ?? false), item \(item?.status.rawValue ?? -1) \(item?.error?.localizedDescription ?? ""), size \(item?.presentationSize ?? .zero)"
        return "\(model.phase), shows \(model.showing), \(model.pictureState), Apple \(model.usesApple), at \(model.time) of \(model.duration), \(there). \(log)"
    }

    /// scripts/cloud-run.sh writes it down. What a test prints is lost there.
    private func say(_ words: String) {
        guard let file = fopen("/tmp/pplay-said", "a") else { return }
        fputs(words + "\n", file)
        fclose(file)
    }

    private func save(_ model: PlayerModel) async throws -> URL {
        try #require(await withCheckedContinuation { answer in model.takePicture { answer.resume(returning: $0) } }, "No picture was saved")
    }

    /// The number on the picture that shows.
    private func number(in file: URL) throws -> Int {
        let source = try #require(CGImageSourceCreateWithURL(file as CFURL, nil)), picture = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
        var dots = [UInt8](repeating: 0, count: 640 * 360 * 4)
        let context = try #require(CGContext(data: &dots, width: 640, height: 360, bitsPerComponent: 8, bytesPerRow: 640 * 4,
                                             space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
        context.draw(picture, in: CGRect(x: 0, y: 0, width: 640, height: 360))
        return (0..<10).reduce(0) { $0 + (dots[(290 * 640 + $1 * 64 + 32) * 4] > 120 ? 1 << $1 : 0) }
    }

    /// Once it is the one that is wanted, or after a while the one that shows instead.
    private func number(_ model: PlayerModel, wanted: Int? = nil) async throws -> Int {
        var seen = -1
        for _ in 0..<40 {
            seen = try number(in: await save(model))
            if wanted == nil || seen == wanted { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        return seen
    }

    private static let isVirtual: Bool = {
        var guest = Int32(0), size = MemoryLayout<Int32>.size
        return sysctlbyname("kern.hv_vmm_present", &guest, &size, nil, 0) == 0 && guest != 0
    }()

    /// As a file that comes whole, and as one that PPRemux reads, whose times are rounded to thousandths of a second. With and without something that
    /// draws over Apple's picture.
    @Test(.timeLimit(.minutes(5)), arguments: ["counts.mp4", "counts.mkv", "mute.mkv"], [false, true]) func everyPressIsOnePicture(film: String, drawn: Bool) async throws {
        let file = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/\(film)"), rate = film.hasSuffix("mkv") ? 24 / 1.001 : 24
        let store = try #require(UserDefaults(suiteName: name)), wishes = TrackWishes(title: "tt1", store: store), set = ShaderSet.anime4K(size: 0)
        if drawn { wishes.keep(picture: PictureLook(preset: .own, shaders: set)) }
        let format = PictureFormat.chosen, easesOff = PictureSettings.easesOff
        PictureFormat.chosen = .png
        // A slow Mac would go over to lighter shaders.
        PictureSettings.easesOff = false
        let model = PlayerModel(item: PlayerItem(url: file, title: "A"), pick: .apple, reader: { AppleFilmReader() }, wishes: wishes)
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            #if os(macOS)
            window.orderOut(nil)
            #endif
            PictureFormat.chosen = format
            PictureSettings.easesOff = easesOff
            UserDefaults().removePersistentDomain(forName: name)
        }
        model.start(outOfSight: false)
        try await wait(40, "a player", of: model) { model.picture != nil && model.usesApple }
        try show(try #require(model.picture))
        try await wait(40, "the picture of \(film)\(drawn ? " drawn over" : "")", of: model) { model.showing && model.phase == .ready && (!drawn || model.pictureState == .working(set)) }
        let player = try #require((model.picture as? AppleSurface)?.video.player), said = "\(film)\(drawn ? " drawn over" : "")"
        try await wait(20, "two seconds of the film") { player.currentTime().seconds > 2.2 }
        model.pause()
        try await Task.sleep(for: .milliseconds(500))

        // What Apple's own way does.
        let item = try #require(player.currentItem), before = player.currentTime().seconds
        say("steps \(said): can go on \(item.canStepForward), can go back \(item.canStepBackward)")
        item.step(byCount: 1)
        try await Task.sleep(for: .milliseconds(800))
        say("steps \(said): Apple's own way went \((player.currentTime().seconds - before) * rate) pictures")

        var expected = try await number(model), slowest = Duration.zero
        let first = expected
        func press(_ ways: [Int], _ what: String) async throws {
            let start = ContinuousClock.now, place = player.currentTime().seconds
            for way in ways { model.step(way) }
            expected += ways.reduce(0, +)
            while abs(player.currentTime().seconds - place) < 0.001, ContinuousClock.now - start < .seconds(3) { try await Task.sleep(for: .milliseconds(5)) }
            slowest = max(slowest, ContinuousClock.now - start)
            let seen = try await number(model, wanted: expected)
            #expect(seen == expected, "\(said), \(what)")
            #expect(Int((model.time * rate).rounded(.down)) == expected, "\(said), \(what): \(model.time)")
            expected = seen
        }
        for way in [1, 1, 1, -1, -1, -1, -1, 1] { try await press([way], "a step of \(way)") }
        try await press([1, 1, 1, 1, 1], "five at once")
        try await press([-1, -1, -1], "three back at once")
        // Where a new piece begins, and back into the one before.
        model.seek(to: 4)
        try await wait(5, "four seconds") { abs(player.currentTime().seconds - 4) < 0.1 }
        try await Task.sleep(for: .seconds(1))
        expected = try await number(model)
        for way in [-1, -1, 1, 1, 1] { try await press([way], "a step of \(way) at four seconds") }
        model.seek(to: 0)
        let left = ContinuousClock.now
        expected = try await number(model, wanted: 0)
        say("steps \(said): the beginning came after \(left.duration(to: .now)), at \(player.currentTime().seconds), it is picture \(expected)")
        // After a jump in a film that comes in pieces, GitHub's virtual Macs go on handing out the picture from before it. Real ones never did.
        func isFirst(_ seen: Int, _ what: String) {
            withKnownIssue("a virtual Mac keeps the picture from before a jump", isIntermittent: true) {
                #expect(seen == 0, "\(said), \(what)")
            } when: { Self.isVirtual && film.hasSuffix("mkv") }
        }
        isFirst(expected, "the beginning, at \(player.currentTime().seconds)")
        model.step(-1)
        try await Task.sleep(for: .milliseconds(500))
        isFirst(try await number(model), "there is none before the first")
        say("steps \(said): began at \(first), slowest \(slowest)")

        for format in PictureFormat.all {
            PictureFormat.chosen = format
            let file = try await save(model), source = try #require(CGImageSourceCreateWithURL(file as CFURL, nil))
            #expect(file.pathExtension == format.ending)
            #expect(PictureFormat(file: file) == format)
            #expect((CGImageSourceGetType(source) as String?)?.contains(format == .png ? "png" : format.rawValue) == true)
            isFirst(try number(in: file), format.name)
            say("steps \(said): \(format.name) \((try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0) bytes")
        }
        #expect(PictureFormat.all.contains(.png) && PictureFormat.all.contains(.jpeg))
        // It goes on from there as if nothing had been.
        model.play()
        try await wait(5, "the film to go on") { player.currentTime().seconds > 0.5 }
    }

    /// A saved picture of an HDR film as SDR squeezes all that is bright into nearly white. HEIC can keep it as it is.
    @Test(.timeLimit(.minutes(3))) func hdrStaysHDRInAHEICFile() async throws {
        let file = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/greys.mp4"), format = PictureFormat.chosen
        let model = PlayerModel(item: PlayerItem(url: file, title: "A"), pick: .apple, reader: { AppleFilmReader() },
                                wishes: TrackWishes(title: "tt1", store: try #require(UserDefaults(suiteName: name))))
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            #if os(macOS)
            window.orderOut(nil)
            #endif
            PictureFormat.chosen = format
            UserDefaults().removePersistentDomain(forName: name)
        }
        model.start(outOfSight: false)
        try await wait(40, "a player", of: model) { model.picture != nil && model.usesApple }       // not mpv's view, which comes first
        try show(try #require(model.picture))
        // Some simulators and virtual Macs play no HDR in Apple's player. On GitHub's iPad no picture ever comes.
        #if targetEnvironment(simulator)
        for _ in 0..<200 where !(model.showing && model.phase == .ready) { try await Task.sleep(for: .milliseconds(200)) }
        guard model.showing, model.phase == .ready else { return say("greys: no picture here: \(state(of: model))") }
        #else
        try await wait(40, "the picture") { model.showing && model.phase == .ready }
        #endif
        guard model.usesApple, model.isHDR else { return say("greys: no HDR in Apple's player here") }
        model.pause()
        guard PictureFormat.all.contains(.heic) else { return say("greys: no HEIC here") }
        PictureFormat.chosen = .heic
        let source = try #require(CGImageSourceCreateWithURL(try await save(model) as CFURL, nil)), picture = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
        let kept = picture.colorSpace.map { CGColorSpaceUsesITUR_2100TF($0) } ?? false, pq = try #require(CGColorSpace(name: CGColorSpace.itur_2100_PQ))
        say("greys: \(picture.bitsPerComponent) bits, \(picture.colorSpace?.name as String? ?? "no name")")
        #if os(macOS)
        #expect(kept)
        #endif
        guard kept else { return }
        var dots = [UInt16](repeating: 0, count: 640 * 360 * 4)
        let context = try #require(CGContext(data: &dots, width: 640, height: 360, bitsPerComponent: 16, bytesPerRow: 640 * 8, space: pq,
                                             bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.byteOrder16Little.rawValue))
        context.draw(picture, in: CGRect(x: 0, y: 0, width: 640, height: 360))
        for (x, wanted) in zip([80, 240, 400, 560], [0.25, 0.5, 0.58, 0.75]) {
            let seen = Double(dots[(180 * 640 + x) * 4]) / 65535
            say("greys: \(wanted) came out as \(seen)")
            #expect(abs(seen - wanted) < 0.02)
        }
    }
}
