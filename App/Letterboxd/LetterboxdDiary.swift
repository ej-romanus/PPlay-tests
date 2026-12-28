import Foundation

/// A film that the viewer has watched, as Letterboxd knows it. Its number at IMDb isn't among what Letterboxd tells.
struct LetterboxdFilm: Codable, Equatable, Identifiable, Sendable {
    var name: String
    var year: Int?
    /// Up to 5, in halves.
    var rating: Double?
    /// Days are written as "2026-12-23".
    var ratedOn: String?
    /// The rating is from a list of all of them or from the film's page, so an entry of the diary from that day doesn't count more.
    var isRatingSure: Bool?
    var watchedOn: String?
    var isLiked = false
    var isReviewed = false

    var id: String { Self.id(name, year) }

    static func id(_ name: String, _ year: Int?) -> String { "\(FilmName.plain(name))/\(year ?? 0)" }

    /// The one of that year among films with the same name, or else one from the year before or after.
    static func best<One>(_ same: [One], _ year: Int?, of theirs: (One) -> Int?) -> One? {
        same.first { theirs($0) == year } ?? same.first { FilmYears.fit(theirs($0), year) }
    }

    /// "★★★½"
    static func stars(_ rating: Double) -> String {
        let halves = Int((rating * 2).rounded())
        return String(repeating: "★", count: halves / 2) + (halves % 2 == 1 ? "½" : "")
    }
}

/// Letterboxd and the add-ons write the same name in slightly different ways.
enum FilmName {
    /// Only letters and numbers, without accents and capitals. A name that has neither stays as it is.
    static func plain(_ name: String) -> String {
        // Hundreds of titles are compared at a time, and most names have nothing but plain letters.
        var small: [UInt8] = []
        small.reserveCapacity(name.utf8.count)
        for letter in name.utf8 {
            switch letter {
            case 0x30...0x39, 0x61...0x7A: small.append(letter)
            case 0x41...0x5A: small.append(letter + 0x20)
            case UInt8(ascii: "&"): small += Array("and".utf8)
            case 0x80...: return folded(name)
            default: break
            }
        }
        return small.isEmpty ? name : String(decoding: small, as: UTF8.self)
    }

    private static func folded(_ name: String) -> String {
        let folded = name.replacingOccurrences(of: "&", with: "and").folding(options: [.diacriticInsensitive, .caseInsensitive, .widthInsensitive], locale: nil)
        let plain = String(String.UnicodeScalarView(folded.unicodeScalars.filter { CharacterSet.alphanumerics.contains($0) }))
        return plain.isEmpty ? name : plain
    }
}

/// One line of the diary.
struct LetterboxdEntry: Equatable, Sendable {
    var name: String
    var year: Int?
    var rating: Double?
    /// When it was written down.
    var day: String
    var watchedOn: String?
    var isLiked = false
    var isReview = false
}

/// Everything the viewer has watched, from Letterboxd's own list of it and from the newest lines of the diary.
struct LetterboxdDiary: Codable, Equatable, Sendable {
    private(set) var films: [LetterboxdFilm] = []
    /// When the whole list was brought in.
    var broughtIn: Date?

    init(films: [LetterboxdFilm] = [], broughtIn: Date? = nil) { (self.films, self.broughtIn) = (films, broughtIn) }

    /// - Parameter entries: the newest first, as the feed has them.
    mutating func take(_ entries: [LetterboxdEntry]) {
        var places = Dictionary(films.indices.map { (films[$0].id, $0) }, uniquingKeysWith: { first, _ in first })
        for entry in entries.reversed() {
            let id = LetterboxdFilm.id(entry.name, entry.year), place = places[id] ?? films.count
            if place == films.count {
                films.append(LetterboxdFilm(name: entry.name, year: entry.year))
                places[id] = place
            }
            var film = films[place]
            if let rating = entry.rating {
                let last = film.ratedOn ?? ""
                if film.rating == nil || entry.day > last || entry.day == last && film.isRatingSure != true {
                    (film.rating, film.ratedOn, film.isRatingSure) = (rating, entry.day, nil)
                }
            }
            if let watched = entry.watchedOn, watched > film.watchedOn ?? "" { film.watchedOn = watched }
            film.isLiked = film.isLiked || entry.isLiked
            film.isReviewed = film.isReviewed || entry.isReview
            films[place] = film
        }
    }

    /// The viewer's rating as the film's page has it.
    mutating func rate(_ name: String, _ year: Int?, _ rating: Double, on day: String) {
        let plain = FilmName.plain(name), same = films.indices.filter { FilmName.plain(films[$0].name) == plain }
        let place = LetterboxdFilm.best(same, year, of: { films[$0].year }) ?? films.count
        if place == films.count { films.append(LetterboxdFilm(name: name, year: year)) }
        guard films[place].rating != rating else { return }
        (films[place].rating, films[place].ratedOn, films[place].isRatingSure) = (rating, day, true)
    }

    /// The newest first, by the day it was watched or rated.
    var newestFirst: [LetterboxdFilm] {
        films.sorted { one, other in
            let (day, otherDay) = (one.watchedOn ?? one.ratedOn ?? "", other.watchedOn ?? other.ratedOn ?? "")
            return day == otherDay ? (one.name, one.year ?? 0) < (other.name, other.year ?? 0) : day > otherDay
        }
    }

    /// Those the viewer rated highly or liked.
    var loved: [LetterboxdFilm] { newestFirst.filter { ($0.rating ?? 0) >= 4 || $0.isLiked && ($0.rating ?? 5) >= 3 } }
}

enum FilmYears {
    /// "2024–2026" is from 2024.
    static func year(_ release: String?) -> Int? { release.flatMap { Int($0.prefix(4)) } }

    /// A film can come out a year later in another country. An unknown year fits every other.
    static func fit(_ year: Int?, _ other: Int?) -> Bool {
        guard let year, let other else { return true }
        return abs(year - other) <= 1
    }
}

/// The years of the films by their plain name. 0 stands for a film whose year isn't known.
typealias LetterboxdYears = [String: Set<Int>]

/// The diary, ready to be asked about a film.
struct LetterboxdFilms: Equatable, Sendable {
    let diary: LetterboxdDiary
    let years: LetterboxdYears
    /// By their plain name.
    private let named: [String: [LetterboxdFilm]]

    init(_ diary: LetterboxdDiary = LetterboxdDiary()) {
        self.diary = diary
        named = Dictionary(grouping: diary.films) { FilmName.plain($0.name) }
        years = named.mapValues { Set($0.map { $0.year ?? 0 }) }
    }

    /// `nil` without a file that can be read.
    init?(file: URL) {
        guard let data = try? Data(contentsOf: file), let diary = try? JSONDecoder().decode(LetterboxdDiary.self, from: data) else { return nil }
        self.init(diary)
    }

    /// - Parameter release: as add-ons write it, with the year at its start.
    func film(_ name: String, release: String?) -> LetterboxdFilm? {
        named.isEmpty ? nil : named[FilmName.plain(name)].flatMap { LetterboxdFilm.best($0, FilmYears.year(release), of: \.year) }
    }

    static func == (one: Self, other: Self) -> Bool { one.diary == other.diary }
}
