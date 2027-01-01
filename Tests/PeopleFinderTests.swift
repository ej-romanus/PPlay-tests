import Foundation
import Testing
@testable import PPlay

struct PeopleFinderTests {
    private static let file = """
    Q2263\tTom Hanks\tTom Hanks 2016.jpg\tAmerican actor
    Q208026\tTom Hardy\t\tEnglish actor
    Q25191\tChristopher Nolan\tNolan.jpg\tBritish and American film director
    Q43523\tHayao Miyazaki\t\tJapanese animator
    Q39476\tPenélope Cruz\t\tSpanish actress
    Q190998\tHeather Graham\t\t
    broken
    """

    private func names(_ words: String) -> [String] { finder.find(words).people.map(\.name) }
    private let finder = PeopleFinder(shipped: PeopleFinder.read(Data(file.utf8)))

    @Test func readsWhoIsShipped() {
        let people = PeopleFinder.read(Data(Self.file.utf8))
        #expect(people.count == 6)
        #expect(people.first?.about == "American actor" && people.first?.picture != nil)
        #expect(people.last?.about == nil && people.last?.picture == nil)
    }

    @Test func findsPeopleByPartsOfTheirNames() {
        #expect(names("tom h") == ["Tom Hanks", "Tom Hardy"])
        #expect(names("nolan") == ["Christopher Nolan"])
        #expect(names("miyazaki") == ["Hayao Miyazaki"])
        #expect(names("penelope cruz") == ["Penélope Cruz"])
        #expect(names("christoper nolan") == ["Christopher Nolan"])
    }

    @Test func aTitleIsNobody() {
        #expect(names("heat").isEmpty && names("t").isEmpty && names("the").isEmpty)
        #expect(finder.find("nolan").isSure == false)
        #expect(finder.find("tom hanks").isSure)
    }
}
