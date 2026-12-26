import Foundation
import Testing
@testable import PPlay

@Suite struct LibraryFilterTests {
    private func title(_ name: String, watched: Bool = false) -> KeptTitle {
        KeptTitle(id: name, type: "movie", name: name, shape: .poster, progress: 0, watched: watched, newEpisodes: 0)
    }

    @Test func findsNamesByTheirWords() {
        let all = [title("Amélie"), title("The Lord of the Rings: The Two Towers", watched: true), title("Lords of Dogtown")]
        func names(_ text: String, _ seen: LibraryFilter.Seen? = nil) -> [String] { LibraryFilter(text: text, seen: seen).of(all).map(\.name) }
        #expect(names("") == all.map(\.name) && names("  ") == all.map(\.name))
        #expect(names("amelie") == ["Amélie"])
        #expect(names("towers lord ") == [all[1].name])
        #expect(names("lord") == [all[1].name, all[2].name])
        #expect(names("lord", .notWatched) == [all[2].name])
        #expect(names("", .watched) == [all[1].name])
        #expect(names("matrix").isEmpty)
        #expect(!LibraryFilter(text: " ").isOn && LibraryFilter(seen: .watched).isOn)
    }
}
