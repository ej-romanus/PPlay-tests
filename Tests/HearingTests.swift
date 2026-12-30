import AVFoundation
import Foundation
import Testing
@testable import PPlay

/// Whether voices are heard where they are in the film. In Tests/Films/talk someone talks from 3 to 5, from 8 to 10 and, in the
/// MKV, from 30 to 32 seconds, over a rumble.
@Suite(.serialized) @MainActor final class HearingTests {
    /// Keeps Apple's player, which reading the film makes.
    private final class Reader: FilmReader {
        private let real = AppleFilmReader()
        var player: PlayerBackend?
        var firstHangs: Bool { real.firstHangs }
        func read(_ item: PlayerItem, at start: TimeInterval, pick: PlayerPick, answer: @escaping (FilmAnswer) -> Void) {
            real.read(item, at: start, pick: pick) { [weak self] found in
                if case .apple(let player) = found { self?.player = player }
                answer(found)
            }
        }
        func stop() { real.stop() }
    }

    /// mpv only sends its sound out when somebody could hear it, and nothing passes by in an MP4 that is muted. So those wait to be asked.
    private nonisolated static let isLoud = ProcessInfo.processInfo.environment["PPLAY_LOUD"] != nil
    private let name = "HearingTests-\(UUID().uuidString)"
    #if os(macOS)
    /// Almost entirely beside the screen, but not quite, or its clock would stop.
    private let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 640, height: 360), styleMask: .borderless, backing: .buffered, defer: false)
    #endif

    private func film(_ name: String) -> URL { URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/\(name)") }

    private func show(_ view: PlatformView) throws {
        #if os(macOS)
        window.isReleasedWhenClosed = false
        window.contentView = view
        let screen = try #require(NSScreen.main).frame
        window.setFrameOrigin(NSPoint(x: screen.maxX - 4, y: screen.minY + 40))
        window.orderFrontRegardless()
        #else
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
        view.frame = CGRect(x: 0, y: 0, width: 640, height: 360)
        try #require(windows.first).addSubview(view)
        #endif
    }

    private func hidden(_ model: PlayerModel) {
        model.picture?.removeFromSuperview()
        model.close()
        #if os(macOS)
        window.orderOut(nil)
        #endif
        UserDefaults().removePersistentDomain(forName: name)
    }

    /// Asks as the fitter does, until that moment of the film was heard.
    private func listen(_ model: PlayerModel, _ player: PlayerBackend, until moment: Double) async throws -> Heard {
        var shown: PlatformView?, heard = Heard(), waits = false, said: [String] = []
        let start = ContinuousClock.now
        while heard.levels.count < Int(moment * 50), ContinuousClock.now - start < .seconds(60) {
            if let view = model.picture, view !== shown { shown = view; try show(view) }
            if !waits, model.phase == .ready, player.canHear {
                waits = true
                player.learnSound { heard = $0; waits = false }
            }
            // For whoever has to find out why this fails.
            var now = "\(model.phase) at \(model.time) \(model.usesApple ? "Apple" : "mpv"), can hear \(player.canHear), heard \(heard.levels.count), \(model.notice ?? "")"
            if let engine = (player as? MPVBackend)?.engine {
                for name in ["current-ao", "audio-pts", "speed"] {
                    let value: String = await withCheckedContinuation { told in engine.getPropertyString(name) { told.resume(returning: $0 ?? "-") } }
                    now += " " + value
                }
            }
            if now != said.last { said.append("\(ContinuousClock.now - start) \(now)") }
            try await Task.sleep(for: .milliseconds(200))
        }
        if heard.levels.count < Int(moment * 50) {
            if let sound = try? await AVURLAsset(url: model.item.url).loadTracks(withMediaType: .audio).first?.load(.formatDescriptions).first {
                said.append("\(PPRemux.hasHeight(inSound: sound)) \(sound)")
            }
            PlayerLog.finish()
            said += ((try? String(contentsOf: PlayerLog.file, encoding: .utf8)) ?? "").split(separator: "\n").suffix(6).map(String.init)
        }
        try #require(heard.levels.count >= Int(moment * 50), "\(said.joined(separator: "; "))")
        return heard
    }

    /// The first moment after another one that is as loud as the talk.
    private func talk(in levels: [Float], after moment: Double) -> Double? {
        levels.indices.first { Double($0) / 50 >= moment && levels[$0] > -35 }.map { Double($0) / 50 }
    }

    @Test(arguments: isLoud ? ["talk.mp4", "talk.mkv"] : ["talk.mkv"]) func inApplesPlayer(_ file: String) async throws {
        UserDefaults.standard.set(!Self.isLoud, forKey: "silent")
        defer { UserDefaults.standard.removeObject(forKey: "silent") }
        let store = try #require(UserDefaults(suiteName: name)), reader = Reader()
        let model = PlayerModel(item: PlayerItem(url: film(file), title: "A"), pick: .apple, reader: { reader }, wishes: TrackWishes(title: "tt1", store: store))
        defer { hidden(model) }
        model.start(outOfSight: false)
        for _ in 0..<200 where reader.player == nil { try await Task.sleep(for: .milliseconds(100)) }
        let player = try #require(reader.player), levels = try await listen(model, player, until: 9).levels
        #expect(model.usesApple)
        #expect(abs(try #require(talk(in: levels, after: 1)) - 3) < 0.1)
        #expect(abs(try #require(talk(in: levels, after: 6)) - 8) < 0.1)
        #expect(!levels[300..<390].contains { $0 > -35 }, "nobody talks from 6 to 7.8")
        player.stopLearningSound()
    }

    /// In Tests/Films/voice.mkv somebody speaks from 3.2 to 4.7 and from 8.2 to 9.7 seconds.
    @Test func theNetworkKnowsAVoice() async throws {
        UserDefaults.standard.set(true, forKey: "silent")
        defer { UserDefaults.standard.removeObject(forKey: "silent") }
        let store = try #require(UserDefaults(suiteName: name)), reader = Reader()
        let model = PlayerModel(item: PlayerItem(url: film("voice.mkv"), title: "A"), pick: .apple, reader: { reader }, wishes: TrackWishes(title: "tt1", store: store))
        defer { hidden(model) }
        model.start(outOfSight: false)
        for _ in 0..<200 where reader.player == nil { try await Task.sleep(for: .milliseconds(100)) }
        let player = try #require(reader.player), heard = try await listen(model, player, until: 11)
        func most(_ from: Double, _ to: Double) -> Float { heard.voices[Int(from * 50)..<Int(to * 50)].filter { !$0.isNaN }.max() ?? .nan }
        // The network answers 31 times a second, so the last moments can still wait for it.
        #expect((0...3).contains(heard.levels.count - heard.voices.count))
        #expect(most(0.5, 3) < 0.4 && most(5.2, 8) < 0.4 && most(3.5, 4.5) > 0.9 && most(8.5, 9.5) > 0.9)
        let speech = try #require(Speech(heard, in: 0..<11))
        #expect(abs(try #require(speech.beginning(near: 3.7)) - 3.2) < 0.12)
        #expect(abs(try #require(speech.beginning(near: 7.6)) - 8.2) < 0.12)
        #expect(speech.beginning(near: 6) == nil, "nobody speaks there")
        player.stopLearningSound()
    }

    /// What the drawing makes of the places of lines.
    @Test func linesAreDrawnWhereTheyWerePut() {
        let choice = SMPVSubtitleChoice()
        (choice.delay, choice.rate) = (2, 1)
        #expect(choice.moment(at: 10) == 8)
        choice.places = [10.0, 7, 12, 10, 20, 18].withUnsafeBytes { Data($0) }
        #expect(choice.moment(at: 9.9) == 7.9 && choice.moment(at: 10) == 7 && choice.moment(at: 11) == 8.5 && choice.moment(at: 16) == 14)
        #expect(choice.moment(at: 20) == 18 && choice.moment(at: 30) == 28)
    }

    #if os(iOS)
    // As a Mac app it stops in the made-up graphics chip of GitHub's Macs, before there is any sound.
    @Test(.enabled(if: isLoud)) func inMPV() async throws {
        UserDefaults.standard.set(false, forKey: "silent")
        defer { UserDefaults.standard.removeObject(forKey: "silent") }
        let store = try #require(UserDefaults(suiteName: name)), player = MPVBackend()
        let model = PlayerModel(item: PlayerItem(url: film("talk.mkv"), title: "A"), mpv: { player }, wishes: TrackWishes(title: "tt1", store: store))
        defer { hidden(model) }
        model.start(outOfSight: false)
        var levels = try await listen(model, player, until: 4).levels
        #expect(abs(try #require(talk(in: levels, after: 1)) - 3) < 0.1)
        // A jump, and faster than it was made.
        model.setSpeed(1.5)
        model.seek(to: 12)
        levels = try await listen(model, player, until: 33).levels
        #expect(abs(try #require(talk(in: levels, after: 11)) - 30) < 0.1)
    }
    #endif

    /// Without a film: what mpv hands to its output, with the clock of that output.
    @Test func whatGoesToTheOutput() async throws {
        PPSound.connect()
        PPSound.forget()
        let renderer = AVSampleBufferAudioRenderer(), clock = AVSampleBufferRenderSynchronizer(), ear = PPEar()
        clock.addRenderer(renderer)
        /// A tenth of a second of talk.
        func send(_ place: Double) throws {
            var description = AudioStreamBasicDescription(mSampleRate: 48000, mFormatID: kAudioFormatLinearPCM, mFormatFlags: kAudioFormatFlagsNativeFloatPacked,
                                                          mBytesPerPacket: 8, mFramesPerPacket: 1, mBytesPerFrame: 8, mChannelsPerFrame: 2, mBitsPerChannel: 32, mReserved: 0)
            let samples: [Float] = (0..<9600).map { place in
                let time = Double(place / 2) / 48000
                return Float(0.3 * sin(2000 * Double.pi * time))
            }
            var kind: CMAudioFormatDescription?, block: CMBlockBuffer?, buffer: CMSampleBuffer?
            CMAudioFormatDescriptionCreate(allocator: nil, asbd: &description, layoutSize: 0, layout: nil, magicCookieSize: 0, magicCookie: nil, extensions: nil, formatDescriptionOut: &kind)
            CMBlockBufferCreateWithMemoryBlock(allocator: nil, memoryBlock: nil, blockLength: 38400, blockAllocator: nil, customBlockSource: nil, offsetToData: 0,
                                               dataLength: 38400, flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &block)
            let whole = try #require(block), known = try #require(kind)
            _ = samples.withUnsafeBytes { CMBlockBufferReplaceDataBytes(with: $0.baseAddress!, blockBuffer: whole, offsetIntoDestination: 0, dataLength: 38400) }
            CMAudioSampleBufferCreateReadyWithPacketDescriptions(allocator: nil, dataBuffer: whole, formatDescription: known, sampleCount: 4800,
                                                                 presentationTimeStamp: CMTime(seconds: place, preferredTimescale: 48000), packetDescriptions: nil, sampleBufferOut: &buffer)
            renderer.enqueue(try #require(buffer))
        }
        for part in 0..<5 { try send(Double(part) / 10) }
        #expect(ear.heard.levels.isEmpty, "nobody said where in the film this is")
        // Its clock stands at 0, and there the film is at 100 seconds, twice as fast.
        PPSound.hear(with: ear, at: 100, speed: 2)
        for part in 5..<10 { try send(Double(part) / 10) }
        let heard = ear.heard.levels
        try #require(abs(heard.count - 5100) <= 1, "\(heard.count), \(clock.currentTime().seconds)")
        #expect(heard[..<5050].allSatisfy(\.isNaN) && heard[5055..<5095].allSatisfy { $0 > -25 })
        renderer.flush()
        for part in 0..<5 { try send(Double(part) / 10) }
        #expect(ear.heard.levels.count == heard.count, "after a jump it has to be said again")
        PPSound.forget()
    }
}
