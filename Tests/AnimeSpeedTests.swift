import Foundation
import Metal
import Testing
#if os(macOS)
import AppKit
#else
import UIKit
#endif
@testable import PPlay

private let given = ProcessInfo.processInfo.environment
private let film = given["PPLAY_ANIME"].map { URL(filePath: $0) }
private let seconds = given["PPLAY_SECONDS"].flatMap(Double.init) ?? 10
private let versions = given["PPLAY_VERSIONS"]?.split(separator: ",").map(String.init) ?? ["together"]

/// Plays a drawn film of 1920 by 1080 with Anime4K at its largest, as large as an 11-inch iPad shows it, and counts what is
/// skipped. Says something only on a real device or a Mac that has nothing else to do. Only runs when asked, with a film:
///     TEST_RUNNER_PPLAY_ANIME=<film> xcodebuild test … -only-testing:PPlayTests/AnimeSpeedTests
/// TEST_RUNNER_PPLAY_SECONDS says for how long it plays, 10 without that. TEST_RUNNER_PPLAY_VERSIONS plays it more than once, such as
/// "together,alone,ahead 0,whole": with the neural engine, with the graphics chip alone, with so many pictures made ready ahead, and
/// with all of each picture drawn although only a part of it moves. "together busy" has something else on the graphics chip for a third
/// of the time, as other programs would, and "together waves" has that for ten seconds, not for the next ten, and so on, as when menus
/// are opened and closed over the film. "own" has PPlay's own network for anime, and "own whole" that for all of each picture. "film" has PPlay's network for films, with a clock that comes 24 times a second as on an iPad, and "film 48" as on a Mac.
@Suite(.serialized, .enabled(if: film != nil)) @MainActor struct AnimeSpeedTests {
    init() {
        // Tests are never heard.
        UserDefaults.standard.register(defaults: ["silent": true])
    }

    /// Keeps the graphics chip for a part of each sixtieth of a second.
    private final class OtherWork: @unchecked Sendable {
        private let queue: any MTLCommandQueue, state: any MTLComputePipelineState, result: any MTLBuffer
        private let clock = DispatchSource.makeTimerSource(queue: DispatchQueue(label: "OtherWork", qos: .userInteractive))

        /// With a length in seconds it rests for as long after each time.
        init(part: Double, waves: Double? = nil) throws {
            let device = try #require(MTLCreateSystemDefaultDevice())
            let source = "kernel void spin(device float *to [[buffer(0)]], constant uint &times [[buffer(1)]], uint at [[thread_position_in_grid]]) {"
                + " float v = at; for (uint i = 0; i < times; i++) v = fma(v, 0.999f, 0.5f); if (v < 0) to[0] = v; }"
            let library = try device.makeLibrary(source: "#include <metal_stdlib>\nusing namespace metal;\n" + source, options: nil)
            state = try device.makeComputePipelineState(function: #require(library.makeFunction(name: "spin")))
            queue = try #require(device.makeCommandQueue())
            result = try #require(device.makeBuffer(length: 16, options: .storageModeShared))
            func spin(_ times: Double) throws -> any MTLCommandBuffer {
                let buffer = try #require(queue.makeCommandBuffer()), encoder = try #require(buffer.makeComputeCommandEncoder())
                var count = UInt32(times)
                encoder.setComputePipelineState(state)
                encoder.setBuffer(result, offset: 0, index: 0)
                encoder.setBytes(&count, length: 4, index: 1)
                encoder.dispatchThreads(MTLSize(width: 1 << 18, height: 1, depth: 1), threadsPerThreadgroup: MTLSize(width: 64, height: 1, depth: 1))
                encoder.endEncoding()
                buffer.commit()
                return buffer
            }
            // The quickest of a few says how much work that is.
            var each = Double.infinity
            for _ in 0..<5 {
                let buffer = try spin(4000)
                buffer.waitUntilCompleted()
                each = min(each, (buffer.gpuEndTime - buffer.gpuStartTime) / 4000)
            }
            let times = part / 60 / max(each, 1e-9)
            clock.schedule(deadline: .now(), repeating: 1 / 60.0)
            let began = ContinuousClock.now
            clock.setEventHandler {
                if let waves, Int((ContinuousClock.now - began) / .seconds(waves)) % 2 == 1 { return }
                _ = try? spin(times)
            }
            clock.resume()
        }

        func stop() { clock.cancel() }
    }

    @Test(arguments: versions) func playsAnime4KAtItsLargest(version all: String) async throws {
        let busy = all.hasSuffix(" busy"), waves = all.hasSuffix(" waves"), version = busy ? String(all.dropLast(5)) : waves ? String(all.dropLast(6)) : all
        let other = busy || waves ? try OtherWork(part: 1 / 3.0, waves: waves ? 10 : nil) : nil
        defer { other?.stop() }
        let together = version != "alone"
        if version.hasPrefix("ahead ") { UserDefaults.standard.set(Int(version.dropFirst(6)), forKey: "PicturesAhead") }
        if version == "whole" || version == "own whole" { UserDefaults.standard.set(false, forKey: "PicturesInPart") }
        if version == "film" { UserDefaults.standard.set(true, forKey: "ScreenInParts") }
        defer { for key in ["PicturesAhead", "PicturesInPart", "ScreenInParts"] { UserDefaults.standard.removeObject(forKey: key) } }
        let models = SMPVFrameStage.builtInDirectory, eases = UserDefaults.standard.object(forKey: PictureSettings.Key.easesOff)
        if !together { SMPVFrameStage.builtInDirectory = FileManager.default.temporaryDirectory.path(percentEncoded: false) }
        // Too much work has to show here, and not lead to less of it.
        UserDefaults.standard.set(false, forKey: PictureSettings.Key.easesOff)
        let name = "AnimeSpeedTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        let model = PlayerModel(item: PlayerItem(url: try #require(film), title: "A"), pick: .apple, reader: { AppleFilmReader() },
                                wishes: TrackWishes(title: "tt1", store: store))
        #if os(macOS)
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 1210, height: 681), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        #endif
        defer {
            model.picture?.removeFromSuperview()
            model.close()
            #if os(macOS)
            window.orderOut(nil)
            #endif
            SMPVFrameStage.builtInDirectory = models
            UserDefaults.standard.set(eases, forKey: PictureSettings.Key.easesOff)
            UserDefaults().removePersistentDomain(forName: name)
        }
        model.start(outOfSight: false)
        try await wait(20, "a player") { model.picture != nil && model.usesApple }
        let picture = try #require(model.picture)
        #if os(macOS)
        window.contentView = picture
        try TestWindow.show(window)
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }, front = try #require(windows.first)
        picture.frame = front.bounds
        front.addSubview(picture)
        #endif
        try await wait(30, "the first picture") { model.showing && model.phase == .ready }
        let set = version.hasPrefix("film") ? ["ArtCNN_C4F16_Film.glsl"] : version.hasPrefix("own") ? ["ArtCNN_C4F16_Anime.glsl"] : ShaderSet.anime4K(size: 3)
        model.setPicture(PictureLook(preset: .own, shaders: set))
        // The neural engine takes a while to get a network ready that it doesn't know.
        try await wait(90, "the shaders") { model.pictureState == .working(set) && (!together || SMPVFrameStage.engineSpeed == 0 || model.pictureLoad?.usesNeuralEngine == true) }
        try await Task.sleep(for: .seconds(1))

        model.seek(to: 5)
        try await Task.sleep(for: .seconds(2))
        // Skipped pictures are counted from the start again whenever the drawing had to start again.
        let start = model.time, before = try #require(model.pictureLoad), first = before.skipped
        var last = first, late = before.late, skipped = 0, restarts = 0, most = 0.0, gone = false, course: [String] = [], share = 0.0
        for _ in 0..<Int(seconds * 2) {
            try await Task.sleep(for: .milliseconds(500))
            guard let load = model.pictureLoad else { gone = true; continue }
            if gone || load.skipped < last { restarts += 1; last = 0; gone = false }
            skipped += load.skipped - last
            if load.engineShare != share { share = load.engineShare; course.append("share \(share.formatted(.number.precision(.fractionLength(2)))):") }
            course.append("\(Int(load.milliseconds))" + (load.skipped > last ? "(\(load.skipped - last))" : "") + "+\(load.waiting)" + (load.late > late ? "!\(load.late - late)" : ""))
            (last, late) = (load.skipped, load.late)
            most = max(most, load.milliseconds)
        }
        let after = try #require(model.pictureLoad, "The drawing stopped")
        print("PPlay: \(all), neural engine \(after.usesNeuralEngine) with \(after.engineShare) of a picture, \(after.milliseconds) ms at the end and \(most) at most, "
              + "of \(after.limit), skipped \(skipped) \(after.late - before.late) late, \(after.covered - before.covered) covered and \(after.uneven - before.uneven) uneven in \(model.time - start) seconds and \(first) before, \(restarts) restarts, \(after.stills) stayed, \(after.parts) in part, "
              + "\(after.average) ms of the graphics chip on average, \(model.pictureState)")
        // Every half second: what the last picture took, how many were skipped since, how many wait, how many came late, and what the
        // neural engine does of each.
        print("PPlay: \(course.joined(separator: " "))")
        print("PPlay: the clock comes \(after.clock) times a second, \(after.stocked) of the time pictures were made ahead")
        #expect(model.time > start + seconds * 0.93)
        #expect(model.pictureState == .working(set))
        #expect(restarts == 0)
        // Where the window can't be seen at all, none of them is.
        #expect(after.covered - before.covered <= 2)
        if together, SMPVFrameStage.engineSpeed > 0 {
            #expect(after.usesNeuralEngine)
            #expect(skipped <= 1)
        }
    }

    private func wait(_ seconds: Double, _ what: Comment, until done: () -> Bool) async throws {
        let end = ContinuousClock.now + .seconds(seconds)
        while !done() {
            try #require(ContinuousClock.now < end, what)
            try await Task.sleep(for: .milliseconds(50))
        }
    }
}
