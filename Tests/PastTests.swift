import Foundation
import Testing
@testable import PPlay

/// The words and months of the page with what someone has watched.
struct PastTests {
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC") ?? .current
        return calendar
    }()

    private func entry(_ id: String, _ last: Double?) -> WatchedPast.Entry {
        let title = KeptTitle(id: id, type: "movie", name: id, poster: nil, shape: .poster, video: nil, season: nil, episode: nil, progress: 0, left: nil,
                              watched: true, newEpisodes: 0)
        return WatchedPast.Entry(title: title, seconds: 0, last: last.map(Date.init(timeIntervalSince1970:)))
    }

    private func figures(hours: Double, films: Int, series: Int) -> [String] {
        PastWords.figures(WatchedPast(seconds: hours * 3600, films: films, series: series, most: [], titles: [])).map { "\($0.number) \($0.name)" }
    }

    @Test func numbersSayWhatTheyCount() {
        #expect(figures(hours: 212.4, films: 38, series: 9) == ["212 hours", "38 films", "9 series"])
        #expect(figures(hours: 1, films: 1, series: 0) == ["1 hour", "1 film"])
        #expect(figures(hours: 0.5, films: 0, series: 1) == ["30 minutes", "1 series"])
        // Marked as watched elsewhere, without ever playing.
        #expect(figures(hours: 0, films: 2, series: 0) == ["2 films"])
    }

    @Test func manyHoursAreDaysToo() {
        #expect(PastWords.days(23 * 3600) == nil)
        #expect(PastWords.days(48 * 3600) == "That is 2 days.")
        #expect(PastWords.days(212 * 3600) == "That is 8 days and 20 hours.")
        #expect(PastWords.days(25 * 3600) == "That is 1 day and 1 hour.")
    }

    @Test func aPosterSaysHowLong() {
        #expect(PastWords.time(10) == nil)
        #expect(PastWords.time(48 * 60) == "48 min")
        #expect(PastWords.time(95 * 60) == "1 h 35 min")
        #expect(PastWords.time(31.6 * 3600) == "31 h")
    }

    @Test func eachMonthHasItsTitlesInTheirOrder() {
        // The 5th of December and the 30th and 2nd of November 2026.
        let titles = [entry("a", 1_796_464_800), entry("b", 1_796_032_800), entry("c", 1_793_613_600), entry("d", nil)]
        let months = PastWords.months(titles, calendar: calendar)
        #expect(months.map(\.id) == ["2026-12", "2026-11", ""])
        #expect(months.map { $0.titles.map(\.id) } == [["a"], ["b", "c"], ["d"]])
        #expect(months.last?.name == "Some time ago" && months.first?.name.contains("2026") == true)
    }

    @Test func manyFilmsMarkedAtOnceAreNoMonth() {
        let titles = (0..<4).map { entry("m\($0)", 1_796_464_800 + Double($0)) } + [entry("b", 1_796_032_800), entry("d", nil)]
        let months = PastWords.months(titles, calendar: calendar)
        #expect(months.map(\.id) == ["2026-11", "", "by hand"])
        #expect(months.last?.titles.count == 4)
        // Three may have been seen that day.
        #expect(PastWords.months(Array(titles.dropFirst()), calendar: calendar).map(\.id) == ["2026-12", "2026-11", ""])
    }
}
