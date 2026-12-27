import Foundation
import Testing
@testable import PPlay

@MainActor struct UnwantedTests {
    private func poster(_ id: String) -> Poster { Poster(id: id, type: "movie", name: "Film \(id)", shape: .poster) }

    private func board(_ ids: [String]) -> [BoardRow] {
        [BoardRow(id: "a", name: "New", type: "movie", addon: "Films", state: .ready, problem: nil, items: ids.map(poster))]
    }

    @Test func staysAfterARestartAndCanBeTakenBack() throws {
        let name = "Unwanted-\(UUID())", defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        let first = Unwanted(defaults: defaults)
        first.add(poster("1"))
        first.add(poster("2"))
        first.add(poster("1"))
        #expect(first.titles.map(\.id) == ["2", "1"])

        let next = Unwanted(defaults: defaults)
        #expect(next.titles.map(\.name) == ["Film 2", "Film 1"])
        #expect(next.ids == ["1", "2"])
        next.remove("2")
        #expect(Unwanted(defaults: defaults).ids == ["1"])
        next.remove("1")
        #expect(defaults.data(forKey: Unwanted.key) == nil)
    }

    @Test func homeDoesNotShowThem() {
        let shown = HomeShown(HomeNow(board: board(["1", "2", "3"]), unwanted: ["1"]), before: nil)
        #expect(shown.rows.first?.items.map(\.id) == ["2", "3"])
        #expect(shown.featured?.id == "2")
    }

    @Test func aRowWithNothingElseGoes() {
        #expect(HomeShown(HomeNow(board: board(["1"]), unwanted: ["1"]), before: nil).rows.isEmpty)
    }

    @Test func aRowThatStillLoadsStays() {
        let loading = BoardRow(id: "a", name: "New", type: "movie", addon: "Films", state: .loading, problem: nil, items: [])
        #expect(HomeShown(HomeNow(board: [loading], unwanted: ["1"]), before: nil).rows.count == 1)
    }
}
