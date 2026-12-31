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
        #expect(names("lord", .notStarted) == [all[2].name])
        #expect(names("", .watched) == [all[1].name])
        #expect(names("matrix").isEmpty)
        #expect(!LibraryFilter(text: " ").isOn && LibraryFilter(seen: .watched).isOn)
    }

    @Test func findsThemLikeTheSearchPage() async {
        let all = ["Titanic", "Spider-Man", "WALL·E", "Fast & Furious", "Ocean’s Eleven", "Amélie", "The Regent Glass", "It", "Mad Max", "It Follows"].map { title($0) }
        let known = await LibraryFilter.names(all.map(\.name))
        func names(_ text: String) -> [String] { LibraryFilter(text: text).of(all, names: known).map(\.name) }
        #expect(names("spiderman") == ["Spider-Man"] && names("walle") == ["WALL·E"] && names("fast and furious") == ["Fast & Furious"])
        #expect(names("oceans") == ["Ocean’s Eleven"] && names("amelie") == ["Amélie"] && names("regent glass") == ["The Regent Glass"])
        #expect(names("it") == ["It", "It Follows"], "and not Titanic")
        #expect(names("tanic") == ["Titanic"] && names("axe").isEmpty && names("") == all.map(\.name))
    }

    @Test func everyTitleIsInOneGroup() {
        func film(_ progress: Double, watched: Bool, begun: Bool) -> KeptTitle {
            KeptTitle(id: "f", type: "movie", name: "Heat", shape: .poster, progress: progress, watched: watched, newEpisodes: 0, begun: begun)
        }
        #expect(film(0, watched: false, begun: false).seen == .notStarted)
        #expect(film(0.4, watched: false, begun: true).seen == .started)
        #expect(film(0.4, watched: true, begun: true).seen == .started, "for the second time")
        #expect(film(0.95, watched: true, begun: true).seen == .watched, "only the credits are left")
        #expect(film(0, watched: true, begun: false).seen == .watched)
        // The core doesn't know the length of the next episode yet, or only that some were marked.
        var series = film(0, watched: true, begun: true)
        series.type = "series"
        #expect(series.seen == .started)
        series.watched = false
        #expect(series.seen == .started)
        (series.watched, series.begun) = (true, false)
        #expect(series.seen == .watched, "nothing is left")
        series.newEpisodes = 1
        #expect(series.seen == .started)
        // What was saved before the core said it.
        #expect(title("Heat").seen == .notStarted && title("Heat", watched: true).seen == .watched)
    }

    @Test func anOrderIsAlwaysTheSame() {
        func kept(_ name: String, added: Double?, times: Int) -> KeptTitle {
            KeptTitle(id: name, type: "movie", name: name, shape: .poster, progress: 0, watched: times > 0, newEpisodes: 0, times: times, added: added)
        }
        let all = [kept("Dark", added: 30, times: 0), kept("The Glass Regent", added: 10, times: 2), kept("Amélie", added: nil, times: 0),
                   kept("Heat", added: 30, times: 5), kept("a hard day", added: 20, times: 0)]
        func names(_ order: LibraryOrder, _ titles: [KeptTitle]) -> [String] { order.sorted(titles).map(\.name) }
        for titles in [all, all.reversed(), [all[2], all[4], all[0], all[3], all[1]]] {
            #expect(names(.added, titles) == ["Dark", "Heat", "a hard day", "The Glass Regent", "Amélie"])
            #expect(names(.name, titles) == ["Amélie", "Dark", "The Glass Regent", "a hard day", "Heat"])
            #expect(names(.nameReversed, titles) == names(.name, titles).reversed())
            #expect(names(.timesWatched, titles).prefix(2) == ["Heat", "The Glass Regent"])
            #expect(names(.lastWatched, titles) == titles.map(\.name))
        }
        // Those that were watched as often stay as the core has them, the last watched first.
        #expect(names(.timesWatched, all).suffix(3) == ["Dark", "Amélie", "a hard day"])
    }

    @Test func onlyAFewTitlesMove() {
        let ids = (0..<40).map(String.init)
        #expect(LibraryPicking.isSmall(from: ids, to: Array(ids.dropFirst())) && LibraryPicking.isSmall(from: Array(ids.dropLast(12)), to: ids))
        #expect(!LibraryPicking.isSmall(from: ids, to: ids) && !LibraryPicking.isSmall(from: Array(ids.dropLast(13)), to: ids))
        #expect(!LibraryPicking.isSmall(from: ids, to: ids.map { "\($0)x" }))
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
        #expect(picking.picked(of: all).map(\.name) == ["Dark"])
        picking.tapAll(of: all)
        #expect(picking.hasAll(of: all))
        // Another list, or one that was removed on another device.
        picking.keep(only: Array(all.prefix(2)))
        #expect(picking.ids == [all[0].id, all[1].id])
        picking.tapAll(of: Array(all.prefix(2)))
        #expect(picking.ids.isEmpty)
    }
}
