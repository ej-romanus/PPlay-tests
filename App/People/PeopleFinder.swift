import Foundation

/// Finds actors, directors and creators by their names, among those that PPlay ships with and those of the titles this device has asked
/// about. What is typed goes to nobody.
struct PeopleFinder: Sendable {
    static let most = 8

    private let people: [(person: Person, name: SearchName)]

    /// - Parameter known: the ones on this device, the best known first.
    init(shipped: [Person] = PeopleFinder.shipped, known: [Person] = []) {
        var had: Set<String> = []
        people = (shipped + known).filter { had.insert($0.id).inserted }.map { ($0, SearchName($0.name)) }
    }

    /// People.tsv, which `scripts/taste/names.py` writes. Without it, those on the device are all there are.
    static let shipped = read(Bundle.main.url(forResource: "People", withExtension: "tsv").flatMap { try? Data(contentsOf: $0) })

    /// A line for each, the best known first: their number at Wikidata, their name, the file of their picture and who they are.
    static func read(_ file: Data?) -> [Person] {
        String(decoding: file ?? Data(), as: UTF8.self).split(separator: "\n").compactMap { line in
            let parts = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard parts.count == 4, let id = Wikidata.number(parts[0]), !parts[1].isEmpty else { return nil }
            let picture = parts[2].addingPercentEncoding(withAllowedCharacters: .urlPathAllowed).flatMap { $0.isEmpty ? nil : Faces.small("http://commons.wikimedia.org/wiki/Special:FilePath/\($0)") }
            return Person(id: id, name: parts[1], picture: picture, about: parts[3].isEmpty ? nil : parts[3])
        }
    }

    /// The best known first, and whether one of them is meant for certain: with the whole name, or with the first and the last one begun.
    func find(_ text: String) -> (people: [Person], isSure: Bool) {
        let typed = SearchName(text)
        guard typed.plain.count > 2 || typed.plain.count > 1 && typed.isEnough && !typed.plain.allSatisfy(\.isASCII) else { return ([], false) }
        var whole: [Person] = [], some: [Person] = [], near: [Person] = []
        for (person, name) in people {
            if let match = name.match(typed) {
                // Four letters begin a first name as easily as a title: "heat" isn't a Heather.
                guard !match.isShort, match.fit == .whole || typed.count > 1 || typed.plain.count > 4 || name.hasWord(typed) else { continue }
                if match.fit == .whole { whole.append(person) } else { some.append(person) }
            } else if typed.count > 1, whole.isEmpty, some.isEmpty, near.count < Self.most, typed.count == name.count, name.match(typed, corrects: true) != nil { near.append(person) }
        }
        let found = whole + some
        if found.isEmpty { return (near, false) }
        return (Array(found.prefix(Self.most)), !whole.isEmpty || typed.count > 1)
    }
}
