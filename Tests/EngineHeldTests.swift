#if os(macOS)
import AVFoundation
import CoreML
import ObjectiveC
import os
import Testing
@testable import PPlay

/// The neural engine belongs to the whole device. Where the system needs it for something of its own, nothing comes back from it for most of a second, and the
/// film has to go on without the network for that long instead of standing still.
@Suite(.serialized) @MainActor struct EngineHeldTests {
    private typealias Run = @convention(c) (AnyObject, Selector, AnyObject?, CVPixelBuffer?, CVPixelBuffer?, UnsafeMutableRawPointer?) -> Unmanaged<CVPixelBuffer>?
    private typealias RunBlock = @convention(block) (AnyObject, AnyObject?, CVPixelBuffer?, CVPixelBuffer?, UnsafeMutableRawPointer?) -> Unmanaged<CVPixelBuffer>?

    static func wait(_ seconds: Double, _ what: @autoclosure () -> Comment, until done: () -> Bool) async throws {
        let start = ContinuousClock.now
        while !done() {
            try #require(ContinuousClock.now - start < .seconds(seconds), what())
            try await Task.sleep(for: .milliseconds(20))
        }
    }

    /// 960 pictures in which everything moves, so that the network has something to do for every one.
    static func film(at place: URL, perSecond: Int32 = 24) async throws {
        let writer = try AVAssetWriter(outputURL: place, fileType: .mp4), wide = 1280, high = 720
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: wide, AVVideoHeightKey: high])
        let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVPixelBufferWidthKey as String: wide,
            kCVPixelBufferHeightKey as String: high, kCVPixelBufferIOSurfacePropertiesKey as String: [:]])
        writer.add(input)
        try #require(writer.startWriting())
        writer.startSession(atSourceTime: .zero)
        for i in 0..<960 {
            while !input.isReadyForMoreMediaData { try await Task.sleep(for: .milliseconds(2)) }
            var made: CVPixelBuffer?
            CVPixelBufferPoolCreatePixelBuffer(nil, try #require(adaptor.pixelBufferPool), &made)
            let frame = try #require(made)
            CVPixelBufferLockBaseAddress(frame, [])
            let light = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, 0)), across = CVPixelBufferGetBytesPerRowOfPlane(frame, 0)
            for line in 0..<high { memset(light + line * across, (line + i * 4) / 24 % 2 == 0 ? 60 : 190, wide) }
            memset(try #require(CVPixelBufferGetBaseAddressOfPlane(frame, 1)), 128, CVPixelBufferGetBytesPerRowOfPlane(frame, 1) * high / 2)
            CVPixelBufferUnlockBaseAddress(frame, [])
            try #require(adaptor.append(frame, withPresentationTime: CMTime(value: CMTimeValue(i), timescale: perSecond)))
        }
        input.markAsFinished()
        await writer.finishWriting()
        try #require(writer.status == .completed)
    }

    @Test(.enabled(if: SMPVFrameStage.engineSpeed > 0), .timeLimit(.minutes(3))) func theFilmGoesOnWithoutTheNetwork() async throws {
        // Tests are never heard.
        UserDefaults.standard.register(defaults: ["silent": true])
        let name = "EngineHeldTests-\(UUID().uuidString)", place = URL.temporaryDirectory.appending(path: "\(name).mp4")
        defer { try? FileManager.default.removeItem(at: place) }
        try await Self.film(at: place)

        // One picture waits in the neural engine for as long as `held` says.
        let held = OSAllocatedUnfairLock(initialState: 0.0), selector = NSSelectorFromString("run:on:colour:tint:")
        let method = try #require(class_getInstanceMethod(SMPVFrameStage.self, selector)), before = method_getImplementation(method)
        let real = unsafeBitCast(before, to: Run.self)
        let slow: RunBlock = { stage, model, film, colour, tint in
            let long = held.withLock { long in defer { long = 0 }; return long }
            if long > 0 { Thread.sleep(forTimeInterval: long) }
            return real(stage, selector, model, film, colour, tint)
        }
        let other = imp_implementationWithBlock(slow)
        method_setImplementation(method, other)
        defer { method_setImplementation(method, before) }

        let easesOff = PictureSettings.easesOff
        PictureSettings.easesOff = false
        let store = try #require(UserDefaults(suiteName: name)), wishes = TrackWishes(title: "tt1", store: store)
        wishes.learn(isAnime: true, isDrawn: nil)
        wishes.keep(picture: PictureLook(upscales: true))
        let model = PlayerModel(item: PlayerItem(url: place, title: "A"), pick: .apple, reader: { AppleFilmReader() }, wishes: wishes)
        // Almost entirely beside the screen, but not quite, or its clock would stop.
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 960, height: 540), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            window.orderOut(nil)
            PictureSettings.easesOff = easesOff
            UserDefaults().removePersistentDomain(forName: name)
        }
        model.start(outOfSight: false)
        try await Self.wait(40, "a player") { model.picture != nil && model.usesApple }
        window.contentView = model.picture
        window.setFrameOrigin(try TestWindow.corner)
        window.orderFrontRegardless()
        try await Self.wait(60, "the network: \(model.pictureState), \(String(describing: model.pictureLoad))") { model.upscalesAnime && model.pictureLoad?.usesNeuralEngine == true }

        // Other suites run beside this one and can hold up the main thread, which leaves pictures out as well. So the best of four goes counts.
        var left: [Int] = []
        while left.count < 4, left.min() ?? 99 > 2 {
            model.seek(to: 1)
            try await Task.sleep(for: .seconds(2))
            let skipped = try #require(model.pictureLoad).skipped
            held.withLock { $0 = 0.74 }
            try await Task.sleep(for: .seconds(2))
            #expect(held.withLock { $0 } == 0, "the network had nothing to do")
            left.append(try #require(model.pictureLoad).skipped - skipped)
        }
        #expect(left.min() ?? 99 <= 2, "pictures left out while the neural engine was held for .74 s: \(left)")
        // And it goes on with the network afterwards.
        #expect(model.upscalesAnime && model.pictureLoad?.usesNeuralEngine == true, "\(model.pictureState)")
    }
}
#endif
