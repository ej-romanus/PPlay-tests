import Foundation
import os
import Testing
@testable import PPlay

/// Keeps what it is given instead of showing it.
private final class FakeNotes: NoteCenter, @unchecked Sendable {
    private let lock = OSAllocatedUnfairLock(initialState: [String: Note]())
    let allows: Bool

    init(allows: Bool = true) { self.allows = allows }

    var notes: [String: Note] { lock.withLock { $0 } }
    func ask() async -> Bool { allows }
    func waiting() async -> [String] { lock.withLock { Array($0.keys) } }
    func put(_ note: Note) async { lock.withLock { $0[note.id] = note } }
    func remove(_ ids: [String]) async { lock.withLock { notes in ids.forEach { notes[$0] = nil } } }
}

@MainActor struct NoticesTests {
    private let defaults = UserDefaults(suiteName: "NoticesTests-\(UUID().uuidString)")!
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Amsterdam")!
        calendar.locale = Locale(identifier: "en_US")
        return calendar
    }()

    private func time(_ day: Int, _ hour: Int) -> Date { calendar.date(from: DateComponents(year: 2026, month: 5, day: day, hour: hour))! }

    private func episode(_ number: Int, of title: String = "tt1", season: Int = 2, at date: Date) -> CalendarMonth.Coming {
        CalendarMonth.Coming(id: "\(title):\(season):\(number)", title: title, type: "series", name: "Series \(title)", season: season, episode: number, released: date)
    }

    private func notes(_ episodes: [CalendarMonth.Coming]) -> [Note] {
        Notices.notes([CalendarMonth(year: 2026, month: 5, state: .ready, episodes: episodes)], now: time(10, 12), calendar)
    }

    @Test func onlyWhatIsStillToComeIsTold() {
        let found = notes([episode(2, at: time(12, 20)), episode(1, at: time(9, 20)), episode(1, of: "tt2", season: 0, at: time(12, 20))])
        #expect(found.map(\.title) == ["Series tt1"])
        #expect(found.first?.text == "S2 E2 is out.")
        #expect(found.first?.date == time(12, 20))
        #expect(found.first?.opens == TitleRef(type: "series", id: "tt1", name: "Series tt1", video: "tt1:2:2"))
    }

    @Test func nobodyIsWokenUp() {
        #expect(notes([episode(1, at: time(12, 3))]).first?.date == time(12, 9))
        #expect(notes([episode(1, at: time(12, 23))]).first?.date == time(13, 9))
        #expect(notes([episode(1, at: time(12, 9))]).first?.date == time(12, 9))
    }

    @Test func aSeasonOnOneDayIsOneMessage() {
        let found = notes((1...8).map { episode($0, at: time(12, 10)) } + [episode(9, at: time(13, 10)), episode(1, of: "tt2", at: time(12, 11))])
        #expect(found.map(\.text) == ["8 new episodes are out.", "S2 E1 is out.", "S2 E9 is out."])
        #expect(Set(found.map(\.id)).count == 3)
        // An episode at the edge of two months is in both.
        let month = CalendarMonth(year: 2026, month: 5, state: .ready, episodes: [episode(1, at: time(31, 10))])
        #expect(Notices.notes([month, month], now: time(10, 12), calendar).map(\.text) == ["S2 E1 is out."])
        #expect(notes((1...80).map { episode(1, of: "tt\($0)", at: time(12, 10)) }).count == 50)
    }

    @Test func theyAreOffUntilTheViewerWantsThem() async {
        let center = FakeNotes(), notices = Notices(center: center, defaults: defaults)
        #expect(notices.wanted.isEmpty)
        await notices.say(.example)
        await notices.give(notes([episode(1, at: time(12, 10))]))
        #expect(center.notes.isEmpty)

        await notices.set(.episodes, true)
        await notices.set(.downloads, true)
        #expect(notices.wanted == [.episodes, .downloads] && Notices(center: center, defaults: defaults).wanted == notices.wanted)
        await notices.say(.example)
        await notices.give(notes([episode(1, at: time(12, 10)), episode(2, at: time(13, 10))]))
        #expect(center.notes.count == 3)
        // The series left the library, or the day changed.
        await notices.give(notes([episode(2, at: time(14, 10))]))
        #expect(center.notes.values.compactMap(\.date) == [time(14, 10)] && center.notes.count == 2)
        await notices.set(.episodes, false)
        #expect(center.notes.values.allSatisfy { $0.date == nil } && center.notes.count == 1)
    }

    @Test func aRefusalIsSaid() async {
        let notices = Notices(center: FakeNotes(allows: false), defaults: defaults)
        await notices.set(.downloads, true)
        #expect(notices.isRefused && notices.wanted.isEmpty && !defaults.bool(forKey: Notices.Subject.downloads.rawValue))
    }

    @Test func aDownloadSaysWhatItIs() {
        var download = Download.example
        (download.title, download.about) = (TitleRef(type: "series", id: "tt1", name: "Kestrel Station"), FilmAbout(title: "Kestrel Station", detail: "S1 E4, Airlock"))
        #expect(Notices.note(download).text == "Season 1, episode 4 is ready to watch." && Notices.note(download).title == "Kestrel Station")
        #expect(Notices.note(download).opens == nil)
    }
}
