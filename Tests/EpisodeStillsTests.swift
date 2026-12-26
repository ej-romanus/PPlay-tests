import Foundation
import Testing
@testable import PPlay

/// Stands in for TVmaze. It counts what it is asked.
private final class List: @unchecked Sendable {
    private let lock = NSLock()
    private var addresses: [String] = []
    private var _status = 200
    private var _now = Date(timeIntervalSince1970: 1_800_000_000)

    var asked: [String] { lock.withLock { addresses } }
    var status: Int { get { lock.withLock { _status } } set { lock.withLock { _status = newValue } } }
    var now: Date { get { lock.withLock { _now } } set { lock.withLock { _now = newValue } } }

    func answer(_ address: URL) -> (status: Int, answer: Data) {
        lock.withLock {
            addresses.append(address.absoluteString)
            if _status != 200 { return (_status, Data()) }
            if address.path() == "/lookup/shows" {
                return address.query() == "imdb=tt12343534" ? (200, Data(#"{"id": 48450, "name": "Curses"}"#.utf8)) : (404, Data("null".utf8))
            }
            return (200, Data(Self.episodes.utf8))
        }
    }

    /// Shaped as TVmaze answers.
    static let episodes = """
        [{"id": 1, "name": "The First Finger", "season": 1, "number": 1, "airstamp": "2020-10-02T16:25:00+00:00",
          "image": {"medium": "https://pictures.example/m/1.jpg", "original": "https://pictures.example/1.jpg"}},
         {"id": 2, "name": "Hidden Stock", "season": 2, "number": 1, "airstamp": "2023-07-06T14:56:00+00:00",
          "image": {"medium": "https://pictures.example/m/2.jpg", "original": "https://pictures.example/2.jpg"}},
         {"id": 3, "name": "Hidden Stock, Part 2", "season": 2, "number": 2, "airstamp": "2023-07-13T14:56:00+00:00", "image": null}]
        """
}

private func wanted(_ season: Int?, _ episode: Int?, _ name: String, _ released: String? = nil, given: String? = nil, isDrawn: Bool = false,
                    id: String? = nil) -> WantedStill {
    WantedStill(id: id ?? "tt12343534:\(season ?? 0):\(episode ?? 0)", name: name, season: season, episode: episode,
                released: released.flatMap { try? Date($0 + "T15:00:00Z", strategy: .iso8601) }, given: given.flatMap { URL(string: $0) }, isDrawn: isDrawn)
}

private func listed(_ season: Int?, _ number: Int?, _ name: String, _ aired: String? = nil) -> TVmaze.Listed {
    TVmaze.Listed(name: name, season: season, number: number,
                  aired: aired.flatMap { try? Date($0 + "T15:00:00Z", strategy: .iso8601) }?.timeIntervalSince1970,
                  picture: URL(string: "https://pictures.example/\(season ?? 0)-\(number ?? 0).jpg"))
}

struct EpisodeMatchTests {
    private func match(_ wanted: WantedStill, _ all: [TVmaze.Listed]) -> String? {
        TVmaze.match(wanted, in: all).map { "\($0.season ?? 0)x\($0.number ?? 0)" }
    }

    @Test func anEpisodeIsKnownByItsName() {
        // Counted by year there, with a sign more here.
        let long = [listed(1999, 1, "I'm Luffa!", "1999-10-20"), listed(1999, 2, "The Great Swordsman", "1999-11-17")]
        #expect(match(wanted(1, 2, "Great Swordsman"), long) == "1999x2")
        #expect(match(wanted(1, 1, "I’m Lúffa"), long) == "1999x1")
        // The add-on gives every episode the same day.
        let two = [listed(7, 25, "Search Committee (1)", "2011-05-19"), listed(7, 26, "Search Committee (2)", "2011-05-19")]
        #expect(match(wanted(7, 26, "Search Committee, Part 2", "2001-01-31"), two) == "7x26")
    }

    @Test func aNameThatComesTwiceNeedsItsNumberOrItsDay() {
        let twice = [listed(1, 4, "Home", "2020-01-04"), listed(3, 9, "Home", "2022-01-04")]
        #expect(match(wanted(3, 9, "Home"), twice) == "3x9")
        #expect(match(wanted(5, 1, "Home", "2022-01-05"), twice) == "3x9")
        #expect(match(wanted(5, 1, "Home"), twice) == nil)
    }

    @Test func aNameOfAnotherSeasonNeedsItsDay() {
        // The list calls the later one something else.
        let all = [listed(2005, 28, "Reunion", "2005-07-19"), listed(2007, 5, "Together Again", "2007-02-07")]
        #expect(match(wanted(6, 5, "Reunion", "2007-02-08"), all) == "2007x5")
        #expect(match(wanted(6, 5, "Reunion", "2009-02-08"), all) == nil)
        // The lists can be weeks apart, and more if the add-on's day is made up.
        #expect(match(wanted(6, 5, "Together Again", "2007-03-08"), all) == "2007x5")
        #expect(match(wanted(3, 12, "Salesmen", "2001-01-31"), [listed(3, 13, "Salesmen", "2007-01-11")]) == "3x13")
    }

    @Test func aNameInAnotherLanguageNeedsADayOfItsOwn() {
        let weekly = [listed(2, 1, "Avsnitt ett", "2013-09-22"), listed(2, 2, "Det andra", "2013-09-29")]
        #expect(match(wanted(2, 2, "The Second One", "2013-09-30"), weekly) == "2x2")
        #expect(match(wanted(2, 2, "The Second One", "2013-10-06"), weekly) == nil)
        #expect(match(wanted(2, 2, "The Second One"), weekly) == nil)
        let atOnce = [listed(1, 1, "Uno", "2017-05-02"), listed(1, 2, "Dos", "2017-05-02")]
        #expect(match(wanted(1, 2, "Two", "2017-05-02"), atOnce) == nil)
    }

    @Test func episodesWithoutNamesNeedBothNumberAndDay() {
        let plain = [listed(1, 1, "Episode 1", "2017-05-02"), listed(1, 2, "Episode 2", "2017-05-02")]
        #expect(match(wanted(1, 2, "Episode 2", "2017-05-02"), plain) == "1x2")
        #expect(match(wanted(1, 2, "Episode 2"), plain) == nil)
        #expect(match(wanted(4, 1, "Episode 1"), plain) == nil)        // not out yet
        // The lists are a week apart.
        let bridge = [listed(1, 1, "Avsnitt 1", "2011-09-28"), listed(1, 2, "Avsnitt 2", "2011-10-05")]
        #expect(match(wanted(1, 2, "Episode 2", "2011-09-28"), bridge) == nil)
        #expect(match(wanted(1, 2, "Episode 2", "2011-10-05"), bridge) == "1x2")
    }

    @Test func aSpecialIsNotTheEpisodeOfItsDay() {
        let all = [listed(1, 1, "Pilot", "2020-01-01"), listed(1, nil, "Behind the Pilot", "2020-01-01")]
        #expect(match(wanted(0, 1, "Making of", "2020-01-01"), all) == nil)
        #expect(match(wanted(0, 1, "Behind the Pilot", "2020-01-01"), all) == "1x0")
        #expect(match(wanted(1, 1, "Der Anfang", "2020-01-01"), all) == "1x1")
    }
}

@MainActor
struct EpisodeStillsTests {
    private let list = List()
    private let folder = URL.temporaryDirectory.appending(path: "stills-\(UUID().uuidString)", directoryHint: .isDirectory)
    private static let dead = "https://episodes.metahub.space/tt12343534/2/1/w780.jpg"

    private func maze() -> TVmaze { TVmaze(folder: folder, fetch: { [list] in list.answer($0) }, now: { [list] in list.now }) }
    private func stills() -> EpisodeStills { EpisodeStills(list: maze(), now: { [list] in list.now }) }

    /// What is shown in the end, when only TVmaze's pictures are there.
    private func shown(_ wanted: WantedStill, _ stills: EpisodeStills) async -> String? {
        var search = stills.search(for: wanted)
        while !search.isOver, search.address?.host() != "pictures.example" { search = await stills.next(after: search, for: wanted) }
        return search.address?.lastPathComponent
    }

    @Test func aPictureThatIsThereAsksNobody() {
        let search = stills().search(for: wanted(2, 1, "Hidden Stock", given: "https://films.example/2-1.jpg"))
        #expect(search.address?.host() == "films.example" && !search.isAsking && !search.isOver)
        #expect(list.asked.isEmpty)
    }

    @Test func aDeadAddressIsReplacedFromTheList() async {
        let stills = stills(), first = wanted(2, 1, "Hidden Stock", given: Self.dead)
        #expect(await shown(first, stills) == "2.jpg")
        #expect(list.asked == ["https://api.tvmaze.com/lookup/shows?imdb=tt12343534", "https://api.tvmaze.com/shows/48450/episodes?specials=1"])
        // Known at once the next time.
        #expect(stills.search(for: first).address?.lastPathComponent == "2.jpg")
        // The list has this one, but no picture of it.
        #expect(await shown(wanted(2, 2, "Hidden Stock (2)", given: Self.dead), stills) == nil)
        #expect(list.asked.count == 2)
        // Kept on the device, also when the list can't be reached.
        list.status = 503
        #expect(await shown(first, self.stills()) == "2.jpg")
    }

    @Test func laterSeasonsOfDrawnSeriesAskTheListFirst() async {
        let stills = stills()
        #expect(stills.search(for: wanted(2, 1, "Hidden Stock", given: Self.dead, isDrawn: true)).isAsking)
        #expect(stills.search(for: wanted(1, 1, "The First Finger", given: Self.dead, isDrawn: true)).address != nil)
        #expect(stills.search(for: wanted(2, 1, "Hidden Stock", given: "https://films.example/2-1.jpg", isDrawn: true)).address != nil)
        // Without an answer it is what the add-on said, and only then nothing.
        let unknown = wanted(3, 1, "Unheard Of", given: Self.dead, isDrawn: true)
        let given = await stills.next(after: stills.search(for: unknown), for: unknown)
        #expect(given.address == unknown.given && given.left.isEmpty)
        #expect(await stills.next(after: given, for: unknown).isOver)
        #expect(stills.search(for: unknown).isOver)
        // It is looked for again after a while.
        list.now += 11 * 60
        #expect(!stills.search(for: unknown).isOver)
    }

    @Test func whatIsHiddenFromTheViewerIsNotLookedFor() {
        #expect(stills().search(for: wanted(2, 1, "")).isOver)
        #expect(stills().search(for: wanted(2, 1, "Hidden Stock")).isAsking)
    }

    @Test func aSeriesTheListDoesNotHaveIsAskedAboutOnce() async {
        let maze = maze()
        for episode in 1...3 { #expect(await maze.picture(of: wanted(1, episode, "A", id: "tt5:1:\(episode)"))?.picture == nil) }
        #expect(await maze.picture(of: wanted(1, 1, "A", id: "tt5:1:1")) != nil)        // that is an answer too
        #expect(list.asked.count == 1)
        // Ids that aren't IMDb's are nobody's business.
        #expect(await maze.picture(of: wanted(1, 1, "A", id: "home:3:1"))?.picture == nil)
        #expect(list.asked.count == 1)
    }

    @Test func aListThatCannotBeReachedIsLeftAloneForAMoment() async {
        list.status = 500
        let maze = maze()
        for episode in 1...5 { #expect(await maze.picture(of: wanted(2, episode, "A")) == nil) }
        #expect(list.asked.count == 1)
        list.status = 200
        list.now += 16 * 60
        #expect(await maze.picture(of: wanted(2, 1, "Hidden Stock"))?.picture != nil)
    }
}
