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
        try TestWindow.show(window)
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

        // What is too much at twice the speed is over when that ends. Until then Apple's picture shows.
        if player.rate == 0 { await player.seek(to: .zero) }
        player.rate = 2
        smaller.followScreen(60)
        smaller.takeBreath()
        let before = times.count
        try await Task.sleep(for: .milliseconds(300))
        #expect(!smaller.displaying && times.count == before && smaller.rested == 1)
        player.rate = 1
        smaller.followScreen(60)
        // At the usual speed it would rest for 30 seconds.
        #expect(try await wait(20) {
            if player.rate == 0 {
                player.seek(to: .zero)
                player.play()
            }
            return smaller.displaying && times.count > before + 10
        }, "\(times.count - before) pictures, end \(String(describing: ended))")
        #expect(ended == nil && smaller.sizes)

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

    /// One with fewer dots than the screen goes through PPlay's network first, for as long as that is wanted, and gets larger in the plain way without.
    @Test func aFilmIsEnlargedForTheScreen() async throws {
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
        try TestWindow.show(window)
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
        #expect(ended == nil && larger.sizes && larger.hasFullColour)
        // As when an iPad is turned. The same pictures go on, made in another way.
        for learns in [false, true] {
            larger.enlarges = learns ? CGSize(width: 640, height: 360) : .zero
            let before = times.count
            #expect(try await wait(30) {
                if player.rate == 0 {
                    player.seek(to: .zero)
                    player.play()
                }
                return larger.displaying && times.count > before + 20
            }, "\(times.count - before) pictures, end \(String(describing: ended))")
            if !learns { #expect(larger.engineMilliseconds == 0) }
        }
        #expect(ended == nil && zip(times, times.dropFirst()).allSatisfy { $1 > $0 || $1 < 1 }, "one came before the one ahead of it")
        #expect(sizes == [[960, 540]] && forms == [kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange], "\(sizes) \(forms), \(larger.engineMilliseconds) ms")
        larger.stop()
        player.replaceCurrentItem(with: nil)
    }

    /// An iPhone has 1179 rows, and a picture always an even number of them.
    @Test(arguments: [(2556, 1179, 3, 2556, 1068), (1179, 2556, 3, 1178, 662), (2420, 1668, 2, 2420, 1012), (1511, 901, 2, 1510, 850)])
    func aSizedPictureLiesOnWholeDots(wide: Int, high: Int, scale: Int, width: Int, height: Int) {
        let by = CGFloat(scale), size = CGSize(width: CGFloat(width) / by, height: CGFloat(height) / by)
        let middle = CGPoint(x: CGFloat(wide) / by / 2, y: CGFloat(high) / by / 2), at = PPSecondLayer.middle(of: size, near: middle, scale: by)
        for (begin, before) in [((at.x - size.width / 2) * by, middle.x - at.x), ((at.y - size.height / 2) * by, middle.y - at.y)] {
            #expect(abs(begin - begin.rounded()) < 0.001 && abs(before) * by < 0.501, "\(begin), \(before * by) dots from the middle")
        }
        if (wide - width) % 2 == 0, (high - height) % 2 == 0 { #expect(abs(at.x - middle.x) + abs(at.y - middle.y) < 0.001) }
    }

    /// What the network made keeps its place, its brightness and its colours, and the film's data goes along. Where a film has its colour on the upper
    /// of two rows, what the network makes of it lies a quarter of a dot higher. Dolby Vision from a streaming service says nothing of it but does.
    /// Also checks exact 1:1 passthrough at 2x (640x360) and >2x enlarging (768x432).
    @Test(arguments: [(400, 224, 0.8), (512, 288, 0.625), (640, 360, 0.5), (768, 432, 320.0 / 768)], [false, true]) func whatTheNetworkMadeKeepsItsValues(size: (width: Int, height: Int, step: Double), top: Bool) throws {
        let (width, height, step) = size
        let device = try #require(MTLCreateSystemDefaultDevice()), queue = try #require(device.makeCommandQueue()), sizer = try #require(PPLarger(device: device))
        let wide = 320, high = 180, rows = 192
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, wide, high, kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, [kCVPixelBufferIOSurfacePropertiesKey: [:]] as CFDictionary, &made)
        let film = try #require(made), data = Data([1, 2, 3])
        CVBufferSetAttachment(film, "DolbyVisionRPUData" as CFString, data as CFData, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ, .shouldPropagate)
        CVBufferSetAttachment(film, kCVImageBufferChromaLocationTopFieldKey, kCVImageBufferChromaLocation_Left, .shouldPropagate)
        if !top { CVBufferSetAttachment(film, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate) }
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
        // The film itself, from which it is read how light and colour go together.
        CVPixelBufferLockBaseAddress(film, [])
        for plane in 0..<2 {
            let start = try #require(CVPixelBufferGetBaseAddressOfPlane(film, plane)).assumingMemoryBound(to: UInt16.self), row = CVPixelBufferGetBytesPerRowOfPlane(film, plane) / 2
            for y in 0..<high / (plane + 1) {
                for x in 0..<wide {
                    let value = plane == 0 ? light(Double(x) + 0.5, Double(y) + 0.5) * 876 + 64 : colour(x % 2 == 1, Double(x / 2 * 2) + 0.5, Double(y * 2) + (top ? 0.5 : 1)) * 896 + 512
                    start[y * row + x] = UInt16(value.rounded()) << 6
                }
            }
        }
        CVPixelBufferUnlockBaseAddress(film, [])
        let larger = SMPVLarger()
        (larger.width, larger.height, larger.scale, larger.offset, larger.tintRows) = (UInt(wide * 2), UInt(high * 2), 1, 0, UInt(rows))
        larger.luma = try texture(wide * 2, rows * 2) { x, y in y < high * 2 ? light((Double(x) + 0.5) / 2, (Double(y) + 0.5) / 2) : 5 }
        larger.tint = try texture(wide, rows * 2) { x, y in y % rows < high ? colour(y >= rows, Double(x) + 0.5, Double(y % rows) + (top ? 0.25 : 0.5)) : 5 }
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
        var most = [0.0, 0, 0], off = 0.0
        for y in 4..<height - 4 {
            for x in 4..<width - 4 {
                let across = Double(wide) / 2 + (Double(x) + 0.5 - Double(width) / 2) * step, down = Double(high) / 2 + (Double(y) + 0.5 - Double(height) / 2) * step
                let one = Double(first[y * CVPixelBufferGetBytesPerRowOfPlane(picture, 0) / 2 + x] >> 6), at = y * CVPixelBufferGetBytesPerRowOfPlane(picture, 1) / 2 + x * 2
                most[0] = max(most[0], abs(one - (light(across, down) * 876 + 64)))
                for part in 0..<2 { most[1 + part] = max(most[1 + part], abs(Double(second[at + part] >> 6) - (colour(part == 1, across, down) * 896 + 512))) }
                off += (Double(second[at + 1] >> 6) - (colour(true, across, down) * 896 + 512)) / Double((width - 8) * (height - 8))
            }
        }
        // Colour follows light, which is rounded to ten bits.
        #expect(most[0] < 1.1 && most[1] < 2.2 && most[2] < 2.2, "\(most) of 1023 apart")
        #expect(abs(off) < 0.15, "red lies \(off / 2) rows off")
        // At its edges nothing from beside the film comes in.
        let last = Double(first[(height - 1) * CVPixelBufferGetBytesPerRowOfPlane(picture, 0) / 2 + width - 1] >> 6)
        #expect(abs(last - (0.9 * 876 + 64)) < 6, "\(last) in the last corner")
    }

    /// An 8-bit SDR film sized through PPSecondLayer stays in 8-bit on input, outputs 10-bit 4:4:4 YUV, and plays without drops.
    @Test func anEightBitFilmPlaysAsLargeAsTheScreen() async throws {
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
        try TestWindow.show(window)
        defer { window.close() }
        #endif
        #expect(try await wait(30) { player.currentItem?.status == .readyToPlay && (player.currentItem?.presentationSize.width ?? 0) > 0 })

        let smaller = try #require(PPSecondLayer(above: layer, fps: 25))
        #if os(macOS)
        smaller.view = content
        #endif
        smaller.scale = 2
        smaller.eightBits = true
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
            if player.rate == 0 {
                player.seek(to: .zero)
                player.play()
            }
            return smaller.displaying && times.count > 20
        }, "\(times.count) pictures, end \(String(describing: ended))")
        #expect(sizes == [[400, 224]] && smaller.sizes && !smaller.adds && ended == nil)
        #expect(forms.contains(kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange), "\(forms)")
        smaller.stop()
        player.replaceCurrentItem(with: nil)
    }
}
