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

    @Test func aFilmPlaysAsLargeAsTheScreen() async throws {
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
        var sizes: Set<[Int]> = [], times: [Double] = [], ended: PPSecondEnd?
        smaller.onPicture = { picture, time in
            sizes.insert([CVPixelBufferGetWidth(picture), CVPixelBufferGetHeight(picture)])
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
}
