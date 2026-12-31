import AVFoundation
import Testing
#if os(iOS)
import UIKit
#else
import AppKit
#endif
@testable import PPlay

/// Black bars that are part of a film aren't worked on. The picture has to stay the same, and what comes up in the bars has to be seen.
@MainActor @Suite(.serialized) struct BlackBarsFilmTests {
    private static let width = 1280, height = 720, bar = 96, words = 144..<192

    private func wait(_ seconds: Double, _ done: () -> Bool) async throws -> Bool {
        let end = ContinuousClock.now + .seconds(seconds)
        while !done(), ContinuousClock.now < end { try await Task.sleep(for: .milliseconds(20)) }
        return done()
    }

    /// Ten seconds of moving waves between two bars. From the sixth to the eighth there is something white in the lower one.
    private func film() async throws -> URL {
        let (width, height, bar) = (Self.width, Self.height, Self.bar)
        let file = FileManager.default.temporaryDirectory.appending(path: "bars-\(UUID().uuidString).mp4")
        let writer = try AVAssetWriter(outputURL: file, fileType: .mp4)
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: width, AVVideoHeightKey: height,
            AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 20_000_000],
            AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                                        AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2]])
        let frames = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVPixelBufferWidthKey as String: width, kCVPixelBufferHeightKey as String: height])
        writer.add(input)
        try #require(writer.startWriting())
        writer.startSession(atSourceTime: .zero)
        let waves = (0..<width + 480).map { UInt8(120 + 60 * sin(Double($0) / 7) + 20 * sin(Double($0) / 1.9)) }
        for number in 0..<240 {
            while !input.isReadyForMoreMediaData { try await Task.sleep(for: .milliseconds(5)) }
            var made: CVPixelBuffer?
            CVPixelBufferPoolCreatePixelBuffer(nil, try #require(frames.pixelBufferPool), &made)
            let frame = try #require(made)
            CVPixelBufferLockBaseAddress(frame, [])
            let row = CVPixelBufferGetBytesPerRowOfPlane(frame, 0), light = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, 0))
            let half = CVPixelBufferGetBytesPerRowOfPlane(frame, 1), colour = try #require(CVPixelBufferGetBaseAddressOfPlane(frame, 1))
            memset(light, 16, row * height)
            memset(colour, 128, half * height / 2)
            waves.withUnsafeBytes { waves in
                for y in bar..<height - bar { memcpy(light + y * row, waves.baseAddress! + (number * 2 + y / 2) % 480, width) }
            }
            if Self.words.contains(number) { for y in height - 60..<height - 30 { memset(light + y * row + 500, 220, 280) } }
            CVPixelBufferUnlockBaseAddress(frame, [])
            try #require(frames.append(frame, withPresentationTime: CMTime(value: CMTimeValue(number), timescale: 24)))
        }
        input.markAsFinished()
        await writer.finishWriting()
        try #require(writer.status == .completed)
        return file
    }

    /// How light each dot of what shows is, from 0 to 255, on as many dots as the film has.
    private func picture(_ drawing: SMPVEnhancedHDR) async throws -> [UInt8] {
        let picture = try #require(await withCheckedContinuation { answer in
            if !drawing.takePicture({ answer.resume(returning: $0) }) { answer.resume(returning: nil) }
        })
        var dots = [UInt8](repeating: 0, count: Self.width * Self.height)
        let context = try #require(CGContext(data: &dots, width: Self.width, height: Self.height, bitsPerComponent: 8, bytesPerRow: Self.width,
                                             space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue))
        context.draw(picture, in: CGRect(x: 0, y: 0, width: Self.width, height: Self.height))
        return dots
    }

    @Test(arguments: [["ArtCNN_C4F16_Film.glsl", "SSimSuperRes.glsl"], ["ArtCNN_C4F32.glsl", "ArtCNN_C4F32_DS.glsl"]])
    func theBarsStayBlackAndTheFilmStaysTheSame(set: [String]) async throws {
        let file = try await film()
        defer { try? FileManager.default.removeItem(at: file) }
        let player = AVPlayer(url: file), layer = AVPlayerLayer(player: player), place = CGRect(x: 0, y: 0, width: 960, height: 540)
        player.isMuted = true
        player.actionAtItemEnd = .pause
        layer.frame = place
        #if os(iOS)
        let window = UIWindow(frame: place)
        window.windowScene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        window.isHidden = false
        window.layer.addSublayer(layer)
        defer { window.isHidden = true }
        #else
        let window = NSWindow(contentRect: place, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let content = try #require(window.contentView)
        content.wantsLayer = true
        content.layer?.addSublayer(layer)
        try TestWindow.show(window)
        defer { window.close() }
        #endif
        #expect(try await wait(30) { player.currentItem?.status == .readyToPlay && (player.currentItem?.presentationSize.width ?? 0) > 0 })

        let drawing = SMPVEnhancedHDR()
        (drawing.standard, drawing.bits, drawing.fps, drawing.keepsSize) = (true, 8, 24, true)
        #if os(macOS)
        drawing.view = content
        #endif
        var failed = false
        try #require(drawing.start(above: layer, scale: 2) { failed = true })
        defer {
            drawing.stop()
            player.replaceCurrentItem(with: nil)
        }
        drawing.applyChain(set)
        drawing.followScreen(60)
        player.play()
        func plays(_ seconds: Double, _ done: () -> Bool) async throws -> Bool {
            try await wait(seconds) {
                // What is in the bars in the middle would put it off, so it begins again before that.
                if player.rate == 0 || player.currentTime().seconds > 5.5 {
                    player.seek(to: .zero)
                    player.play()
                }
                return failed || done()
            }
        }
        #expect(try await plays(60) { drawing.settled })
        #expect(try await plays(90) { drawing.leftOut > 0 }, "\(drawing.gpuMilliseconds) ms, engine \(drawing.stageMilliseconds) ms, \(drawing.stageNote ?? "")")
        // 176 of 720 rows: eight beside the film stay on each side.
        #expect(abs(drawing.leftOut - 176.0 / 720) < 0.001 && !failed, "\(drawing.leftOut)")

        func still(at seconds: Double, _ done: () -> Bool) async throws -> [UInt8] {
            player.pause()
            // No picture comes for the place where the film stands already.
            for place in [seconds + 0.5, seconds] {
                await player.seek(to: CMTime(value: CMTimeValue((place * 24).rounded()), timescale: 24), toleranceBefore: .zero, toleranceAfter: .zero)
                try await Task.sleep(for: .milliseconds(300))
            }
            #expect(try await wait(30, done), "at \(seconds): \(drawing.leftOut) left out, settled \(drawing.settled), bars kept \(drawing.keepsBars)")
            try await Task.sleep(for: .seconds(1))
            return try await picture(drawing)
        }
        let without = try await still(at: 3) { drawing.leftOut > 0 && drawing.settled }
        drawing.keepsBars = true
        let with = try await still(at: 3) { drawing.leftOut == 0 && drawing.settled }
        drawing.keepsBars = false
        let rows = { (from: Int, to: Int) in from * Self.width..<to * Self.width }
        for (name, dots) in [("without", without), ("with", with)] {
            #expect(dots[rows(0, Self.bar - 12)].max()! < 8 && dots[rows(Self.height - Self.bar + 12, Self.height)].max()! < 8, "black \(name)")
            #expect(dots[rows(Self.bar, Self.height - Self.bar)].max()! > 150, "a film \(name)")
        }
        let apart = zip(without, with).map { abs(Int($0) - Int($1)) }
        #expect(apart.max()! <= 3, "\(apart.max()!) apart, at row \((apart.firstIndex(of: apart.max()!) ?? 0) / Self.width)")

        // It is left out again, and then something white comes up in the lower bar.
        await player.seek(to: .zero)
        player.play()
        #expect(try await plays(90) { drawing.leftOut > 0 })
        let words = try await still(at: 7) { drawing.leftOut == 0 }
        #expect(words[(Self.height - 45) * Self.width + 640] > 200, "what is in the bars")
    }
}
