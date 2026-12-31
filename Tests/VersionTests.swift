import Foundation
import Testing
@testable import PPlay

@MainActor struct VersionTests {
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Amsterdam")!
        return calendar
    }()

    @Test func theEndIsReadFromApplesFile() throws {
        let date = Date(timeIntervalSince1970: 1_800_000_000)
        let list = try PropertyListSerialization.data(fromPropertyList: ["ExpirationDate": date, "Name": "Films"], format: .xml, options: 0)
        // The signature goes around it.
        #expect(Signing.term(in: Data([0x30, 0x82, 0xff, 0x00]) + list + Data([0x00, 0xa0, 0xff])) == Signing.Term(end: date))
        let whole = try PropertyListSerialization.data(fromPropertyList: ["ExpirationDate": date, "CreationDate": date - 604_800], format: .xml, options: 0)
        #expect(Signing.term(in: whole) == Signing.Term(end: date, begin: date - 604_800))
        #expect(Signing.term(in: Data("<?xml version".utf8)) == nil)
        #expect(Signing.term(in: Data()) == nil)
        #expect(Signing.term == nil)
    }

    private let now = Date(timeIntervalSince1970: 1_777_669_200)

    private func day(_ days: Int) -> Date { calendar.date(byAdding: .day, value: days, to: now)! }

    /// Of a copy that is signed for so many days. A week's says it for the last two days only.
    @Test(arguments: [(365, 15, nil), (365, 14, 14), (365, 1, 1), (365, 0, 0), (365, -1, -1), (90, 14, 14), (90, 15, nil), (7, 3, nil), (7, 2, 2), (7, 0, 0),
                      (nil, 14, 14), (nil, 15, nil)] as [(Int?, Int, Int?)])
    func homeSaysItInTime(whole: Int?, left: Int, expected: Int?) {
        #expect(Signing.warning(Signing.Term(end: day(left), begin: whole.map { day(left - $0) }), now: now, calendar) == expected)
        #expect(Signing.warning(nil, now: now, calendar) == nil)
    }

    /// The card was taken away with so many days left.
    @Test(arguments: [(14, 10, nil), (14, 3, 3), (3, 3, nil), (3, 2, nil), (3, 1, 1), (1, 1, nil), (1, 0, 0), (200, 12, 12)] as [(Int, Int, Int?)])
    func aClosedWarningComesBackThreeTimes(closed: Int, left: Int, expected: Int?) {
        #expect(Signing.warning(Signing.Term(end: day(left), begin: day(left - 365)), closed: day(left - closed), now: now, calendar) == expected)
    }

    @Test func theWarningNamesTheDay() {
        #expect([13, 1, 0, -2].map(Signing.words) == ["PPlay stops opening in 13 days", "PPlay stops opening tomorrow", "PPlay stops opening today", "PPlay stops opening today"])
    }

    @Test func reportsAreKept() throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString), file = folder.appending(path: "Reports.json")
        defer { try? FileManager.default.removeItem(at: folder) }
        let reports = Reports(file: file)
        #expect(reports.all.isEmpty)
        let found = (1...30).map { Report(kind: .crash, date: Date(timeIntervalSince1970: Double($0)), version: "\($0)", reason: "Signal 11", whole: "{}") }
        reports.add(found)
        reports.add([Report(kind: .freeze, date: Date(timeIntervalSince1970: 100), version: "31", reason: "2.1 seconds", whole: "{}")])
        #expect(reports.all.count == Reports.most && reports.all.first?.version == "31" && reports.all.last?.version == "12")
        #expect(Reports(file: file).all == reports.all)
        let shared = try #require(reports.export(to: folder))
        #expect(try String(contentsOf: shared, encoding: .utf8).contains("2.1 seconds"))
        reports.clear()
        #expect(Reports(file: file).all.isEmpty && !FileManager.default.fileExists(atPath: file.path))
    }

    @Test func theLogTellsWhatTheSystemEnded() {
        var day = DayOfUse(end: Date(timeIntervalSince1970: 1_798_416_000), onScreen: 7260, processor: 900, graphics: 2400)
        #expect(day.words == "The day until 2026-12-28: 121 minutes on the screen, processor 15, graphics chip 40")
        day.ends = ["for memory": 2, "without an answer": 0]
        #expect(day.words?.hasSuffix(". Ended by the system: 2 times for memory") == true)
        #expect(DayOfUse(end: .now).words == nil, "nothing happened")
    }
}
