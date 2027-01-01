import Foundation
import Testing
@testable import PPlay

struct AnswersTests {
    private static let facts = FactTable.read(Data("""
    tt0000001\tM\tThe Long Road\t1962\t227\tGB\tbh\tQ100\tQ201\t7*\t\t100\t95\t70\t\t120
    tt0000002\tM\tSmall Hours\t1999\t92\tKR\tr\tQ101\tQ202,Q201\t0\t\t61\t80\t12.5\t\t40
    tt0000003\tM\tGolden Reef\t2009\t162\tUS\tap\tQ101\tQ203\t3\t\t83\t81\t2923\t\t150
    tt0000004\tM\tFlicker\t1901\t2\tFR\tj\tQ102\t\t0\t\t\t\t\t\t90
    tt0000005\tM\tBad Weather\t2011\t100\tUS\te\tQ103\tQ202\t0\t\t9\t4\t1\t\t30
    tt0000006\tS\tHarbour\t2008\t\tUS\tf\tQ104\tQ202\t0\t16\t\t\t\t5\t110
    tt0000007\tS\tLong Shift\t1994\t\tUS\th\tQ104\tQ203\t0\t23\t\t\t\t15\t100
    broken line
    """.utf8))

    private static let people = PeopleFinder(shipped: [Person(id: "Q101", name: "Ida Marlow"), Person(id: "Q201", name: "Peter Fenn"), Person(id: "Q202", name: "Ruth Okafor")])

    /// - Parameter answers: of MDBList, by the order that was asked for. `nil` for no key.
    private func answers(_ answers: (@Sendable (URL) -> (Int, String))? = nil) -> Answers {
        let folder = FileManager.default.temporaryDirectory.appending(path: "AnswersTests-" + UUID().uuidString)
        let lists = PopularLists(folder: folder.appending(path: "lists")) { address in
            guard address.path().contains("genre=Drama.json") else { return (200, Data(#"{"metas":[]}"#.utf8)) }
            let type = address.path().contains("/series/") ? "series" : "movie", ids = type == "movie" ? [("tt0000001", "8.3"), ("tt0000003", "7.9"), ("tt0000005", "3.1")] : [("tt0000006", "9.5"), ("tt0000007", "7.8")]
            return (200, Data(("{\"metas\":[" + ids.map { "{\"id\":\"\($0.0)\",\"type\":\"\(type)\",\"name\":\"\($0.0)\",\"imdbRating\":\"\($0.1)\",\"releaseInfo\":\"2005\"}" }.joined(separator: ",") + "]}").utf8))
        }
        let hasKey = answers != nil
        let base = MDBList(folder: folder.appending(path: "base"), key: { hasKey ? "k" : nil }) { address in
            let (status, text) = answers?(address) ?? (500, "")
            return (status, Data(text.utf8), { _ in nil })
        }
        return Answers(facts: { Self.facts }, people: { Self.people }, lists: lists, table: .none, base: base, works: { _ in nil }, ratings: { _ in [:] })
    }

    private func names(_ text: String, _ from: Answers? = nil) async throws -> [String] {
        let question = try #require(Question(text, year: 2026, languages: []))
        guard let answer = await (from ?? answers()).answer(question, day: "2026-12-31") else { return ["nothing"] }
        return answer.parts.flatMap { part in [part.type + (part.rater.map { " \($0.rawValue)" } ?? "")] + part.entries.map { $0.poster.name + ($0.value.map { " \($0)" } ?? "") } }
    }

    @Test func putsTheFactsInOrder() async throws {
        #expect(try await names("longest movie ever") == ["movie", "The Long Road 3 h 47 min", "Golden Reef 2 h 42 min", "Bad Weather 1 h 40 min", "Small Hours 1 h 32 min"])
        #expect(try await names("shortest film").dropFirst().first == "Small Hours 1 h 32 min", "and not one of two minutes")
        #expect(try await names("most oscars") == ["movie", "The Long Road 7 Oscars", "Golden Reef 3 Oscars"])
        #expect(try await names("best picture winners") == ["movie", "The Long Road 1962"])
        // "$2.9B" in America is "$2.9bn" in Britain.
        #expect(try await names("highest grossing movie").prefix(3) == ["movie", "Golden Reef \(Answers.money(2_900_000_000))", "The Long Road \(Answers.money(70_000_000))"])
        #expect(try await names("most emmys") == ["series", "Long Shift 23 Emmys", "Harbour 16 Emmys"])
        #expect(try await names("longest series").dropFirst() == ["Long Shift 15 seasons", "Harbour 5 seasons"])
    }

    @Test func asksMetacriticWithoutAKey() async throws {
        let question = try #require(Question("highest rated metacritic movie/show", year: 2026, languages: []))
        let answer = try #require(await answers().answer(question, day: "2026-12-31"))
        // Four films are too few to say it is the best of all, and there is no series at all.
        #expect(answer.parts.map(\.rater) == [.imdb, .imdb] && answer.lack == .key(.metacritic))
        #expect(answer.parts[1].entries.map(\.value) == ["9.5", "7.8"])
    }

    @Test func knowsWhoMadeAndWhoPlayed() async throws {
        #expect(try await names("ida marlow films in order") == ["movie", "Small Hours 1999", "Golden Reef 2009"])
        #expect(try await names("best films with ruth okafor on metacritic") == ["movie metacritic", "Small Hours 61", "Bad Weather 9"])
        #expect(try await names("oldest film by ruth okafor") == ["nothing"])
        #expect(try await names("best film by nobody known") == ["nothing"])
    }

    /// One title with ten votes and a hundred, one that everybody knows, and one that isn't out.
    private static func catalogue(_ address: URL) -> (Int, String) {
        guard address.path().contains("catalog/movie") else { return (200, #"{"shows":[]}"#) }
        func title(_ id: Int, _ name: String, _ value: Double, _ votes: Int) -> String {
            "{\"imdb_id\":\"tt\(1_000_000 + id)\",\"title\":\"\(name)\",\"release_year\":2001,\"mediatype\":\"movie\",\"ratings\":[{\"source\":\"letterboxd\",\"value\":\(value),\"votes\":\(votes)}]}"
        }
        let known = (0..<9).map { title($0, "Known \($0)", 4 - Double($0) / 10, 500_000) }, others = address.query()?.contains("letterrating") == true ? [title(50, "Three friends", 5, 3)] : []
        return (200, "{\"movies\":[" + (others + known).joined(separator: ",") + "]}")
    }

    @Test func aHandfulOfVotesIsNotEnough() async throws {
        let found = try await names("highest rated movie on letterboxd", answers(Self.catalogue))
        #expect(found.prefix(3) == ["movie letterboxd", "Known 0 4.0", "Known 1 3.9"] && !found.contains { $0.hasPrefix("Three") })
        #expect(try await names("lowest rated movie on letterboxd", answers(Self.catalogue))[1] == "Known 8 3.2")
    }

    @Test func saysWhyItAsksSomebodyElse() async throws {
        let question = try #require(Question("highest rated movie on letterboxd", year: 2026, languages: []))
        let refused = await answers { _ in (401, "") }.answer(question, day: "2026-12-31"), used = await answers { _ in (429, "") }.answer(question, day: "2026-12-31")
        #expect(refused?.lack == .refused && used?.lack == .usedUp && refused?.parts.first?.rater == .imdb)
        #expect(await answers().answer(question, day: "2026-12-31")?.lack == .key(.letterboxd))
    }
}
