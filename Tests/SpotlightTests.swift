import CoreGraphics
import CoreSpotlight
import Foundation
import Testing
@testable import PPlay

@MainActor struct SpotlightTests {
    private actor Index: TitleIndex {
        var there: [String: Spotlight.Entry] = [:]
        var puts = 0, clears = 0
        var fails = false

        func put(_ titles: [Spotlight.Entry]) throws {
            if fails { throw URLError(.unknown) }
            puts += titles.count
            titles.forEach { there[$0.id] = $0 }
        }
        func remove(_ ids: [String]) { ids.forEach { there[$0] = nil } }
        func clear() { (there, clears) = ([:], clears + 1) }
        func fail(_ fails: Bool) { self.fails = fails }
        var names: Set<String> { Set(there.values.map(\.name)) }
    }

    private let index = Index()
    private let defaults: UserDefaults
    private let pictures: Pictures

    init() throws {
        defaults = try #require(UserDefaults(suiteName: "SpotlightTests \(UUID())"))
        pictures = Pictures(folder: .temporaryDirectory.appending(path: "SpotlightTests \(UUID())")) { _ in throw URLError(.notConnectedToInternet) }
    }

    private func spotlight() -> Spotlight { Spotlight(index: index, pictures: pictures, defaults: defaults) }

    private func title(_ id: String, _ name: String? = nil, type: String = "movie", progress: Double = 0) -> KeptTitle {
        KeptTitle(id: id, type: type, name: name ?? "Film \(id)", poster: URL(string: "https://films.example/\(id).jpg"), shape: .poster, progress: progress, watched: false, newEpisodes: 0)
    }

    private func wanted(_ titles: KeptTitle..., language: String = "en") -> Spotlight.Wanted { Spotlight.Wanted(titles: titles, language: language) }

    @Test func itFollowsTheLibrary() async {
        let spotlight = spotlight()
        await spotlight.bring(wanted(title("1"), title("2")))
        #expect(await index.names == ["Film 1", "Film 2"])
        await spotlight.bring(wanted(title("2"), title("3"), title("4", "")))
        #expect(await index.names == ["Film 2", "Film 3"])
        #expect(await index.puts == 3)
        await spotlight.bring(wanted())
        #expect(await index.names.isEmpty)
    }

    @Test func nothingIsDoneAgain() async {
        await spotlight().bring(wanted(title("1"), title("2")))
        let next = spotlight()
        // How far they are in it isn't there, and neither is the order.
        await next.bring(wanted(title("2", progress: 0.5), title("1")))
        #expect(await index.puts == 2)
        #expect(await index.clears == 0)
        await next.bring(wanted(title("2"), title("1", "New name")))
        #expect(await index.names == ["Film 2", "New name"])
        #expect(await index.puts == 3)
        // It changed while the app was closed.
        await spotlight().bring(wanted(title("2")))
        #expect(await index.names == ["Film 2"])
        await spotlight().bring(wanted(title("2"), language: "de"))
        #expect(await index.clears == 2)
    }

    @Test func whatWasInterruptedIsClearedTheNextTime() async {
        let first = spotlight()
        await first.bring(wanted(title("1")))
        await index.fail(true)
        await first.bring(wanted(title("1"), title("2")))
        await index.fail(false)
        await spotlight().bring(wanted(title("2")))
        #expect(await index.names == ["Film 2"])
        #expect(await index.clears == 1)
    }

    @Test func oneFollowsTheOther() async {
        let spotlight = spotlight()
        async let one: Void = spotlight.bring(wanted(title("1")))
        async let other: Void = spotlight.bring(wanted(title("2")))
        _ = await (one, other)
        #expect(await index.names.count == 1)
    }

    /// The system forgets it after a month.
    @Test func itGoesThereAgainAfterThreeWeeks() async {
        let start = Date(timeIntervalSince1970: 1_800_000_000)
        await spotlight().bring(wanted(title("1")), now: start)
        await spotlight().bring(wanted(title("1")), now: start + 3600)
        #expect(await index.puts == 1)
        await spotlight().bring(wanted(title("1")), now: start + 22 * 24 * 3600)
        #expect(await index.puts == 2)
    }

    @Test func whatWentWrongIsDoneTheNextTime() async {
        let spotlight = spotlight()
        await index.fail(true)
        await spotlight.bring(wanted(title("1")))
        await index.fail(false)
        await spotlight.bring(wanted(title("1")))
        #expect(await index.names == ["Film 1"])
    }

    @Test func aTapLeadsToThePage() throws {
        let item = SystemIndex.item(.init(id: Spotlight.id(title("kitsu:12", type: "series")), name: "A series", isSeries: true))
        #expect(item.attributeSet.title == "A series" && item.expirationDate > Date(timeIntervalSinceNow: 1_000_000_000))
        let activity = NSUserActivity(activityType: CSSearchableItemActionType)
        activity.userInfo = [CSSearchableItemActivityIdentifier: item.uniqueIdentifier]
        defer { Errands.shared.next = nil }
        #expect(Spotlight.opens(activity))
        #expect(Errands.shared.next == .title(TitleRef(type: "series", id: "kitsu:12", name: "")))
        activity.userInfo = [CSSearchableItemActivityIdentifier: "https://films.example"]
        #expect(!Spotlight.opens(activity))
    }

    /// The system's own takes them and finds them again.
    @Test(.timeLimit(.minutes(5))) func theSystemTakesThem() async throws {
        let name = "Quillfeather \(UUID().uuidString.prefix(8))", system = SystemIndex()
        let entry = Spotlight.Entry(id: Spotlight.id(title(name)), name: name, isSeries: false)
        try await system.put([entry])
        var found = 0
        for _ in 0..<60 where found == 0 {
            let query = CSSearchQuery(queryString: "title == \"\(name)\"", queryContext: nil)
            for try await _ in query.results { found += 1 }
            if found == 0 { try await Task.sleep(for: .seconds(1)) }
        }
        #expect(found == 1)
        try await system.remove([entry.id])
        // Whatever left the library is gone from there too.
        for _ in 0..<60 where found > 0 {
            found = 0
            let query = CSSearchQuery(queryString: "title == \"\(name)\"", queryContext: nil)
            for try await _ in query.results { found += 1 }
            if found > 0 { try await Task.sleep(for: .seconds(1)) }
        }
        #expect(found == 0)
    }

    // MARK: Siri and Shortcuts

    @Test func aTitleIsFoundByPartOfItsName() {
        let titles = [title("1", "The Long Low Tide"), title("2", "Tidewater"), title("3", "Äther")].map { TitleEntity($0) }
        #expect(TitleQuery.find(" tide", in: titles).map(\.name) == ["Tidewater", "The Long Low Tide"])
        #expect(TitleQuery.find("ather", in: titles).map(\.name) == ["Äther"])
        #expect(TitleQuery.find("nothing", in: titles).isEmpty)
    }
}
