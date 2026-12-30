import Foundation
import Testing
@testable import PPlay

/// What is most popular in the viewer's country today.
@MainActor
struct ChartsTests {
    private let file = FileManager.default.temporaryDirectory.appending(path: "Charts-\(UUID().uuidString)/Charts.json")

    nonisolated private static func edge(_ rank: Int, id: String?) -> String {
        let number = id.map { "\"\($0)\"" } ?? "null"
        return #"{"streamingChartInfo":{"rank":\#(rank),"trend":"UP"},"node":{"id":"tm1","content":{"title":"Film \#(rank)","originalReleaseYear":2026,"externalIds":{"imdbId":\#(number)}}}}"#
    }

    /// - Parameter first: the number of the first film. The series are 100 further on.
    nonisolated private static func answer(first: Int = 1, count: Int = 10, without gap: Int? = nil) -> Data {
        func list(_ first: Int) -> String {
            (1...count).map { edge($0, id: $0 == gap ? nil : "tt\(first + $0 - 1)") }.joined(separator: ",")
        }
        return Data(#"{"data":{"films":{"edges":[\#(list(first))]},"series":{"edges":[\#(list(first + 100))]}}}"#.utf8)
    }

    /// Answers one after the other, and counts.
    private actor Site {
        var answers: [(Int, Data)]
        private(set) var asked = 0
        init(_ answers: [(Int, Data)]) { self.answers = answers }
        func next() throws -> (status: Int, answer: Data) {
            asked += 1
            guard !answers.isEmpty else { throw URLError(.notConnectedToInternet) }
            let next = answers.removeFirst()
            return (next.0, next.1)
        }
    }

    private final class Clock { var now = Date(timeIntervalSince1970: 1_800_000_000) }

    private func charts(_ site: Site, _ clock: Clock, country: String? = "GB") -> Charts {
        Charts(file: file, country: { country }, post: { _, _ in try await site.next() }, now: { clock.now })
    }

    @Test func readsBothListsWithTheirNumbers() throws {
        let lists = try #require(Charts.read(Self.answer(without: 4)))
        #expect(lists.films.map(\.rank) == [1, 2, 3, 5, 6, 7, 8, 9, 10])
        #expect(lists.films.first == Charts.Entry(rank: 1, id: "tt1", name: "Film 1", year: 2026))
        #expect(lists.series.first?.id == "tt101")
    }

    @Test func halfAListIsNone() {
        #expect(Charts.read(Self.answer(count: 5)) == nil)
        #expect(Charts.read(Data(#"{"errors":[{"message":"Unknown country"}]}"#.utf8)) == nil)
        #expect(Charts.read(Data("<html>".utf8)) == nil)
    }

    @Test func onlyTheCountryIsSent() throws {
        let sent = try #require(Charts.question("GB")), read = try #require(try JSONSerialization.jsonObject(with: sent) as? [String: Any])
        #expect(Set(read.keys) == ["query", "variables"])
        #expect(read["variables"] as? [String: String] == ["country": "GB"])
    }

    @Test func theWeekHasMoreTitles() throws {
        let sent = try #require(Charts.question("GB", .week, count: 40)), words = String(decoding: sent, as: UTF8.self)
        #expect(words.contains("first: 40") && words.contains("WEEKLY_POPULARITY_SAME_CONTENT_TYPE"))
        #expect(Charts.read(Self.answer(count: 40), count: 40)?.films.count == 40)
        #expect(Charts.read(Self.answer(count: 40))?.films.count == 10)
    }

    @Test func aTitleHasItsNumberAmongItsOwnKind() async {
        let charts = charts(Site([(200, Self.answer())]), Clock())
        #expect(charts.isWaiting)
        await charts.look()
        #expect(!charts.isWaiting)
        #expect(charts.rank(of: "tt3", type: "movie") == 3)
        #expect(charts.rank(of: "tt3", type: "series") == nil)
        #expect(charts.rank(of: "tt103", type: "series") == 3)
        #expect(charts.rank(of: "tt50", type: "movie") == nil)
    }

    @Test func asksAgainAfterAFewHoursAndKeepsWhatItHas() async {
        let site = Site([(200, Self.answer()), (200, Self.answer(first: 20)), (500, Data())]), clock = Clock(), charts = charts(site, clock)
        await charts.look()
        await charts.look()
        #expect(await site.asked == 1)
        clock.now += Charts.isFresh + 1
        await charts.look()
        #expect(charts.top(.films)?.first?.id == "tt20")
        clock.now += Charts.isFresh + 1
        await charts.look()
        #expect(charts.top(.films)?.first?.id == "tt20")
        // The site has trouble, so it isn't asked again right away.
        await charts.look(again: true)
        #expect(await site.asked == 3)
    }

    @Test func anOldChartSaysNothingAboutToday() async {
        let clock = Clock(), first = charts(Site([(200, Self.answer())]), clock)
        await first.look()
        #expect(charts(Site([]), clock).top(.films)?.count == 10)
        #expect(charts(Site([]), clock, country: "FR").chart == nil)
        clock.now += Charts.lasts + 1
        #expect(charts(Site([]), clock).chart == nil)
        await first.look()
        #expect(first.chart == nil)
        #expect(!first.isWaiting)
    }

    @Test func withoutACountryNothingIsAsked() async {
        let site = Site([(200, Self.answer())]), charts = charts(site, Clock(), country: nil)
        #expect(!charts.isWaiting)
        await charts.look()
        #expect(await site.asked == 0)
        #expect(charts.chart == nil)
    }
}
