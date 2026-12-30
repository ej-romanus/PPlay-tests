import AVFoundation
import Testing
#if os(iOS)
import UIKit
#else
import AppKit
#endif
@testable import PPlay

/// HDR films that are made as large as the screen on their way to Apple (PPSecondLayer without a second layer). The frames of any film come as in
/// HDR there, so an ordinary one shows whether they get smaller, keep their picture and come at their moment.
@MainActor @Suite(.serialized) struct SmallerFilmTests {
    private func wait(_ seconds: Double, _ done: () -> Bool) async throws -> Bool {
        let end = ContinuousClock.now + .seconds(seconds)
        while !done(), ContinuousClock.now < end { try await Task.sleep(for: .milliseconds(20)) }
        return done()
    }

    /// Also for who wants less noise.
    @Test(arguments: [false, true]) func aFilmPlaysAsLargeAsTheScreen(quiets: Bool) async throws {
        // 640 by 360, 25 a second.
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/bars.mp4")
        let player = AVPlayer(url: film), layer = AVPlayerLayer(player: player), place = CGRect(x: 0, y: 0, width: 200, height: 150)
        player.isMuted = true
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
        window.orderFrontRegardless()
        defer { window.close() }
        #endif
        #expect(try await wait(30) { player.currentItem?.status == .readyToPlay && (player.currentItem?.presentationSize.width ?? 0) > 0 })

        let smaller = try #require(PPSecondLayer(above: layer, fps: 25))
        #if os(macOS)
        smaller.view = content
        #endif
        smaller.scale = 2
        smaller.quiets = quiets
        var sizes: Set<[Int]> = [], forms: Set<OSType> = [], times: [Double] = [], ended: PPSecondEnd?
        smaller.onPicture = { picture, time in
            sizes.insert([CVPixelBufferGetWidth(picture), CVPixelBufferGetHeight(picture)])
            forms.insert(CVPixelBufferGetPixelFormatType(picture))
            times.append(time)
        }
        smaller.onEnd = { ended = $0 }
        smaller.followScreen(60)
        smaller.start()
        player.play()
        #expect(try await wait(40) {
            // On a busy Mac it can be over before the shaders are built.
            if player.rate == 0 {
                player.seek(to: .zero)
                player.play()
            }
            return smaller.displaying && times.count > 20
        }, "\(times.count) pictures, end \(String(describing: ended))")
        // 400 dots across and 225 down, of which one stays out so that its colour has whole dots.
        #expect(sizes == [[400, 224]] && smaller.sizes && !smaller.adds && ended == nil)
        // Apple takes them with a colour for each dot. A busy Mac can end that, but only for want of time.
        #expect(forms.contains(kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange), "\(forms), \(smaller.late) late, \(smaller.skipped) left out")
        #expect(smaller.layer.bounds.size == CGSize(width: 200, height: 112))
        #expect(smaller.gpuMilliseconds >= 0)

        // With the data of Dolby Vision missing nothing may show.
        smaller.stop()
        #expect(!smaller.displaying)
        let dolby = try #require(PPSecondLayer(above: layer, fps: 25))
        #if os(macOS)
        dolby.view = content
        #endif
        (dolby.scale, dolby.isDolby) = (2, true)
        ended = nil
        dolby.onEnd = { ended = $0 }
        dolby.followScreen(60)
        dolby.start()
        #expect(try await wait(40) {
            if player.rate == 0 {
                player.seek(to: .zero)
                player.play()
            }
            return ended != nil
        })
        #expect(ended == .broken && !dolby.displaying)
        player.replaceCurrentItem(with: nil)
    }

    /// One with fewer dots than the screen goes through PPlay's network first.
    @Test(.enabled(if: SMPVFrameStage.engineSpeed > 0)) func aFilmIsEnlargedForTheScreen() async throws {
        let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/bars.mp4")
        let player = AVPlayer(url: film), layer = AVPlayerLayer(player: player), place = CGRect(x: 0, y: 0, width: 480, height: 300)
        player.isMuted = true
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
        window.orderFrontRegardless()
        defer { window.close() }
        #endif
        #expect(try await wait(30) { player.currentItem?.status == .readyToPlay && (player.currentItem?.presentationSize.width ?? 0) > 0 })

        let larger = try #require(PPSecondLayer(above: layer, fps: 25))
        #if os(macOS)
        larger.view = content
        #endif
        (larger.scale, larger.enlarges) = (2, CGSize(width: 640, height: 360))
        var sizes: Set<[Int]> = [], forms: Set<OSType> = [], times: [Double] = [], ended: PPSecondEnd?
        larger.onPicture = { picture, time in
            sizes.insert([CVPixelBufferGetWidth(picture), CVPixelBufferGetHeight(picture)])
            forms.insert(CVPixelBufferGetPixelFormatType(picture))
            times.append(time)
        }
        larger.onEnd = { ended = $0 }
        larger.followScreen(60)
        larger.start()
        player.play()
        #expect(try await wait(60) {
            if player.rate == 0 {
                player.seek(to: .zero)
                player.play()
            }
            return ended != nil || larger.displaying && times.count > 20
        }, "\(times.count) pictures")
        // A busy Mac can end it later for want of time, and for nothing else.
        #expect(ended == nil || ended == .slow, "\(String(describing: ended))")
        #expect(sizes == [[960, 540]] && forms == [kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange], "\(sizes) \(forms), \(larger.engineMilliseconds) ms")
        larger.stop()
        player.replaceCurrentItem(with: nil)
    }

    /// What the network made keeps its place, its brightness and its colours, and the film's data goes along.
    @Test(arguments: [(400, 224, 0.8), (512, 288, 0.625)]) func whatTheNetworkMadeKeepsItsValues(width: Int, height: Int, step: Double) throws {
        let device = try #require(MTLCreateSystemDefaultDevice()), queue = try #require(device.makeCommandQueue()), sizer = try #require(PPLarger(device: device))
        let wide = 320, high = 180, rows = 192
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, wide, high, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, [kCVPixelBufferIOSurfacePropertiesKey: [:]] as CFDictionary, &made)
        let film = try #require(made), data = Data([1, 2, 3])
        CVBufferSetAttachment(film, "DolbyVisionRPUData" as CFString, data as CFData, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferChromaLocationTopFieldKey, kCVImageBufferChromaLocation_Left, .shouldPropagate)
        // Slopes, whose values are known everywhere. Beside the film the network has more, which nobody may see.
        func light(_ x: Double, _ y: Double) -> Double { 0.1 + 0.5 * x / Double(wide) + 0.3 * y / Double(high) }
        func colour(_ red: Bool, _ x: Double, _ y: Double) -> Double { red ? 0.3 - 0.4 * y / Double(high) : 0.4 * x / Double(wide) - 0.2 }
        func texture(_ width: Int, _ height: Int, _ value: (Int, Int) -> Double) throws -> MTLTexture {
            let what = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .r32Float, width: width, height: height, mipmapped: false)
            let texture = try #require(device.makeTexture(descriptor: what))
            let values = (0..<height).flatMap { y in (0..<width).map { Float(value($0, y)) } }
            texture.replace(region: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0, withBytes: values, bytesPerRow: width * 4)
            return texture
        }
        let larger = SMPVLarger()
        (larger.width, larger.height, larger.scale, larger.offset, larger.tintRows) = (UInt(wide * 2), UInt(high * 2), 1, 0, UInt(rows))
        larger.luma = try texture(wide * 2, rows * 2) { x, y in y < high * 2 ? light((Double(x) + 0.5) / 2, (Double(y) + 0.5) / 2) : 5 }
        larger.tint = try texture(wide, rows * 2) { x, y in y % rows < high ? colour(y >= rows, Double(x) + 0.5, Double(y % rows) + 0.5) : 5 }
        let command = try #require(queue.makeCommandBuffer()), held = NSMutableArray()
        var result: CVReturn = 0
        let picture = try #require(sizer.encode(larger, like: film, to: CGSize(width: width, height: height), step: step, on: command, keep: held, result: &result))
        command.commit()
        command.waitUntilCompleted()
        #expect(CVPixelBufferGetPixelFormatType(picture) == kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange)
        #expect(CVBufferCopyAttachment(picture, "DolbyVisionRPUData" as CFString, nil) as? Data == data)
        #expect(CVBufferCopyAttachment(picture, kCVImageBufferTransferFunctionKey, nil) as? String == kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ as String)
        #expect(CVBufferCopyAttachment(picture, kCVImageBufferChromaLocationTopFieldKey, nil) == nil)
        CVPixelBufferLockBaseAddress(picture, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(picture, .readOnly) }
        let first = try #require(CVPixelBufferGetBaseAddressOfPlane(picture, 0)).assumingMemoryBound(to: UInt16.self), second = try #require(CVPixelBufferGetBaseAddressOfPlane(picture, 1)).assumingMemoryBound(to: UInt16.self)
        var most = [0.0, 0, 0]
        for y in 4..<height - 4 {
            for x in 4..<width - 4 {
                let across = Double(wide) / 2 + (Double(x) + 0.5 - Double(width) / 2) * step, down = Double(high) / 2 + (Double(y) + 0.5 - Double(height) / 2) * step
                let one = Double(first[y * CVPixelBufferGetBytesPerRowOfPlane(picture, 0) / 2 + x] >> 6), at = y * CVPixelBufferGetBytesPerRowOfPlane(picture, 1) / 2 + x * 2
                most[0] = max(most[0], abs(one - (light(across, down) * 876 + 64)))
                for part in 0..<2 { most[1 + part] = max(most[1 + part], abs(Double(second[at + part] >> 6) - (colour(part == 1, across, down) * 896 + 512))) }
            }
        }
        #expect(most.allSatisfy { $0 < 1.1 }, "\(most) of 1023 apart")
        // At its edges nothing from beside the film comes in.
        let last = Double(first[(height - 1) * CVPixelBufferGetBytesPerRowOfPlane(picture, 0) / 2 + width - 1] >> 6)
        #expect(abs(last - (0.9 * 876 + 64)) < 6, "\(last) in the last corner")
    }
}
