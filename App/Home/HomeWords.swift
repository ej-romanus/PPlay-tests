import Foundation

/// How Home puts what add-ons and the core know into words.
enum HomeWords {
    // MARK: Rows

    /// What says nothing by itself, beside the genres and numbers.
    private static let bare: Set<String> = ["popular", "new", "newest", "top", "best", "rated", "trending", "featured", "latest", "recent", "upcoming",
                                            "recommended", "acclaimed", "classic", "animated"]
    private static let genres = Set((AlikeGenres.listed.union(AlikeGenres.listedForSeries)).flatMap(words))

    private static func words(_ text: String) -> [String] { text.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init) }

    /// "Popular" is the name of many rows, so it becomes "Popular films" or "Popular series". "Something lighter" stays as it is.
    /// - Parameter isShared: a row of another kind has the same name, as with "Netflix" for films and for series.
    static func row(_ name: String, type: String, isShared: Bool = false) -> String {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let (kind, said): (String, Set<String>) = switch type {
        case "movie": ("films", ["film", "films", "movie", "movies", "cinema"])
        case "series": ("series", ["series", "show", "shows", "tv"])
        default: (type, [type.lowercased(), type.lowercased() + "s"])
        }
        guard !name.isEmpty else { return TypeName.of(type) }
        if let listed = listed(name) { return listed }
        let parts = words(name)
        if kind.isEmpty || parts.contains(where: said.contains) { return name }
        guard isShared || parts.allSatisfy({ bare.contains($0) || genres.contains($0) || Int($0) != nil }) else { return name }
        // "Popular films" has its own word order in many languages.
        let whole = "\(name) \(kind)", known = tr(known: name)
        if case let said = tr(known: whole), said != whole { return said }
        return type == "movie" ? tr("\(known) films") : type == "series" ? tr("\(known) series") : "\(known), \(kind)"
    }

    /// What add-ons often call a list, in the viewer's language: "Popular movies" is there as "Popular films". `nil` in English, and
    /// for names that only one add-on has.
    static func listed(_ name: String) -> String? {
        var plain = name.lowercased()
        guard plain.contains(" ") else { return nil }
        for (theirs, ours) in [(" movies", " films"), (" tv shows", " series"), (" shows", " series")] where plain.hasSuffix(theirs) {
            plain = plain.dropLast(theirs.count) + ours
        }
        let said = tr(known: plain.prefix(1).uppercased() + plain.dropFirst())
        return said.lowercased() == plain ? nil : said
    }

    // MARK: Lengths

    /// "1 h 58 min" from "118 min". What makes no sense stays as the add-on wrote it.
    static func runtime(_ text: String) -> String? {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if let minutes = minutes(text) { return length(minutes) }
        return text.isEmpty ? nil : text
    }

    static func length(_ minutes: Int) -> String {
        let (hours, rest) = minutes.quotientAndRemainder(dividingBy: 60)
        if hours == 0 { return tr("\(rest) min") }
        return rest == 0 ? tr("\(hours) h") : tr("\(hours) h \(rest < 10 ? "0\(rest)" : "\(rest)") min")
    }

    /// For VoiceOver, which reads "min" in its own way.
    static func spokenLength(_ minutes: Int) -> String {
        let (hours, rest) = minutes.quotientAndRemainder(dividingBy: 60)
        return [hours == 0 ? nil : tr("\(count: hours) hours"), rest == 0 ? nil : tr("\(count: rest) minutes")].compactMap { $0 }.joined(separator: " ")
    }

    /// From "118 min", "118", "1h 58min" and "1 hr 58 m".
    private static func minutes(_ text: String) -> Int? {
        var total = 0, number: Int?, hasUnit = false
        for letter in text.lowercased() {
            if letter.isASCII, let digit = letter.wholeNumberValue {
                guard (number ?? 0) < 10_000 else { return nil }
                number = (number ?? 0) * 10 + digit
            } else if let found = number, letter == "h" || letter == "m" {
                total += letter == "h" ? found * 60 : found
                (number, hasUnit) = (nil, true)
            } else if letter == " " || letter.isLetter && number == nil && hasUnit {
                continue
            } else {
                return nil
            }
        }
        total += number ?? 0
        return total > 0 ? total : nil
    }

    // MARK: About a title

    static func facts(_ about: About) -> [String] {
        let seasons = about.seasons.flatMap { $0 > 0 ? tr("\(count: $0) seasons") : nil }
        return [about.genres.first.map { tr(known: $0) }, seasons ?? about.runtime.flatMap(runtime), about.release.flatMap(year)].compactMap { $0 }.filter { !$0.isEmpty }
    }

    /// The first year of "2019-2023".
    static func year(_ release: String) -> String? {
        let year = release.trimmingCharacters(in: .whitespaces).prefix(4)
        return year.count == 4 && year.allSatisfy { $0.isASCII && $0.isNumber } ? String(year) : nil
    }

    /// On one line, however the add-on wrote it. `nil` when there is nothing in it.
    static func story(_ text: String) -> String? {
        let text = text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return text.isEmpty ? nil : text
    }
}
