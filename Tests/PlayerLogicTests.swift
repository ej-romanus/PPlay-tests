import Foundation
import Testing
@testable import PPlay

@Suite struct LinkTests {
    @Test(arguments: ["https://example.com/a.mkv", "  https://example.com/a.mkv\n", "example.com/a.mkv"])
    func accepts(_ text: String) { #expect(LinkParser.url(from: text)?.absoluteString == "https://example.com/a.mkv") }

    @Test(arguments: ["http://nas:8080/film.mkv", "http://[fd00::5]/film.mkv", "http://192.168.1.5/film.mkv"])
    func acceptsAServerAtHome(_ text: String) { #expect(LinkParser.url(from: text)?.absoluteString == text) }

    @Test(arguments: ["", "hello", "https://", "not a link", "ftp://example.com/a.mkv", "file:///etc/passwd", "magnet:?xt=urn:btih:abc"])
    func refuses(_ text: String) { #expect(LinkParser.url(from: text) == nil) }

    @Test func titles() {
        #expect(LinkParser.title(for: URL(string: "https://example.com/Big.Buck_Bunny.mkv?token=1")!) == "Big Buck Bunny")
        #expect(LinkParser.title(for: URL(string: "https://example.com/")!) == "example.com")
    }
}

@Suite struct TimeTests {
    @Test func clock() {
        #expect(Clock.text(0) == "0:00")
        #expect(Clock.text(65.9) == "1:05")
        #expect(Clock.text(3661) == "1:01:01")
        #expect(Clock.text(-3) == "0:00")
        #expect(Clock.text(.nan) == "0:00")
    }

    @Test func resume() {
        #expect(Resume.start(position: 5, duration: 100) == 0)
        #expect(Resume.start(position: 50, duration: 100) == 50)
        #expect(Resume.start(position: 96, duration: 100) == 0)
        #expect(Resume.start(position: 50, duration: 0) == 0)
    }

    @Test func end() {
        #expect(Resume.isEnd(position: 7000, duration: 7200))
        #expect(!Resume.isEnd(position: 2400, duration: 7200))
        #expect(Resume.isEnd(position: 1.7, duration: 3))      // the last report comes a moment before
        #expect(Resume.isEnd(position: 40, duration: 0))        // nobody said how long it is
    }

    @Test func onlyADeadLinkLeapsToTheEnd() {
        #expect(Resume.leapsToEnd(from: 3000, to: 6600, duration: 6600))
        #expect(!Resume.leapsToEnd(from: 6599, to: 6600, duration: 6600))
        #expect(!Resume.leapsToEnd(from: 3000, to: 3000, duration: 6600))
        #expect(!Resume.leapsToEnd(from: 0, to: 3, duration: 3))
        #expect(!Resume.leapsToEnd(from: 0, to: 70, duration: 0))
    }
}

@Suite struct InterruptionTests {
    @Test func theSoundStaysBetweenTwoFilms() {
        final class Film {}
        let first = Film(), second = Film(), third = Film()
        var hold = SoundHold()
        hold.opens(first)
        // The next one is on screen before the last one is gone.
        hold.opens(second)
        #expect(hold.closes(first) == .nextHasIt)
        // The add-ons are asked in between.
        hold.expectsMore = true
        #expect(hold.closes(second) == .held)
        hold.opens(third)
        #expect(hold.letGo() == false)
        #expect(hold.closes(third) == .free)
        // Nobody has the next one.
        hold.opens(first)
        hold.expectsMore = true
        _ = hold.closes(first)
        #expect(hold.letGo() && !hold.letGo())
    }

    @Test func resumesWhatItStopped() {
        var state = Interruption()
        state.began(playing: true)
        let resumes = state.ended(shouldResume: true, outOfSight: false)
        #expect(resumes)
    }

    @Test func leavesAPausedFilmPaused() {
        var state = Interruption()
        state.began(playing: false)
        let resumes = state.ended(shouldResume: true, outOfSight: false)
        #expect(!resumes)
    }

    @Test func waitsForTheAppToReturn() {
        var state = Interruption()
        state.began(playing: true)
        let resumes = state.ended(shouldResume: true, outOfSight: true, at: 100)
        #expect(!resumes)
        let first = state.returned(at: 110), second = state.returned(at: 110)
        #expect(first)
        #expect(!second)
    }

    @Test func staysPausedWhenTheAppReturnsMuchLater() {
        var state = Interruption()
        state.began(playing: true)
        _ = state.ended(shouldResume: true, outOfSight: true, at: 100)
        let resumes = state.returned(at: 200)
        #expect(!resumes)
    }

    @Test func theViewersChoiceWins() {
        var state = Interruption()
        state.began(playing: true)
        state.cancel()
        let resumes = state.ended(shouldResume: true, outOfSight: false)
        #expect(!resumes)
    }
}

@Suite struct TrackNameTests {
    @Test func names() {
        #expect(TrackName.text(title: "Commentary", language: "", codec: "aac", number: 2) == "Commentary")
        #expect(TrackName.text(title: "", language: "und", codec: "aac", number: 2) == "Track 2 (AAC)")
        #expect(TrackName.text(title: "", language: "", codec: "", number: 3) == "Track 3")
        #expect(TrackName.text(title: "English (SDH)", language: "en-US", codec: "", number: 3) == "English (SDH)")
        // It counts as Chinese, but a film from Hong Kong has both.
        let cantonese = Spoken.name("yue") ?? ""
        #expect(!cantonese.isEmpty && cantonese != Spoken.name("zh") && Spoken.name("zh", variant: "yue") == cantonese)
        #expect(TrackName.text(title: "", language: "yue", codec: "", number: 2) == cantonese)
        #expect(TrackName.text(title: "", language: "chi", codec: "", number: 1) == Spoken.name("zh"))
        #expect(TrackName.text(title: cantonese, language: "yue-HK", codec: "", number: 2) == cantonese)
        #expect(TrackName.text(title: "", language: "ger", codec: "", number: 4) == TrackName.text(title: "", language: "de", codec: "", number: 4))
    }
}

@Suite struct TrackSoundTests {
    @Test func bothPlayersSayTheSame() {
        #expect(TrackSound(codec: "A_TRUEHD", channels: 8, hasHeight: true).words == "Dolby TrueHD with Atmos, 7.1")
        #expect(TrackSound(codec: "truehd", profile: "Dolby TrueHD + Dolby Atmos", channels: 8).words == "Dolby TrueHD with Atmos, 7.1")
        #expect(TrackSound(codec: "A_DTS/LOSSLESS", channels: 8, hasHeight: true).words == "DTS:X, 7.1")
        for codec in ["A_EAC3", "eac3", "ec-3"] { #expect(TrackSound(codec: codec, channels: 6).words == "Dolby Digital Plus, 5.1") }
        for codec in ["A_AAC/MPEG4/LC", "aac", "aac ", "mp4a"] { #expect(TrackSound(codec: codec, channels: 2).words == "AAC, stereo") }
        for codec in ["A_PCM/INT/LIT", "pcm_s24le"] { #expect(TrackSound(codec: codec, channels: 1).words == "PCM, mono") }
    }

    @Test func saysOnlyWhatIsKnown() {
        #expect(TrackSound().words.isEmpty)
        #expect(TrackSound(isSeparate: true).words == "separate file")
        #expect(TrackSound(codec: "dts", profile: "DTS-HD MA", channels: 6).words == "DTS-HD MA, 5.1")
        #expect(TrackSound(codec: "dts", channels: 4).words == "DTS, 4 channels")
        #expect(TrackSound(codec: "A_DTS/LOSSLESS").words == "DTS-HD MA")
        #expect(TrackSound(codec: "dts", profile: "DTS-HD HRA", channels: 7).words == "DTS-HD HRA, 6.1")
        #expect(TrackSound(codec: "dts", profile: "DTS-HD MA + DTS:X", channels: 8).words == "DTS:X, 7.1")
        #expect(TrackSound(codec: "wmapro", channels: 6).words == "WMAPRO, 5.1")
    }

    @Test func hasTheMarkOfItsMakers() {
        #expect(TrackSound(codec: "A_TRUEHD", channels: 8, hasHeight: true).badge == .init(words: "Dolby TrueHD with Atmos, 7.1, lossless", shape: .mark("mark-dolby"), text: "Lossless Atmos 7.1"))
        #expect(TrackSound(codec: "dts", channels: 6).badge == .init(words: "DTS, 5.1", shape: .mark("mark-dts"), text: "5.1"))
        #expect(TrackSound(codec: "aac", channels: 2).badge?.shape == .line)
        #expect(TrackSound(codec: "wmapro", channels: 6).badge == .init(words: "WMAPRO, 5.1", shape: .plain, text: "WMAPRO, 5.1"))
        #expect(TrackSound().badge == nil)
        #expect(TrackSound(isSeparate: true).badge == nil)
    }

    @Test func voicesAreKeptUnlessTheViewerSaysOtherwise() {
        let before = SoundSettings.keepsVoices
        defer { SoundSettings.keepsVoices = before }
        UserDefaults.standard.removeObject(forKey: SoundSettings.voicesKey)
        #expect(SoundSettings.keepsVoices)
        SoundSettings.keepsVoices = false
        #expect(!SoundSettings.keepsVoices)
    }
}

@Suite struct RecentLinksTests {
    private func store() -> UserDefaults {
        let name = "PPlayTests." + UUID().uuidString
        return UserDefaults(suiteName: name)!
    }

    @Test func remembersThePlaceAcrossLaunches() {
        let defaults = store(), url = URL(string: "https://example.com/a.mkv")!
        let first = RecentLinks(defaults: defaults)
        #expect(first.open(url).start == 0)
        first.progress(url, position: 300, duration: 1000)
        #expect(RecentLinks(defaults: defaults).open(url).start == 300)
    }

    @Test func newestFirstWithoutRepeatsAndLimited() {
        let recents = RecentLinks(defaults: store())
        for number in 0..<40 { _ = recents.open(URL(string: "https://example.com/\(number).mkv")!) }
        _ = recents.open(URL(string: "https://example.com/39.mkv")!)
        _ = recents.open(URL(string: "https://example.com/20.mkv")!)
        #expect(recents.links.count == RecentLinks.limit)
        #expect(recents.links[0].url.lastPathComponent == "20.mkv")
        #expect(Set(recents.links.map(\.url)).count == RecentLinks.limit)
    }

    @Test func survivesDamagedData() {
        let defaults = store()
        defaults.set(Data("nonsense".utf8), forKey: "RecentLinks")
        #expect(RecentLinks(defaults: defaults).links.isEmpty)
    }
}

@Suite struct SpeedTests {
    @Test func onlyShortVideosDragToTheExactFrame() {
        #expect(Dragging.needsExactPlace(duration: 1000, way: 400))
        #expect(!Dragging.needsExactPlace(duration: 5400, way: 2000))
        #expect(!Dragging.needsExactPlace(duration: 5400, way: -2000))
    }

    @Test func aShortDragIsExactInAFilmToo() {
        #expect(Dragging.needsExactPlace(duration: 7200, way: 60))
        #expect(Dragging.needsExactPlace(duration: 7200, way: -48))
    }

    @Test func stopwatchKeepsTheFirstStop() {
        var watch = Stopwatch()
        watch.stop(at: 5)
        #expect(watch.seconds == nil)
        watch.start(at: 10)
        #expect(watch.seconds == nil)
        watch.stop(at: 12)
        watch.stop(at: 20)
        #expect(watch.seconds == 2)
    }

    @Test func stepsAreCountedFromTheStart() {
        var watch = StepWatch()
        watch.note("early", at: 4)
        #expect(watch.words == "nothing done")
        watch.start(at: 10)
        watch.note("given", at: 10.42)
        watch.note("ready", at: 11.08)
        #expect(watch.words == "given 0.4 s, ready 1.1 s")
        watch.start(at: 20)
        #expect(watch.words == "nothing done")
    }

    @Test func saysHowMuchWasInHand() {
        var film = InHand()
        film.stops(with: 3)
        #expect(film.words == "in hand 3 s when it stopped")
        film.starts(at: 100)
        #expect(film.words == nil && !film.looks(at: 104.9))
        film.has(6.2, at: 105)
        film.has(9, at: 106)
        #expect(film.words == "in hand 6 s after 5 s")
        film.has(4, at: 110.2)
        film.stops(with: -0.1)
        #expect(film.words == "in hand 6, 4 s after 5, 10 s and 0 s when it stopped")
        film.has(2, at: 125)
        film.has(1, at: 130)
        #expect(film.words == "in hand 6, 4, 2 s after 5, 10, 20 s and 0 s when it stopped")
        film.starts(at: 200)
        #expect(film.words == nil)
    }

    @Test func namesTheDecoder() {
        #expect(PlaybackInfo.decoder("videotoolbox") == "Hardware")
        #expect(PlaybackInfo.decoder("no") == "Software")
        #expect(PlaybackInfo.decoder("—") == "Not started")
    }
}

struct PlayerLogTests {
    @Test func saysWherePicturesCameLate() {
        func load(_ skipped: Int, _ late: Int) -> PictureLoad {
            PictureLoad(milliseconds: 24.8, limit: 41.7, skipped: skipped, late: late, usesNeuralEngine: true, engineShare: 0.8)
        }
        var late = LatePictures()
        let start = Date.now
        #expect(late.begins("without a panel", nil, at: start) == nil)
        #expect(late.begins("under more", load(2, 1), at: start + 60)
            == "Late pictures, without a panel, 60 s: 2 skipped and 1 late, shaders 25 of 41 ms, neural engine 80%")
        #expect(late.begins("without a panel", load(2, 1), at: start + 70) == nil, "none was late under it")
        // Other shaders began to count anew.
        #expect(late.begins("under picture", load(1, 0), at: start + 80)?.contains("without a panel, 10 s: 1 skipped and 0 late") == true)
        #expect(late.begins(nil, load(4, 0), at: start + 85)?.contains("under picture, 5 s: 3 skipped") == true)
        #expect(late.begins("under more", load(9, 9), at: start + 90) == nil, "nothing was counted before it")
        // What was made ahead is gone after a change, so some come late for that alone.
        let changed = PictureLoad(milliseconds: 20, limit: 40, skipped: 10, late: 12, usesNeuralEngine: false, changes: 2)
        #expect(late.begins("without a panel", changed, at: start + 95)?.hasSuffix("shaders 20 of 40 ms, shaders changed 2 times") == true)
        #expect(late.begins(nil, PictureLoad(milliseconds: 20, limit: 40, skipped: 11, late: 12, usesNeuralEngine: false, changes: 2), at: start + 99)?.contains("changed") == false)
    }

    @Test func keepsTheLastLinesAndNoAddresses() throws {
        let file = URL.temporaryDirectory.appending(path: "\(UUID().uuidString)/players.txt")
        func lines() throws -> [Substring] {
            PlayerLog.finish()
            return try String(contentsOf: file, encoding: .utf8).split(separator: "\n")
        }
        for number in 1...100 { PlayerLog.note("line \(number)", in: file) }
        #expect(try lines().count == 100 && lines().first?.hasSuffix("Z line 1") == true && lines().last?.hasSuffix("Z line 100") == true)
        // When it gets too long, the older half goes.
        for number in 101...200 { PlayerLog.note("line \(number)", in: file, most: 4000) }
        let left = try lines()
        #expect(left.count < 150 && left.count > 40 && left.last?.hasSuffix("Z line 200") == true)
        #expect(left.allSatisfy { $0.contains("Z line ") && $0.hasPrefix("20") }, "whole lines only")
        #expect(Set(left).count == left.count)
        let inner = NSError(domain: "Inner", code: -5), link = URL(string: "https://films.example/secret")!
        let error = NSError(domain: NSURLErrorDomain, code: -1001, userInfo: [NSURLErrorFailingURLErrorKey: link, NSUnderlyingErrorKey: inner])
        #expect(PlayerLog.words(error) == "NSURLErrorDomain -1001 < Inner -5")
        #expect(PlayerLog.words(Film(codec: .h264, bits: 10, isRedrawn: true)) == "h264 10 bits 1920x1080 sdr, stored again")
    }
}
