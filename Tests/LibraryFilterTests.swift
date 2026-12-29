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

    @Test func aPosterSaysHowFarTheViewerIs() {
        var film = title("Heat", watched: true)
        #expect(film.isSeen && !film.isBegun && film.news == nil)
        film.progress = 0.4         // for the second time
        #expect(!film.isSeen && film.isBegun)
        film.progress = 0.95        // the credits
        #expect(film.isSeen && !film.isBegun)
        var series = title("Dark", watched: true)
        series.type = "series"
        #expect(!series.isSeen, "it counts as watched from its first episode on")
        series.newEpisodes = 1
        #expect(series.news == "New episode")
        series.newEpisodes = 3
        #expect(series.news == "3 new")
    }

    @Test func severalArePickedAtOnce() {
        var picking = LibraryPicking()
        var all = [title("Heat"), title("Amélie", watched: true), title("Dark")]
        all[2].type = "series"
        #expect(!picking.hasAll(of: all) && !picking.hasAll(of: []))
        picking.tap(all[0].id)
        picking.tap(all[2].id)
        #expect(picking.picked(of: all).map(\.name) == ["Heat", "Dark"])
        #expect(LibraryPicking.films(picking.picked(of: all)).map(\.name) == ["Heat"], "a series is marked on its page")
        picking.tap(all[0].id)
        #expect(picking.picked(of: all).map(\.name) == ["Dark"] && LibraryPicking.names(picking.picked(of: all)) == "Dark")
        picking.tapAll(of: all)
        #expect(picking.hasAll(of: all) && LibraryPicking.names(all) == "3 titles")
        // Another list, or one that was removed on another device.
        picking.keep(only: Array(all.prefix(2)))
        #expect(picking.ids == [all[0].id, all[1].id])
        picking.tapAll(of: Array(all.prefix(2)))
        #expect(picking.ids.isEmpty)
    }
}
