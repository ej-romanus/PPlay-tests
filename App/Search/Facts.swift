import Foundation

/// What Wikidata knows of the best-known films and series, for questions such as "longest film" or "most Oscars". It comes with PPlay, so
/// nothing is asked of anyone. `scripts/facts` makes the file.
struct Fact: Equatable, Sendable {
    var id: String
    var type: String
    var name: String
    var year: Int?
    var minutes: Int?
    /// In two letters, "KR".
    var countries: [String] = []
    var genres: [String] = []
    /// Who directed a film or created a series, and who plays in it, as Wikidata's numbers.
    var makers: [Int32] = []
    var cast: [Int32] = []
    var oscars = 0, isBestPicture = false
    var emmys = 0
    var metacritic: Int?
    var tomatoes: Int?
    /// What it took in cinemas, in dollars.
    var money: Double?
    var seasons: Int?
    /// In how many languages Wikipedia writes about it.
    var fame = 0

    var poster: Poster {
        Poster(id: id, type: type, name: name, poster: TitlePictures.usual("poster", id), shape: .poster, release: year.map { String($0) }, genres: genres,
               background: TitlePictures.usual("background", id), hasOscar: oscars > 0 ? true : nil)
    }
}

enum FactTable {
    static let genres = ["Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy", "History", "Horror", "Music",
                         "Mystery", "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western"]

    /// Read at the first question. That takes a moment, so it is never asked for on the main thread.
    static let shipped: [Fact] = {
        #if DEBUG
        // The demo has titles of its own.
        if CoreNetwork.isDemo { return read(CoreNetwork.demoServer.flatMap { try? Data(contentsOf: $0.appending(path: "facts.tsv")) }) }
        #endif
        return read(Bundle.main.url(forResource: "Facts", withExtension: "tsv").flatMap { try? Data(contentsOf: $0) })
    }()

    static func read(_ file: Data?) -> [Fact] { String(decoding: file ?? Data(), as: UTF8.self).split(separator: "\n").compactMap(read) }

    private static func read(_ line: Substring) -> Fact? {
        let parts = line.split(separator: "\t", omittingEmptySubsequences: false)
        guard parts.count >= 16, Wikidata.isTitle(String(parts[0])), ["M", "S"].contains(parts[1]), !parts[2].isEmpty else { return nil }
        func people(_ part: Substring) -> [Int32] { part.split(separator: ",").compactMap { Int32($0.drop { $0 == "Q" }) } }
        let letters = parts[6].utf8.compactMap { let at = Int($0) - 97; return genres.indices.contains(at) ? genres[at] : nil }
        return Fact(id: String(parts[0]), type: parts[1] == "M" ? HomePlan.films : HomePlan.series, name: String(parts[2]), year: Int(parts[3]), minutes: Int(parts[4]),
                    countries: parts[5].split(separator: ",").map(String.init), genres: letters, makers: people(parts[7]), cast: people(parts[8]),
                    oscars: Int(parts[9].filter(\.isNumber)) ?? 0, isBestPicture: parts[9].contains("*"), emmys: Int(parts[10]) ?? 0, metacritic: Int(parts[11]),
                    tomatoes: Int(parts[12]), money: Double(parts[13]).map { $0 * 1_000_000 }, seasons: Int(parts[14]), fame: Int(parts[15]) ?? 0)
    }

    /// The two letters of the countries that a description can name.
    static func codes(_ countries: [String]) -> [String] { countries.compactMap { codes[$0] } }

    private static let codes = [
        "United Kingdom": "GB", "France": "FR", "Japan": "JP", "South Korea": "KR", "Spain": "ES", "Germany": "DE", "Italy": "IT", "Canada": "CA", "Australia": "AU",
        "India": "IN", "Denmark": "DK", "Sweden": "SE", "Norway": "NO", "Finland": "FI", "Iceland": "IS", "China": "CN", "Hong Kong": "HK", "Taiwan": "TW", "Ireland": "IE",
        "Mexico": "MX", "Netherlands": "NL", "Turkey": "TR", "Brazil": "BR", "Poland": "PL", "United States": "US", "Belgium": "BE", "Austria": "AT",
        "Switzerland": "CH", "Argentina": "AR", "Thailand": "TH", "Iran": "IR", "Russia": "RU", "Israel": "IL", "New Zealand": "NZ",
    ]
    static let countries = Array(codes.keys)
}
