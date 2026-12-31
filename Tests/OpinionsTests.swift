import Foundation
import Testing
@testable import PPlay

@MainActor struct OpinionsTests {
    private func poster(_ id: String) -> Poster { Poster(id: id, type: "movie", name: "Film \(id)", shape: .poster, genres: ["Drama"]) }

    private func with(_ body: (UserDefaults) throws -> Void) throws {
        let name = "Opinions-\(UUID())", defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        try body(defaults)
    }

    @Test func staysAfterARestartAndCanBeChangedAndTakenBack() throws {
        try with { defaults in
            let opinions = Opinions(defaults: defaults, unwanted: Unwanted(defaults: defaults))
            opinions.say(.like, of: poster("1"))
            opinions.say(.love, of: poster("2"))
            opinions.say(.love, of: poster("1"))
            #expect(opinions.titles(.love).map(\.id) == ["1", "2"] && opinions.titles(.like).isEmpty)

            let next = Opinions(defaults: defaults, unwanted: Unwanted(defaults: defaults))
            #expect(next.of("1") == .love && next.of("2") == .love && next.of("3") == nil)
            #expect(next.titles(.love).first?.genres == ["Drama"])
            next.say(nil, of: poster("1"))
            next.say(nil, of: poster("2"))
            #expect(next.of("1") == nil && defaults.data(forKey: Opinions.key) == nil)
        }
    }

    @Test func aTitleIsNeverBothLikedAndUnwanted() throws {
        try with { defaults in
            let unwanted = Unwanted(defaults: defaults), opinions = Opinions(defaults: defaults, unwanted: unwanted)
            opinions.say(.love, of: poster("1"))
            opinions.say(.not, of: poster("1"))
            #expect(unwanted.ids == ["1"] && opinions.liked.isEmpty && opinions.of("1") == .not)
            opinions.say(.like, of: poster("1"))
            #expect(unwanted.ids.isEmpty && opinions.of("1") == .like)
            // From the menu of its poster.
            opinions.say(.not, of: poster("1"))
            unwanted.remove("1")
            #expect(opinions.of("1") == nil)
        }
    }

    @Test func theOldestGo() throws {
        try with { defaults in
            let opinions = Opinions(defaults: defaults, unwanted: Unwanted(defaults: defaults))
            for number in 0..<(Opinions.most + 3) { opinions.say(.like, of: poster("\(number)")) }
            #expect(opinions.liked.count == Opinions.most && opinions.of("2") == nil && opinions.of("3") == .like)
        }
    }

    @Test func theDotsFlyOffOneAfterAnother() {
        let start = (0..<8).map { Burst.way($0, at: 0.02) }
        #expect(start.contains { $0 > 0 } && start.contains(0))
        #expect((0..<8).allSatisfy { Burst.way($0, at: 0) == 0 && Burst.way($0, at: Burst.whole) == 1 })
    }
}

/// Where the row for something loved goes, so that nothing in sight moves.
struct LowestRowTests {
    @Test func followsTheViewerDownAndUp() {
        #expect(EndlessRows.lowest(nil, reached: 2) == 2)
        #expect(EndlessRows.lowest(2, reached: 3) == 3)
        // Back up from far below, a few under the one that came are in sight too.
        #expect(EndlessRows.lowest(30, reached: 10) == 16)
        #expect(EndlessRows.lowest(16, reached: 9) == 15)
        #expect(EndlessRows.lowest(3, reached: 1) == 3)
    }
}
