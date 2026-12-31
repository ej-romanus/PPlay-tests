import Foundation
import Testing
@testable import PPlay

struct CountStepsTests {
    @Test func endsAtTheNumberAndNeverGoesBack() {
        for number in [0, 1, 2, 9, 38, 212, 4_301] {
            for part in [0, 0.8] {
                let steps = CountSteps.to(number, from: part, most: 10)
                #expect(steps.last == number && steps.count <= 10)
                #expect(zip(steps, steps.dropFirst()).allSatisfy { $0 < $1 })
                #expect(CountSteps.first(number, from: part) <= steps[0])
            }
        }
    }

    @Test func slowsDown() {
        let steps = CountSteps.to(1000, from: 0.8, most: 10)
        #expect(CountSteps.first(1000, from: 0.8) == 800)
        #expect(steps[1] - steps[0] > steps[9] - steps[8])
    }
}

struct YearTests {
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC") ?? .current
        return calendar
    }()

    private func date(_ day: String) -> Date? {
        let parts = day.split(separator: "-").compactMap { Int($0) }
        return calendar.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2], hour: 12))
    }

    private func entry(_ name: String, _ day: String?, type: String = "movie", hours: Double = 0) -> WatchedPast.Entry {
        let title = KeptTitle(id: "tt-" + name, type: type, name: name, poster: nil, shape: .poster, video: nil, season: nil, episode: nil, progress: 0,
                              left: nil, watched: true, newEpisodes: 0)
        return WatchedPast.Entry(title: title, seconds: hours * 3600, last: day.flatMap(date))
    }

    private func past(_ titles: [WatchedPast.Entry]) -> WatchedPast { WatchedPast(seconds: 0, films: 0, series: 0, most: [], titles: titles) }

    private func told(_ titles: [WatchedPast.Entry], _ films: [LetterboxdFilm] = [], _ year: Int = 2026, kept: [Year.Title] = []) -> Year? {
        Year.of(past: past(titles), diary: LetterboxdDiary(films: films), year: year, kept: kept, calendar: calendar)
    }

    private func kept(_ titles: [WatchedPast.Entry], after before: [Year.Title] = []) -> [Year.Title] {
        KeptYear(number: 2026, titles: before).with(Year.titles(of: past(titles), year: 2026, calendar: calendar)).titles
    }

    /// The last ones first, as the core has them.
    private var some: [WatchedPast.Entry] {
        [entry("A", "2027-01-02"), entry("B", "2026-12-24", type: "series", hours: 40), entry("C", "2026-12-03", hours: 2), entry("D", "2026-12-03", hours: 3),
         entry("E", "2026-07-01"), entry("F", "2026-02-10", hours: 1), entry("G", "2026-01-05", type: "series", hours: 0.001), entry("H", "2025-12-31"), entry("I", nil)]
    }

    @Test func aTitleBelongsToTheYearOfItsLastTime() throws {
        let year = try #require(told(some))
        #expect(year.titles.map(\.title.name) == ["B", "C", "D", "E", "F", "G"])
        #expect(year.films == 4 && year.series == 2 && !year.hasDiary)
        #expect(told(some, [], 2025) == nil)
    }

    @Test func tellsOnlyWhatIsKnown() throws {
        let year = try #require(told(some))
        #expect(year.fullest?.month == 12 && year.fullest?.titles.map(\.title.name) == ["B", "C", "D"])
        #expect(year.most.map(\.title.name) == ["B", "D", "C"])
        // The series was last watched before the first film, and may have begun at any time.
        #expect(year.ends?.first.title.name == "F" && year.ends?.last.title.name == "B")
        #expect(year.pages == [.start, .numbers, .month, .most, .ends, .wall])
        let scattered = try #require(told((1...5).reversed().map { entry("S\($0)", "2026-0\($0)-01", type: "series") }))
        #expect(scattered.pages == [.start, .numbers, .wall])
    }

    @Test func theDiaryCountsToo() throws {
        let films = [LetterboxdFilm(name: "c", year: 2020, rating: 4, watchedOn: "2026-12-03"), LetterboxdFilm(name: "H", rating: 4.5, watchedOn: "2026-06-06"),
                     LetterboxdFilm(name: "Z", rating: 4.5, watchedOn: "2026-03-01"), LetterboxdFilm(name: "Old", rating: 5, watchedOn: "2024-03-01"),
                     LetterboxdFilm(name: "Rated", rating: 5, ratedOn: "2026-03-01"), LetterboxdFilm(name: "Odd", rating: 5, watchedOn: "2026-13-01")]
        let year = try #require(told(some, films))
        #expect(year.titles.map(\.title.name) == ["B", "C", "D", "E", "H", "Z", "F", "G"])
        // One that PPlay knows from another year keeps its poster and its id.
        #expect(year.titles.first { $0.title.name == "H" }?.title.id == "tt-H")
        #expect(year.hasDiary && year.films == 6 && year.starred?.title.name == "H")
        #expect(Set(year.titles.map(\.id)).count == year.titles.count)
        #expect(year.pages.contains(.stars))
    }

    @Test func twoFilmsWithOneNameAreTwo() throws {
        let films = [LetterboxdFilm(name: "H", year: 1970, watchedOn: "2026-06-06"), LetterboxdFilm(name: "H", year: 2020, watchedOn: "2026-06-07")]
        let year = try #require(told(some, films))
        #expect(Set(year.titles.map(\.id)).count == 8)
    }

    /// In January the account dates a title that is gone on with in the new year.
    @Test func staysWholeInJanuary() throws {
        let december = kept(some)
        var later = some
        later[1] = entry("B", "2027-01-03", type: "series", hours: 44)
        later[2] = entry("C", "2026-12-30", hours: 4)
        later.remove(at: 3)
        let year = try #require(told(later, kept: kept(later, after: december)))
        #expect(year.titles.map(\.title.name) == ["C", "B", "D", "E", "F", "G"])
        #expect(year.titles.first { $0.title.name == "B" }?.day == "2026-12-24" && year.titles.first { $0.title.name == "B" }?.seconds == 40 * 3600)
        // What still belongs to the year is up to date.
        #expect(year.titles.first?.day == "2026-12-30" && year.titles.first?.seconds == 4 * 3600)
        #expect(kept(later, after: december).count == 6)
        // Begun with in January, it keeps what still belongs to the year then.
        #expect(kept(later).map(\.title.name) == ["C", "E", "F", "G"])
    }

    @Test func aKeptFilmInTheDiaryIsOne() throws {
        var later = some
        later[2] = entry("C", "2027-01-03", hours: 4)
        let year = try #require(told(later, [LetterboxdFilm(name: "c", rating: 4, watchedOn: "2026-12-03")], kept: kept(some)))
        #expect(year.titles.count == 6 && year.titles.first { $0.title.name == "C" }?.rating == 4)
    }

    @Test func filmsMarkedByTheHandfulWerentWatchedThen() throws {
        let marked = (0..<80).map { entry("M\($0)", "2026-12-05") }
        let watched = (1...12).reversed().map { entry("W\($0)", "2026-\($0)-02", hours: 2) }
        #expect(told(watched + marked)?.films == 12)
        // The diary knows better. It keeps its poster.
        let year = try #require(told(watched + marked, [LetterboxdFilm(name: "M3", watchedOn: "2026-06-06")]))
        #expect(year.films == 13 && year.titles.first { $0.title.name == "M3" }?.title.id == "tt-M3")
        // One was seen at the cinema that evening.
        #expect(told(watched + [entry("One", "2026-12-05")])?.films == 13)
    }

    @Test func aKeptYearIsSealed() throws {
        let folder = URL.temporaryDirectory.appending(path: "YearTests-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: folder) }
        let mine = Seal(Data(repeating: 1, count: 32)), other = Seal(Data(repeating: 2, count: 32)), year = KeptYear(number: 2026, titles: kept(some))
        year.write(for: "me", in: folder) { mine }
        #expect(KeptYear.read(2026, of: "me", in: folder) { mine } == year)
        #expect(KeptYear.read(2026, of: "me", in: folder) { other }?.titles.isEmpty == true)
        #expect(KeptYear.read(2026, of: "you", in: folder) { mine }?.titles.isEmpty == true)
        #expect(KeptYear.read(2026, of: "me", in: folder) { throw CancellationError() } == nil)
        let file = try #require(try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil).first)
        #expect(try Data(contentsOf: file).range(of: Data("tt-B".utf8)) == nil)
        KeptYear.removeAll(in: folder)
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).isEmpty)
    }

    @Test func isThereAroundNewYear() throws {
        func shown(_ day: String) throws -> Int? { Year.toShow(on: try #require(date(day)), calendar: calendar) }
        #expect(try shown("2026-11-30") == nil)
        #expect(try shown("2026-12-01") == 2026)
        #expect(try shown("2027-01-31") == 2026)
        #expect(try shown("2027-02-01") == nil)
    }

    @Test func allPostersFit() {
        for room in [CGSize(width: 350, height: 420), CGSize(width: 520, height: 700), CGSize(width: 480, height: 140)] {
            for count in [5, 9, 23, 60] {
                let wall = YearWall(count: count, in: room), rows = Double((count + wall.columns - 1) / wall.columns)
                #expect(Double(wall.columns) * (wall.poster.width + YearWall.gap) - YearWall.gap <= room.width)
                #expect(rows * (wall.poster.height + YearWall.gap) - YearWall.gap <= room.height + 0.5)
                #expect(wall.poster.width > 8)
            }
        }
    }
}

struct RefreshPullTests {
    @Test func theHalvesMeet() {
        #expect(RefreshPull.distance(at: 0) == 26 && RefreshPull.distance(at: 40) == 13)
        #expect(RefreshPull.distance(at: 80) == 0 && RefreshPull.distance(at: 200) == 0)
        // Nothing of it is seen on a page that is at rest or scrolled away.
        #expect(RefreshPull.opacity(at: 0) == 0 && RefreshPull.opacity(at: -500) == 0 && RefreshPull.opacity(at: 60) == 1)
    }
}
