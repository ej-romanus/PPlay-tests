import Foundation
import Testing
@testable import PPlay

/// Pictures of the people in a title, from Wikidata's answers.
struct FacesTests {
    private static let answer = Data(#"""
        {"head": {"vars": ["name", "picture"]}, "results": {"bindings": [
            {"name": {"type": "literal", "xml:lang": "en", "value": "Zoë Kravitz"},
             "picture": {"type": "uri", "value": "http://commons.wikimedia.org/wiki/Special:FilePath/Zo%C3%AB%20Kravitz%20%28cropped%29.jpg"}},
            {"name": {"type": "literal", "xml:lang": "en", "value": "Zoë Kravitz"},
             "picture": {"type": "uri", "value": "http://commons.wikimedia.org/wiki/Special:FilePath/Another.jpg"}},
            {"name": {"type": "literal", "value": "Somebody"}, "picture": {"type": "uri", "value": "http://elsewhere.example/a.jpg"}}]}}
        """#.utf8)

    @Test func theFirstPictureOfEachIsTakenInAUsualWidth() throws {
        let found = try #require(Faces.read(Self.answer))
        #expect(found.mapValues(\.absoluteString)
            == ["zoekravitz": "https://commons.wikimedia.org/wiki/Special:FilePath/Zo%C3%AB%20Kravitz%20%28cropped%29.jpg?width=250"])
        #expect(Faces.read(Data(#"{"results": {"bindings": []}}"#.utf8)) == [:])
        for odd in ["", "null", "[]", "<html>", #"{"results": 1}"#] { #expect(Faces.read(Data(odd.utf8)) == nil) }
    }

    @Test func onlyATitlesNumberIsAskedAbout() async {
        let folder = URL.temporaryDirectory.appending(path: "faces-\(UUID().uuidString)", directoryHint: .isDirectory)
        let faces = Faces(folder: folder) { address in
            #expect(address.host() == "query.wikidata.org" && address.absoluteString.contains("tt0133093"))
            return (200, Self.answer)
        }
        // The add-on writes the name without the accent.
        let found = await faces.pictures(of: ["Zoe Kravitz", "Nobody Known"], in: "tt0133093")
        #expect(Array(found.keys) == ["Zoe Kravitz"])
        for other in ["kitsu:42", "tt1\" } DROP", ""] { #expect(Faces.address(other) == nil) }
        #expect(await faces.pictures(of: ["Zoe Kravitz"], in: "kitsu:42").isEmpty)
        try? FileManager.default.removeItem(at: folder)
    }

    @Test func aFewFacesAreWorthARow() {
        let face = URL(string: "https://films.example/1.jpg")!
        #expect(CastStrip.isWorthIt(["A", "B", "C", "D"], ["A": face, "B": face, "D": face]))
        #expect(!CastStrip.isWorthIt(["A", "B", "C", "D"], ["A": face, "B": face]))
        #expect(CastStrip.isWorthIt(["A", "B"], ["A": face, "B": face]) && !CastStrip.isWorthIt(["A", "B"], ["B": face]))
        #expect(!CastStrip.isWorthIt([], [:]))
    }

    @Test func lettersStandInForAFace() {
        #expect(Faces.initials("Keanu Reeves") == "KR" && Faces.initials("Cher") == "C" && Faces.initials("Robert Downey Jr.") == "RJ" && Faces.initials("").isEmpty)
    }
}
