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
        #expect(Signing.end(in: Data([0x30, 0x82, 0xff, 0x00]) + list + Data([0x00, 0xa0, 0xff])) == date)
        #expect(Signing.end(in: Data("<?xml version".utf8)) == nil)
        #expect(Signing.end(in: Data()) == nil)
        #expect(Signing.end == nil)
    }

    @Test(arguments: [(30, nil), (14, nil), (13, "It opens for 13 more days"), (2, "It opens for 2 more days"), (1, "It opens until tomorrow"), (0, "This is its last day")] as [(Int, String?)])
    func homeSaysItInTheLastTwoWeeks(days: Int, expected: String?) {
        let now = calendar.date(from: DateComponents(year: 2026, month: 5, day: 1, hour: 23))!
        let end = calendar.date(byAdding: .day, value: days, to: calendar.date(from: DateComponents(year: 2026, month: 5, day: 1, hour: 23, minute: 30))!)!
        #expect(Signing.warning(end, now: now, calendar) == expected)
        #expect(Signing.warning(nil, now: now, calendar) == nil)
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
