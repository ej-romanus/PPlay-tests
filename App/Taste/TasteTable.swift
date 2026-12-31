import Foundation

/// Where a film or series stands among all others: close to what the same people love, far from what they don't care for.
typealias TastePlace = SIMD64<Float>

extension SIMD64<Float> {
    /// Around 0 for two that have nothing to do with each other, and 1 for the same.
    func likeness(_ other: Self) -> Double { Double((self * other).sum()) }

    /// Of length 1, as all places are.
    var unit: Self {
        let length = (self * self).sum().squareRoot()
        return length > 0 ? self / length : self
    }
}

/// The places of 12,500 films and series, and the names of the good ones among them. `scripts/taste` made it, mostly from the ratings that
/// 330,000 people gave to films on MovieLens. Nothing is asked of anyone for it, and nothing about the viewer leaves the device.
struct TasteTable: Sendable {
    /// What a title counts for in it.
    struct Entry: Sendable {
        var place: TastePlace
        /// From 0 to 100. Most are around 60, and what is below 48 isn't worth recommending.
        var quality: Double
        /// How many know it, from -3 to 3.
        var fame: Double
    }

    /// Below this nothing is suggested.
    static let worthIt = 48.0

    static let shared = TasteTable(
        places: file("Taste", "bin"), names: isDemo ? nil : file("TasteTitles", "tsv"), collections: file("TasteCollections", "json"), guess: file("TasteGuess", "json"))
    /// The demo has its own made-up titles, and real ones between them would look odd.
    private static var isDemo: Bool {
        #if DEBUG
        CoreNetwork.isDemo
        #else
        false
        #endif
    }

    /// Knows nothing, for tests.
    static let none = TasteTable(places: nil, names: nil, collections: nil, guess: nil)

    private static let genres = [
        "Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy", "History", "Horror", "Mystery",
        "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western", "Reality-TV", "Talk-Show", "Game-Show", "Music",
    ]
    /// What is in these has nothing else in common.
    private static let wellKnown: Set = ["classicsbig", "kindsofnew", "cultfavourites"]
    private static let head = 16, wide = 53
    private static let inEnglish: Set = ["United States", "USA", "United Kingdom", "UK", "Canada", "Australia", "Ireland", "New Zealand"]

    /// All of the ones worth recommending that it has a name for.
    let titles: [AlikeTitle]
    /// By the names in `Mood`.
    let collections: [String: Set<String>]
    /// The other way round: which of them a title is in. Without those that only say that it is well known.
    let moods: [String: Set<String>]
    /// How much a genre tells about a title. Every second one is a drama, but only one in twenty is a mystery.
    let genreWeights: [String: Double]

    private let bytes: Data
    private let count: Int
    private let scale: Float
    /// Which way each genre, country and time leads.
    private let ways: [String: TastePlace]

    init(places: Data?, names: Data?, collections: Data?, guess: Data?) {
        let bytes = places ?? Data()
        let (count, scale): (Int, Float) = bytes.withUnsafeBytes { raw in
            guard raw.count >= Self.head, raw.prefix(4).elementsEqual(Array("TST1".utf8)),
                  Int(UInt16(littleEndian: raw.loadUnaligned(fromByteOffset: 4, as: UInt16.self))) == Self.wide else { return (0, 1) }
            let count = Int(UInt32(littleEndian: raw.loadUnaligned(fromByteOffset: 12, as: UInt32.self)))
            guard raw.count >= Self.head + count * (6 + Self.wide) else { return (0, 1) }
            return (count, Float(bitPattern: UInt32(littleEndian: raw.loadUnaligned(fromByteOffset: 8, as: UInt32.self))) / 127)
        }
        (self.bytes, self.count, self.scale) = (bytes, count, scale)
        let titles = names.map { String(decoding: $0, as: UTF8.self).split(separator: "\n").compactMap(Self.title) } ?? []
        let own = (collections.flatMap { try? JSONDecoder().decode([String: [Int]].self, from: $0) } ?? [:]).mapValues { Set($0.map(Self.id)) }
        (self.titles, self.collections) = (titles, own)
        moods = own.reduce(into: [:]) { moods, mood in
            if !Self.wellKnown.contains(mood.key) { for id in mood.value { moods[id, default: []].insert(mood.key) } }
        }
        genreWeights = titles.reduce(into: [String: Double]()) { count, title in for genre in title.genres { count[genre, default: 0] += 1 } }
            .mapValues { log(Double(titles.count) / $0) }
        struct Guess: Decodable { var features: [String], map: [[Float]] }
        let guess = guess.flatMap { try? JSONDecoder().decode(Guess.self, from: $0) }
        ways = Dictionary(guess.map { guess in zip(guess.features, guess.map.map(Self.place)).map { ($0, $1) } } ?? [], uniquingKeysWith: { first, _ in first })
    }

    private static func file(_ name: String, _ kind: String) -> Data? {
        Bundle.main.url(forResource: name, withExtension: kind).flatMap { try? Data(contentsOf: $0, options: .mappedIfSafe) }
    }

    private static func place(_ numbers: [Float]) -> TastePlace {
        var place = TastePlace()
        for (at, number) in numbers.prefix(64).enumerated() { place[at] = number }
        return place
    }

    private static func id(_ number: Int) -> String {
        let digits = String(number)
        return "tt" + String(repeating: "0", count: max(0, 7 - digits.count)) + digits
    }

    /// A line of five: its kind, its number at IMDb, its name, its year, and a letter for each genre.
    private static func title(_ line: Substring) -> AlikeTitle? {
        let parts = line.split(separator: "\t", omittingEmptySubsequences: false)
        guard parts.count == 5, let number = Int(parts[1]) else { return nil }
        let id = id(number), genres = parts[4].utf8.compactMap { let at = Int($0) - 97; return Self.genres.indices.contains(at) ? Self.genres[at] : nil }
        // Those with a capital aren't in any add-on's list, and nobody promises wide pictures of them.
        return AlikeTitle(id: id, type: parts[0] == "s" ? "series" : "movie", name: String(parts[2]), poster: TitlePictures.usual("poster", id),
                          release: parts[3].isEmpty ? nil : String(parts[3]), genres: genres,
                          background: parts[0] == "M" ? nil : TitlePictures.usual("background", id), logo: parts[0] == "M" ? nil : TitlePictures.usual("logo", id))
    }

    // MARK: What it knows

    /// Where a mood is, in the middle of its titles.
    func middle(of mood: String) -> TastePlace? {
        let places = (collections[mood] ?? []).compactMap { entry($0)?.place }
        return places.isEmpty ? nil : places.reduce(TastePlace(), +).unit
    }

    func entry(_ id: String) -> Entry? {
        guard count > 0, id.hasPrefix("tt"), let wanted = UInt32(id.dropFirst(2)) else { return nil }
        return bytes.withUnsafeBytes { (raw: UnsafeRawBufferPointer) -> Entry? in
            let long = 6 + Self.wide
            func number(_ row: Int) -> UInt32 { UInt32(littleEndian: raw.loadUnaligned(fromByteOffset: Self.head + row * long, as: UInt32.self)) }
            var low = 0, high = count
            while low < high {
                let middle = (low + high) / 2
                if number(middle) < wanted { low = middle + 1 } else { high = middle }
            }
            guard low < count, number(low) == wanted else { return nil }
            let start = Self.head + low * long
            var place = TastePlace()
            for at in 0..<Self.wide { place[at] = Float(Int8(bitPattern: raw[start + 6 + at])) * scale }
            return Entry(place: place, quality: Double(raw[start + 4]), fame: Double(raw[start + 5]) / 42 - 3)
        }
    }

    /// For any title, also one that is newer than the table: then its genres, country and year say roughly where it belongs.
    func entry(_ title: AlikeTitle) -> Entry {
        let known = entry(title.id), voted = Self.voted(title)
        if var known {
            if let voted { known.quality = (known.quality + voted) / 2 }
            return known
        }
        let watched = title.trend.map { min(1.5, (log(Double(max(0, $0)) + 1) - 1.5) / 1.2) } ?? -0.5
        // A few fans can give anything a 9, and nobody knows how many it were.
        return Entry(place: guess(title), quality: min(70, voted ?? 50), fame: max(-1, watched))
    }

    /// IMDb's rating on the table's scale. A series gets a higher one than a film that is as good, and horror a lower one.
    private static func voted(_ title: AlikeTitle) -> Double? {
        guard let rating = title.rating else { return nil }
        var usual = title.type == "series" ? 6.8 : 6
        if title.genres.contains("Horror") { usual -= 0.4 }
        if title.genres.contains("Documentary") { usual += 0.4 }
        return min(100, max(0, 35 + (rating - usual) * 24))
    }

    private func guess(_ title: AlikeTitle) -> TastePlace {
        guard !ways.isEmpty else { return TastePlace() }
        var place = ways["#1"] ?? TastePlace()
        for genre in title.genres { if let way = ways[genre] { place += way } }
        let country = title.country.map { $0 == "USA" ? "United States" : $0 }
        if let country, let way = ways["@" + country] { place += way }
        if title.type == "series", let way = ways["#series"] { place += way }
        let year = title.year ?? 2015
        for time in [1950, 1965, 1980, 1990, 2000, 2010, 2020] {
            let near = 1 - Float(abs(year - time)) / 12
            if near > 0, let way = ways["#\(time)"] { place += way * near }
        }
        let isDrawn = title.genres.contains("Animation"), isAnime = isDrawn && country == "Japan"
        if isAnime, let way = ways["#anime"] { place += way }
        place = place.unit
        // The last five say what kind it is: from real life, for children, drawn, anime, or in another language.
        let isReal = !Set(title.genres).isDisjoint(with: ["Documentary", "Reality-TV", "Talk-Show", "Game-Show"])
        (place[48], place[49], place[50], place[51]) = (isReal ? 0.35 : 0, isDrawn && title.genres.contains("Family") ? 0.35 : 0, isDrawn && !isAnime ? 0.35 : 0, isAnime ? 0.35 : 0)
        place[52] = isAnime || country.map(Self.inEnglish.contains) ?? true ? 0 : 0.55
        return place.unit
    }
}
