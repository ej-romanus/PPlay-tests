import Foundation
import Testing
@testable import PPlay

@MainActor struct ElsewhereTests {
    private let defaults: UserDefaults
    private let start = Date(timeIntervalSince1970: 1_800_000_000)

    init() throws {
        let name = "ElsewhereTests \(UUID())"
        defaults = try #require(UserDefaults(suiteName: name))
        defaults.removePersistentDomain(forName: name)
    }

    private func kept(_ id: String, _ progress: Double, video: String? = nil) -> KeptTitle {
        KeptTitle(id: id, type: "movie", name: "Film \(id)", shape: .poster, video: video, progress: progress, left: 1800, watched: false, newEpisodes: 0)
    }

    @Test func aFilmThatMovedOnAnotherDeviceIsOffered() {
        let elsewhere = Elsewhere(defaults: defaults)
        elsewhere.look(at: [kept("a", 0.2), kept("b", 0.5)], of: "me")
        #expect(elsewhere.found == nil)
        elsewhere.look(at: [kept("b", 0.7), kept("a", 0.2)], of: "me")
        #expect(elsewhere.found?.id == "b")
        // It stays until something is done about it.
        elsewhere.look(at: [kept("b", 0.7), kept("a", 0.2)], of: "me")
        #expect(elsewhere.found?.id == "b")
        elsewhere.close()
        elsewhere.look(at: [kept("b", 0.7), kept("a", 0.2)], of: "me")
        #expect(elsewhere.found == nil)
    }

    @Test func itIsKnownAfterARestart() {
        Elsewhere(defaults: defaults).look(at: [kept("a", 0.2)], of: "me")
        let later = Elsewhere(defaults: defaults)
        later.look(at: [kept("a", 0.2)], of: "me")
        #expect(later.found == nil)
        later.look(at: [kept("a", 0.3)], of: "me")
        #expect(later.found?.id == "a")
    }

    @Test func whatPlayedHereIsNoNews() {
        let elsewhere = Elsewhere(defaults: defaults)
        elsewhere.look(at: [kept("a", 0.2)], of: "me", now: start)
        elsewhere.plays("a")
        elsewhere.look(at: [kept("a", 0.2)], of: "me", now: start)
        // The last place comes a moment after the film has closed.
        elsewhere.look(at: [kept("a", 0.4)], of: "me", now: start + 2)
        #expect(elsewhere.found == nil)
        elsewhere.look(at: [kept("a", 0.6)], of: "me", now: start + 3600)
        #expect(elsewhere.found?.id == "a")
    }

    /// Its last place was saved, but this list never saw it.
    @Test func aFilmThatPPlayEndedInIsNoNews() {
        let first = Elsewhere(defaults: defaults)
        first.look(at: [kept("a", 0.2)], of: "me")
        first.plays("a")
        let next = Elsewhere(defaults: defaults)
        next.look(at: [kept("a", 0.4)], of: "me", now: start)
        #expect(next.found == nil)
        // The account's answer comes right after that.
        next.look(at: [kept("a", 0.6)], of: "me", now: start + 2)
        #expect(next.found?.id == "a")
    }

    @Test func onlyWhatTheyAreInTheMiddleOfCounts() {
        let elsewhere = Elsewhere(defaults: defaults)
        elsewhere.look(at: [kept("a", 0.2), kept("b", 0)], of: "me")
        // A new episode came out, or was only put first.
        elsewhere.look(at: [kept("b", 0.000_01, video: "b:2"), kept("a", 0.2)], of: "me")
        #expect(elsewhere.found == nil)
        // Something further down isn't what they watched last.
        elsewhere.look(at: [kept("a", 0.2), kept("c", 0.5)], of: "me")
        #expect(elsewhere.found == nil)
    }

    @Test func anotherAccountStartsAnew() {
        let elsewhere = Elsewhere(defaults: defaults)
        elsewhere.look(at: [kept("a", 0.2)], of: "me")
        elsewhere.look(at: [kept("b", 0.2)], of: "you")
        #expect(elsewhere.found == nil)
        elsewhere.look(at: [kept("b", 0.3)], of: "you")
        #expect(elsewhere.found?.id == "b")
        elsewhere.look(at: [kept("b", 0.3)], of: nil)
        #expect(elsewhere.found == nil)
        elsewhere.look(at: [kept("b", 0.4)], of: "you")
        #expect(elsewhere.found == nil)
    }

    @Test func whatIsKeptNamesNoTitle() throws {
        let elsewhere = Elsewhere(defaults: defaults)
        elsewhere.look(at: [kept("tt9000001", 0.2)], of: "me")
        elsewhere.plays("tt9000001")
        let kept = ["KnownPlaces", "OpenPlace"].compactMap { name in defaults.data(forKey: name).map { String(decoding: $0, as: UTF8.self) } ?? defaults.string(forKey: name) }
        #expect(kept.count == 2 && !kept.contains { $0.contains("tt9000001") })
    }
}
