import Foundation
import Testing
@testable import PPlay

@Suite struct TelevisionStepsTests {
    private func film(_ codec: Film.Codec, _ light: Film.Light = .sdr, height: Int = 1080, dolby: Int = 0) -> Film {
        Film(codec: codec, width: height * 16 / 9, height: height, bits: light == .sdr ? 8 : 10, dolbyProfile: dolby, light: light)
    }

    private func sight(after seconds: TimeInterval, visits: Int = 1, picture: Bool = false, quiet: TimeInterval = 0, error: Bool = false,
                       stuck: Bool = false, loading: Bool = false) -> TelevisionSight.Verdict {
        TelevisionSight(seconds: seconds, hasDoor: true, visits: visits, askedForPicture: picture, quiet: quiet, hasError: error, isStuck: stuck, isLoading: loading).verdict
    }

    @Test func aTelevisionThatNeverComesCannotReachThisDevice() {
        #expect(sight(after: 5, visits: 0, quiet: 5) == .wait)
        #expect(sight(after: 11, visits: 0, quiet: 11) == .unreachable)
        #expect(sight(after: 2, visits: 0, quiet: 2, error: true) == .unreachable)
    }

    @Test func aTelevisionThatOnlyReadsTheListsRefusesTheFilm() {
        #expect(sight(after: 5, quiet: 5) == .wait)
        #expect(sight(after: 20, quiet: 3) == .wait)        // it still asks
        #expect(sight(after: 7, quiet: 7) == .refused)
        #expect(sight(after: 1, error: true) == .refused)
    }

    @Test func aSlowTelevisionThatHasTheFirstPartsGetsItsTime() {
        #expect(sight(after: 25, picture: true, quiet: 20) == .wait)
        #expect(sight(after: 40, picture: true, quiet: 2) == .wait)
        #expect(sight(after: 40, picture: true, quiet: 20, loading: true) == .wait)
        #expect(sight(after: 40, picture: true, quiet: 20) == .refused)
    }

    /// A film whose server says nothing is no television's fault.
    @Test func aStuckFilmDecidesNothing() {
        #expect(sight(after: 60, visits: 0, quiet: 60, error: true, stuck: true) == .wait)
        #expect(sight(after: 60, quiet: 60, stuck: true) == .wait)
    }

    @Test func aFilmFromItsOwnAddressIsOnlyJudgedByTime() {
        #expect(TelevisionSight(seconds: 20, hasDoor: false).verdict == .wait)
        #expect(TelevisionSight(seconds: 31, hasDoor: false).verdict == .refused)
        #expect(TelevisionSight(seconds: 1, hasDoor: false, hasError: true).verdict == .refused)
    }

    /// A film that has played there for a while stops for another reason, as when the network goes.
    @Test func onlyWhatHasNotPlayedThereSaysSomethingAboutATelevision() {
        #expect(TelevisionTrouble(hasMoved: false, hasError: true).isTelevisions)
        #expect(TelevisionTrouble(hasMoved: false, isStuck: true).isTelevisions)
        #expect(!TelevisionTrouble(hasMoved: false).isTelevisions)
        #expect(!TelevisionTrouble(hasMoved: true, hasError: true).isTelevisions)
        #expect(!TelevisionTrouble(hasMoved: true, isStuck: true).isTelevisions)
        #expect(!TelevisionTrouble(hasMoved: true, isItsOwnFile: true, hasError: true, isConnection: true).isTelevisions)
        #expect(TelevisionTrouble(hasMoved: true, isItsOwnFile: true, hasError: true).isTelevisions)
        #expect(TelevisionTrouble(hasMoved: true, hasError: true, isRefusal: true).isTelevisions)
    }

    @Test func eachStepAsksForLess() {
        #expect(TelevisionStep.full.next(canSimplify: true) == .plain)
        #expect(TelevisionStep.plain.next(canSimplify: true) == .simple)
        #expect(TelevisionStep.plain.next(canSimplify: false) == nil)
        #expect(TelevisionStep.simple.next(canSimplify: true) == nil)
    }

    private func memory() throws -> TelevisionMemory {
        let name = "steps \(UUID().uuidString)"
        return TelevisionMemory(store: try #require(UserDefaults(suiteName: name)))
    }

    @Test func rememberWhatWorkedForAMonth() throws {
        let memory = try memory(), hdr = TelevisionMemory.kind(of: film(.hevc, .pq, height: 2160)), plain = TelevisionMemory.kind(of: film(.h264))
        let start = Date(timeIntervalSince1970: 1_000_000)
        #expect(memory.step(for: "tv", hdr, at: start) == .full)
        memory.keep(.plain, for: "tv", hdr, at: start)
        #expect(memory.step(for: "tv", hdr, at: start) == .plain)
        // Another kind of film, another television, and none.
        #expect(memory.step(for: "tv", plain, at: start) == .full)
        #expect(memory.step(for: "other", hdr, at: start) == .full)
        #expect(memory.step(for: nil, hdr, at: start) == .full)
        // Watching with it doesn't make it last any longer.
        memory.keep(.plain, for: "tv", hdr, at: start + 29 * 24 * 3600)
        #expect(memory.step(for: "tv", hdr, at: start + 31 * 24 * 3600) == .full)
        memory.keep(.simple, for: "tv", hdr, at: start)
        memory.keep(.full, for: "tv", hdr, at: start)
        #expect(memory.step(for: "tv", hdr, at: start) == .full)
    }

    /// Every episode would otherwise stand still for half a minute first.
    @Test func remembersATelevisionThatTakesNoFiles() throws {
        let memory = try memory(), start = Date(timeIntervalSince1970: 1_000_000)
        #expect(!memory.refusesFile(for: "tv", "h264", at: start))
        memory.keepRefusedFile(for: "tv", "h264", at: start)
        memory.keep(.full, for: "tv", "h264", at: start)        // from the converter it plays as a whole
        #expect(memory.refusesFile(for: "tv", "h264", at: start))
        #expect(memory.step(for: "tv", "h264", at: start) == .full)
        #expect(!memory.refusesFile(for: "tv", "hevc", at: start) && !memory.refusesFile(for: "other", "h264", at: start))
        #expect(!memory.refusesFile(for: "tv", "h264", at: start + 31 * 24 * 3600))
    }

    @Test func keepsFewAndNoNames() throws {
        let memory = try memory()
        for number in 0..<30 { memory.keep(.plain, for: "Bedroom \(number)", "h264", at: Date(timeIntervalSince1970: Double(number))) }
        let kept = try #require(memory.store.dictionary(forKey: TelevisionMemory.key))
        #expect(kept.count == TelevisionMemory.most)
        #expect(!kept.keys.contains { $0.contains("Bedroom") })
        #expect(memory.step(for: "Bedroom 29", "h264", at: Date(timeIntervalSince1970: 30)) == .plain)
        #expect(memory.step(for: "Bedroom 0", "h264", at: Date(timeIntervalSince1970: 30)) == .full)
    }

    @Test func filmsOfOneKindAreAlike() {
        #expect(TelevisionMemory.kind(of: film(.hevc, .pq, height: 2160)) != TelevisionMemory.kind(of: film(.hevc, .pq, height: 2160, dolby: 8)))
        #expect(TelevisionMemory.kind(of: film(.h264)) == TelevisionMemory.kind(of: film(.h264, height: 720)))
        #expect(TelevisionMemory.kind(of: film(.h264)) != TelevisionMemory.kind(of: film(.h264, height: 2160)))
    }

    @Test func hearsWhatATelevisionAsksFor() {
        var heard = Doorway.Heard()
        #expect(!heard.askedForPicture && heard.words == "nobody came to the door")
        heard.visits = 1
        for name in ["master.m3u8", "v.m3u8", "v.mp4", "a0_0.m4s", "s1_0.vtt"] {
            heard.hear("GET /secret/\(name) HTTP/1.1\r\nHost: a\r\nuser-agent: AppleCoreMedia/1.0 (Apple TV; U)", isList: true, at: 5)
        }
        #expect(!heard.askedForPicture)
        #expect(heard.paths == ["v.mp4", "a0_0.m4s", "s1_0.vtt"])
        heard.hear("GET /secret/v_12.m4s HTTP/1.1", isList: true, at: 9)
        #expect(heard.askedForPicture && heard.askedAt == 9 && heard.isAppleTV)
        #expect(!heard.words.contains("secret"))
    }

    /// The name of a torrent's file is in its address.
    @Test func saysNothingOfAFilmsName() {
        var heard = Doorway.Heard()
        heard.hear("GET /secret/Some%20Film.mp4 HTTP/1.1\r\nUser-Agent: WebOS", isList: false, at: 1)
        #expect(heard.askedForPicture && heard.paths == ["film"] && !heard.isAppleTV)
    }

    @Test func knowsTheErrorOfATelevision() {
        let inside = NSError(domain: "CoreMediaErrorDomain", code: -12269)
        let refused = NSError(domain: "AVFoundationErrorDomain", code: -11870, userInfo: [NSUnderlyingErrorKey: inside])
        #expect(AppleBackend.isTelevisionsRefusal(refused))
        #expect(AppleBackend.isTelevisionsRefusal(NSError(domain: "Other", code: 1, userInfo: [NSUnderlyingErrorKey: refused])))
        #expect(!AppleBackend.isTelevisionsRefusal(inside) && !AppleBackend.isTelevisionsRefusal(nil))
    }
}
