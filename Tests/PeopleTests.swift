import Foundation
import Testing
@testable import PPlay

/// The people in a title, what else they did, and the films that belong together, from Wikidata's answers.
struct PeopleTests {
    private static func answer(_ rows: String) -> Data { Data(#"{"head": {"vars": []}, "results": {"bindings": [\#(rows)]}}"#.utf8) }

    private static func row(_ values: [String: String]) -> String {
        "{" + values.map { #""\#($0)": {"type": "literal", "value": "\#($1)"}"# }.joined(separator: ", ") + "}"
    }

    private static let cast = answer([
        row(["person": "http://www.wikidata.org/entity/Q1", "name": "Zoë Kravitz", "about": "American actress"]),
        row(["person": "http://www.wikidata.org/entity/Q1", "name": "Zoë Kravitz", "about": "American actress",
             "picture": "http://commons.wikimedia.org/wiki/Special:FilePath/Zo%C3%AB%20Kravitz%20%28cropped%29.jpg"]),
        row(["person": "http://www.wikidata.org/entity/Q1", "name": "Zoë Kravitz", "picture": "http://commons.wikimedia.org/wiki/Special:FilePath/Another.jpg"]),
        row(["person": "http://www.wikidata.org/entity/Q2", "name": "Zoe Kravitz", "picture": "http://commons.wikimedia.org/wiki/Special:FilePath/Namesake.jpg"]),
        row(["person": "http://www.wikidata.org/entity/Q3", "name": "Somebody", "picture": "http://elsewhere.example/a.jpg"]),
        row(["person": "nonsense", "name": "Nobody"]),
    ].joined(separator: ", "))

    private func folder() -> URL { URL.temporaryDirectory.appending(path: "people-\(UUID().uuidString)", directoryHint: .isDirectory) }

    @Test func everyoneComesOnceWithTheirFirstPicture() throws {
        let found = try #require(Faces.read(Self.cast))
        #expect(found.mapValues(\.id) == ["zoekravitz": "Q1", "somebody": "Q3"])
        #expect(found["zoekravitz"]?.picture?.absoluteString == "https://commons.wikimedia.org/wiki/Special:FilePath/Zo%C3%AB%20Kravitz%20%28cropped%29.jpg?width=250")
        #expect(found["zoekravitz"]?.about == "American actress" && found["somebody"]?.picture == nil)
        #expect(Faces.read(Self.answer("")) == [:])
        for odd in ["", "null", "[]", "<html>", #"{"results": 1}"#] { #expect(Faces.read(Data(odd.utf8)) == nil) }
    }

    @Test func onlyATitlesNumberIsAskedAbout() async {
        let folder = folder()
        let faces = Faces(folder: folder) { address in
            #expect(address.host() == "query.wikidata.org" && address.absoluteString.contains("tt0133093"))
            return (200, Self.cast)
        }
        // The add-on writes the name without the accent.
        let found = await faces.people(["Zoe Kravitz", "Nobody Known"], in: "tt0133093")
        #expect(Array(found.keys) == ["Zoe Kravitz"])
        for other in ["kitsu:42", "tt1\" } DROP", ""] {
            #expect(Faces.address(other) == nil && FilmOrder.address(other) == nil && Works.address(other) == nil)
        }
        #expect(await faces.people(["Zoe Kravitz"], in: "kitsu:42").isEmpty)
        try? FileManager.default.removeItem(at: folder)
    }

    @Test func aFewFacesAreWorthARow() {
        let face = Person(id: "Q1", name: "A", picture: URL(string: "https://films.example/1.jpg")), known = Person(id: "Q2", name: "B")
        #expect(CastStrip.isWorthIt(["A", "B", "C", "D"], ["A": face, "B": face, "D": face]))
        #expect(!CastStrip.isWorthIt(["A", "B", "C", "D"], ["A": face, "B": face, "C": known]))
        #expect(CastStrip.isWorthIt(["A", "B"], ["A": face, "B": face]) && !CastStrip.isWorthIt(["A", "B"], ["B": face]))
        #expect(!CastStrip.isWorthIt([], [:]))
    }

    @Test func lettersStandInForAFace() {
        #expect(Faces.initials("Keanu Reeves") == "KR" && Faces.initials("Cher") == "C" && Faces.initials("Robert Downey Jr.") == "RJ" && Faces.initials("").isEmpty)
    }

    // MARK: What else they did

    @Test func aWorkIsRead() async throws {
        let folder = folder()
        let works = Works(folder: folder) { address in
            #expect(address.absoluteString.contains("wd:Q43416"))
            return (200, Self.answer([
                Self.row(["imdb": "tt0133093", "type": "movie", "job": "played", "called": "The Matrix", "first": "1999-03-31T00:00:00Z", "fame": "101"]),
                Self.row(["imdb": "tt0000002", "type": "series", "job": "created", "called": "Undated", "first": "-0044-03-15T00:00:00Z", "fame": "2"]),
                Self.row(["imdb": "nm0000206", "called": "Someone"]), Self.row(["imdb": "tt0000003"]),
            ].joined(separator: ", ")))
        }
        let found = try #require(await works.of("Q43416"))
        #expect(found == [Work(id: "tt0133093", name: "The Matrix", day: "1999-03-31", job: .played, fame: 101),
                          Work(id: "tt0000002", type: "series", name: "Undated", job: .created, fame: 2)])
        #expect(found[0].poster.release == "1999" && found[0].poster.poster?.absoluteString.contains("tt0133093") == true)
        try? FileManager.default.removeItem(at: folder)
    }

    @Test func theRowsOfSomeone() {
        func film(_ number: Int, _ day: String?, _ job: Work.Job = .played, type: String = "movie", fame: Int = 0) -> Work {
            Work(id: "tt\(number)", type: type, name: "\(number)", day: day, job: job, fame: fame)
        }
        let few = [film(1, "1999-01-01", fame: 5), film(2, "2024-01-01"), film(3, "2027-06-01", fame: 90), film(4, nil), film(1, "1999-01-01", .directed),
                   film(5, "2010-01-01", type: "series")]
        let rows = WorkRows(few, today: "2026-12-27").rows
        #expect(rows.map(\.name) == ["Films", "Series", "Directed"])
        // The newest first, without what isn't out yet, and what has no day last.
        #expect(rows[0].posters.map(\.id) == ["tt2", "tt1", "tt4"] && rows[2].posters.map(\.id) == ["tt1"])
        let many = (1...20).map { film($0, "20\($0 + 10)-01-01", fame: $0 % 7) } + [film(6, "2016-01-01", .directed, fame: 6)]
        let known = WorkRows(many, today: "2099-01-01").rows[0]
        #expect(known.name == "Best known for" && known.posters.count == 12 && Set(known.posters.map(\.id)).count == 12)
        #expect(known.posters.prefix(3).map(\.id) == ["tt13", "tt20", "tt6"])
        #expect(WorkRows([], today: "2026-12-27").rows.isEmpty)
    }

    // MARK: Films that belong together

    private func member(_ group: String, _ number: Int, _ day: String?) -> FilmOrder.Member {
        FilmOrder.Member(group: group, work: Work(id: "tt\(number)", name: "\(number)", day: day))
    }

    @Test func filmsComeInTheirOrder() {
        let three = [member("Q1", 3, "2003-01-01"), member("Q1", 1, "1999-01-01"), member("Q1", 2, "2003-05-01"), member("Q1", 4, "2030-01-01"), member("Q1", 5, nil)]
        #expect(FilmOrder.order(three, with: "tt1", today: "2026-12-27").map(\.id) == ["tt1", "tt3", "tt2"])
        // The larger group counts, unless it is a whole world of films.
        let six = (1...6).map { member("Q2", $0, "200\($0)-01-01") }, world = (1...40).map { member("Q3", $0, "2000-01-01") }
        #expect(FilmOrder.order(three + six + world, with: "tt1", today: "2026-12-27").count == 6)
        #expect(FilmOrder.order([member("Q1", 1, "1999-01-01")], with: "tt1", today: "2026-12-27").isEmpty)
        #expect(FilmOrder.order(six, with: "tt9", today: "2026-12-27").isEmpty)
    }
}
