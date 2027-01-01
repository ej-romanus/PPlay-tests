import Foundation
import Observation
import Testing
@testable import PPlay

struct CalendarTests {
    /// - Parameter first: 1 is Sunday, 2 Monday, 7 Saturday.
    private func calendar(_ zone: String = "UTC", first: Int = 2, locale: String = "en_GB") -> Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: zone) ?? .gmt
        calendar.locale = Locale(identifier: locale)
        calendar.firstWeekday = first
        return .viewers(like: calendar)
    }

    private func moment(_ text: String) throws -> Date { try Date(text, strategy: .iso8601) }

    private func numbers(_ week: Week?, _ calendar: Calendar) -> [Int] { (week?.days ?? []).map { calendar.component(.day, from: $0) } }

    private func coming(_ id: String, _ released: String, name: String? = "Reply", season: Int? = 2,
                        episode: Int? = 1) throws -> CalendarMonth.Coming {
        CalendarMonth.Coming(id: id, title: "kestrel", type: "series", name: "Kestrel Station", episodeName: name, season: season,
                             episode: episode, released: try moment(released))
    }

    private func december(_ episodes: [CalendarMonth.Coming]) -> CalendarMonth {
        CalendarMonth(year: 2026, month: 12, state: .ready, episodes: episodes)
    }

    // MARK: Coming soon

    @Test func theNextDaysAreKeptOnce() throws {
        let calendar = calendar(), now = try moment("2026-12-27T15:00:00Z")
        let month = december([try coming("late", "2027-01-20T10:00:00Z"), try coming("b", "2026-12-30T10:00:00Z"), try coming("a", "2026-12-27T08:00:00Z"),
                              try coming("gone", "2026-12-26T23:00:00Z"), try coming("special", "2026-12-29T10:00:00Z", season: 0)])
        #expect(ComingSoon.soon([month, month], now: now, calendar).map(\.id) == ["a", "b"])
    }

    @Test func aWeekHasEachSeriesOnce() throws {
        let calendar = calendar(), now = try moment("2026-12-27T15:00:00Z")
        let episodes = [try coming("1", "2026-12-28T10:00:00Z", episode: 3), try coming("2", "2026-12-28T11:00:00Z", episode: 4), try coming("3", "2026-12-30T10:00:00Z", episode: 5)]
        let week = ComingUp.week(episodes, library: ["kestrel"], now: now, calendar)
        #expect(week.map(\.what) == ["2 episodes"] && week.first?.when(now: now, calendar) == "Tomorrow")
        #expect(ComingUp.week(episodes, library: [], now: now, calendar).isEmpty)
        // A week later it would be the same weekday again.
        #expect(ComingUp.week([try coming("4", "2027-01-03T10:00:00Z")], library: ["kestrel"], now: now, calendar).isEmpty)
        let last = ComingUp.week([try coming("5", "2027-01-02T10:00:00Z", episode: 6)], library: ["kestrel"], now: now, calendar).first
        #expect(last?.when(now: now, calendar) == "Saturday" && last?.what == "S2 E6")
        #expect(ComingUp.week([try coming("6", "2026-12-27T10:00:00Z")], library: ["kestrel"], now: now, calendar).first?.what == "Season 2")
    }

    /// Nobody touches the device at midnight, and the page still has to say something else.
    @Test @MainActor func midnightMakesAnotherDay() throws {
        final class Clock { var time = Date.distantPast }
        let calendar = calendar("America/New_York"), clock = Clock()
        clock.time = try moment("2027-01-01T04:59:00Z")
        let today = Today(now: { clock.time }, calendar: { calendar })
        let episodes = [try coming("1", "2026-12-31T15:00:00Z", episode: 3), try coming("2", "2027-01-01T15:00:00Z", episode: 4)]
        func words() -> [String] { ComingUp.week(episodes, library: ["kestrel"], now: today.start, calendar).map { $0.when(now: today.start, calendar) } }
        #expect(words() == ["Today"])
        clock.time = try moment("2027-01-01T05:01:00Z")
        // Whoever reads it hears of it once, and only when it is another day.
        nonisolated(unsafe) var changes = 0
        withObservationTracking { _ = today.start } onChange: { changes += 1 }
        today.look()
        #expect(changes == 1 && words() == ["Today"])
        #expect(ComingUp.week(episodes, library: ["kestrel"], now: today.start, calendar).first?.episode.id == "2")
        withObservationTracking { _ = today.start } onChange: { changes += 1 }
        today.look()
        #expect(changes == 1)
        clock.time = try moment("2026-12-31T15:30:00Z")
        today.look()
        let next = ComingUp.week([episodes[1]], library: ["kestrel"], now: today.start, calendar).first
        #expect(next?.when(now: today.start, calendar) == "Tomorrow")
    }

    // MARK: Weeks

    @Test(arguments: [(2, 30, 5), (1, 29, 5), (7, 28, 5)]) func aMonthIsWholeWeeksFromTheViewersFirstDay(first: Int, start: Int, count: Int) {
        let calendar = calendar(first: first), weeks = calendar.weeks(of: MonthOfYear(year: 2026, month: 12))
        #expect(numbers(weeks.first, calendar).first == start)
        #expect(weeks.count == count)
        #expect(weeks.allSatisfy { $0.days.count == 7 && calendar.component(.weekday, from: $0.id) == first })
        // Every day of the month once.
        #expect(weeks.flatMap(\.days).filter { MonthOfYear($0, calendar).month == 12 }.count == 31)
    }

    @Test func aMonthCanHaveFourOrSixWeeks() {
        // February 2027 starts on a Monday.
        #expect(calendar(first: 2).weeks(of: MonthOfYear(year: 2027, month: 2)).count == 4)
        #expect(calendar(first: 1).weeks(of: MonthOfYear(year: 2027, month: 5)).count == 6)
    }

    @Test func theWeekOfChristmas() throws {
        #expect(numbers(calendar().week(of: try moment("2026-12-25T10:00:00Z")), calendar()) == [21, 22, 23, 24, 25, 26, 27])
        #expect(numbers(calendar(first: 1).week(of: try moment("2026-12-25T10:00:00Z")), calendar()) == [20, 21, 22, 23, 24, 25, 26])
        #expect(numbers(calendar(first: 7).week(of: try moment("2026-12-25T10:00:00Z")), calendar()) == [19, 20, 21, 22, 23, 24, 25])
    }

    /// In Beirut the clock goes from 0:00 to 1:00, so that day has no midnight.
    @Test func aDayWithoutMidnightIsThereOnce() {
        let calendar = calendar("Asia/Beirut"), days = calendar.weeks(of: MonthOfYear(year: 2026, month: 3)).flatMap(\.days)
        #expect(Set(days).count == days.count)
        #expect(days.allSatisfy { calendar.startOfDay(for: $0) == $0 })
        #expect(days.map { calendar.component(.day, from: $0) } == [23, 24, 25, 26, 27, 28] + Array(1...31) + Array(1...5))
    }

    @Test func monthsGoOnIntoOtherYears() {
        #expect(MonthOfYear(year: 2026, month: 12).moved(by: 1) == MonthOfYear(year: 2027, month: 1))
        #expect(MonthOfYear(year: 2026, month: 1).moved(by: -1) == MonthOfYear(year: 2025, month: 12))
        #expect(MonthOfYear(year: 2026, month: 5).moved(by: -17) == MonthOfYear(year: 2024, month: 12))
    }

    @Test func anotherWeekKeepsTheWeekdayWithinTheMonth() throws {
        let calendar = calendar(), month = MonthOfYear(year: 2026, month: 12), weeks = calendar.weeks(of: month)
        let friday = calendar.startOfDay(for: try moment("2026-12-25T10:00:00Z")), monday = calendar.day(friday, plus: -4)
        let first = try #require(weeks.first), last = try #require(weeks.last)
        #expect(calendar.component(.day, from: calendar.day(like: friday, in: weeks[1], of: month)) == 11)
        #expect(calendar.day(like: monday, in: first, of: month) == month.first(calendar))
        #expect(calendar.component(.day, from: calendar.day(like: friday, in: last, of: month)) == 31)
    }

    /// The weeks beside a month's own, which a swipe goes on into.
    @Test(arguments: 1...7) func theWeeksGoOnPastTheMonthsEnd(first: Int) throws {
        let calendar = calendar(first: first), start = MonthOfYear(year: 2026, month: 1)
        for month in (0..<24).map({ start.moved(by: $0) }) {
            let weeks = calendar.weeksAround(month), own = calendar.weeks(of: month)
            #expect(weeks.count == own.count + 2)
            for (one, next) in zip(weeks, weeks.dropFirst()) { #expect(calendar.day(one.id, plus: 7) == next.id) }
            #expect(own.allSatisfy { calendar.month(of: $0, beside: month) == month })
            let before = try #require(weeks.first), after = try #require(weeks.last)
            #expect(calendar.month(of: before, beside: month) == month.moved(by: -1) && calendar.month(of: after, beside: month) == month.moved(by: 1))
            // The other month has that week, so nothing moves when it takes over.
            #expect(calendar.weeks(of: month.moved(by: 1)).contains(after) && calendar.weeks(of: month.moved(by: -1)).contains(before))
            let day = calendar.day(like: month.first(calendar), in: after, of: month.moved(by: 1))
            #expect(MonthOfYear(day, calendar) == month.moved(by: 1) && after.days.contains(day))
        }
    }

    // MARK: Episodes

    @Test func aSeriesStandsOnceOnADay() throws {
        let one = try coming("a", "2026-12-25T10:00:00Z"), two = try coming("b", "2026-12-25T11:00:00Z", episode: 2), three = try coming("c", "2026-12-25T12:00:00Z", episode: 3)
        var other = try coming("x", "2026-12-25T10:30:00Z", name: nil)
        other.title = "moth"
        #expect(ComingGroup.all(of: [one, other, two]).map(\.count) == [2, 1])
        #expect(CalendarWords.detail(ComingGroup(first: one)) == "S2 E1, Reply")
        #expect(CalendarWords.detail(ComingGroup(first: one, others: [two])) == "S2 E1 and E2")
        #expect(CalendarWords.detail(ComingGroup(first: one, others: [two, three])) == "S2, 3 episodes")
        #expect(CalendarWords.spoken(ComingGroup(first: one, others: [two])) == "Kestrel Station, 2 episodes")
    }

    @Test @MainActor func theCalendarOpensWithWhatHomeKnows() throws {
        let file = URL.temporaryDirectory.appending(path: "Coming-\(UUID().uuidString).json"), calendar = calendar()
        defer { try? FileManager.default.removeItem(at: file) }
        try JSONEncoder().encode([try coming("a", "2026-12-31T10:00:00Z"), try coming("b", "2027-01-02T10:00:00Z", episode: 2)]).write(to: file)
        let soon = ComingSoon(file: file)
        let known = soon.known(library: ["kestrel"], now: Date(), calendar)
        #expect(Set(known.map(\.month)) == [12, 1] && known.allSatisfy { $0.state == .loading })
        #expect(ComingDays(known, calendar).days.count == 2)
        #expect(soon.known(library: [], now: Date(), calendar).isEmpty, "it was taken out of the library")
        let whole = [december([try coming("c", "2026-12-20T10:00:00Z")])]
        soon.take(whole, library: ["kestrel"])
        #expect(soon.known(library: ["kestrel"], now: Date(), calendar) == whole)
        #expect(soon.known(library: ["kestrel"], now: Date(timeIntervalSinceNow: 7 * 3600), calendar) != whole)
    }

    @Test func episodesStandOnTheViewersOwnDay() throws {
        let month = december([try coming("a", "2026-12-25T10:30:00Z"), try coming("b", "2026-12-25T23:30:00Z")])
        func days(_ zone: String) -> [[String]] {
            let calendar = calendar(zone)
            return ComingDays([month], calendar).days.map { ["\(calendar.component(.day, from: $0.date))"] + $0.episodes.map(\.id) }
        }
        #expect(days("UTC") == [["25", "a", "b"]])
        #expect(days("Pacific/Kiritimati") == [["26", "a", "b"]])       // 14 hours ahead
        #expect(days("Pacific/Pago_Pago") == [["24", "a"], ["25", "b"]])       // 11 hours behind
    }

    @Test func daysThatArentWholeAreLeftOut() throws {
        let calendar = calendar("Pacific/Kiritimati")
        let edge = try coming("new year", "2026-12-31T12:00:00Z"), inside = try coming("first", "2026-11-30T12:00:00Z")
        #expect(ComingDays([december([inside, edge])], calendar).days.flatMap(\.episodes).map(\.id) == ["first"])
        // January knows it, too, and has all of that day.
        let january = CalendarMonth(year: 2027, month: 1, state: .ready, episodes: [edge])
        let both = ComingDays([january, december([inside, edge])], calendar)
        #expect(both.days.flatMap(\.episodes).map(\.id) == ["first", "new year"])
    }

    @Test func aDayKeepsTheOrderOfItsEpisodes() throws {
        let calendar = calendar(), day = calendar.startOfDay(for: try moment("2026-12-25T10:00:00Z"))
        let found = ComingDays([december([try coming("b", "2026-12-25T20:00:00Z"), try coming("a", "2026-12-25T08:00:00Z"),
                                          try coming("c", "2026-12-25T20:00:00Z"), try coming("d", "2026-12-27T20:00:00Z")])], calendar)
        #expect(found.on(day).map(\.id) == ["a", "b", "c"])
        #expect(found.on(calendar.day(day, plus: 1)).isEmpty)
        #expect(found.between(calendar.day(day, plus: 1), calendar.day(day, plus: 2)).isEmpty)
        #expect(found.between(day, calendar.day(day, plus: 3)).count == 2)
    }

    // MARK: Words

    @Test func namesOfDaysAndMonths() throws {
        let calendar = calendar(), today = calendar.startOfDay(for: try moment("2026-12-25T10:00:00Z"))
        func name(_ days: Int) -> String { CalendarWords.day(calendar.day(today, plus: days), today: today, calendar) }
        #expect([name(-1), name(0), name(1)] == ["Yesterday", "Today", "Tomorrow"])
        #expect(name(2).contains("Sunday") && name(2).contains("27 December"))
        #expect(CalendarWords.month(MonthOfYear(today, calendar), today: today, calendar) == "December")
        #expect(CalendarWords.month(MonthOfYear(year: 2027, month: 1), today: today, calendar) == "January 2027")
        #expect(CalendarWords.weekday(today, calendar) == "Fri")
        let german = self.calendar(locale: "de_DE")
        #expect(CalendarWords.month(MonthOfYear(today, german), today: today, german) == "Dezember")
        #expect(CalendarWords.day(german.day(today, plus: 2), today: today, german).contains("Sonntag"))
    }

    /// Someone whose own calendar counts other years still sees the core's months.
    @Test func otherCalendarsBecomeTheGregorianOne() {
        var own = Calendar(identifier: .buddhist)
        own.firstWeekday = 7
        let calendar = Calendar.viewers(like: own)
        #expect(calendar.identifier == .gregorian)
        #expect(calendar.firstWeekday == 7)
    }

    @Test func whatIsUnderAName() throws {
        #expect(CalendarWords.detail(try coming("a", "2026-12-25T10:00:00Z")) == "S2 E1, Reply")
        #expect(CalendarWords.detail(try coming("a", "2026-12-25T10:00:00Z", name: "Episode 1")) == "S2 E1")
        #expect(CalendarWords.detail(try coming("a", "2026-12-25T10:00:00Z", name: nil, season: nil, episode: nil)) == "")
        #expect(CalendarWords.spoken(try coming("a", "2026-12-25T10:00:00Z")) == "Kestrel Station, season 2 episode 1, Reply")
    }
}
