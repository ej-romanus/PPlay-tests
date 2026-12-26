import Foundation

/// How Home puts what add-ons and the core know into words.
enum HomeWords {
    // MARK: Rows

    /// "Popular" is the name of many rows, so it becomes "Popular films" or "Popular series".
    static func row(_ name: String, type: String) -> String {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let (kind, said): (String, Set<String>) = switch type {
        case "movie": ("films", ["film", "films", "movie", "movies", "cinema"])
        case "series": ("series", ["series", "show", "shows", "tv"])
        default: (type, [type.lowercased(), type.lowercased() + "s"])
        }
        guard !name.isEmpty else { return kind.prefix(1).uppercased() + kind.dropFirst() }
        let words = name.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init)
        if kind.isEmpty || words.contains(where: said.contains) { return name }
        return type == "movie" || type == "series" ? "\(name) \(kind)" : "\(name), \(kind)"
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
        if hours == 0 { return "\(rest) min" }
        return rest == 0 ? "\(hours) h" : "\(hours) h \(rest < 10 ? "0" : "")\(rest) min"
    }

    /// For VoiceOver, which reads "min" in its own way.
    static func spokenLength(_ minutes: Int) -> String {
        let (hours, rest) = minutes.quotientAndRemainder(dividingBy: 60)
        return [count(hours, "hour"), count(rest, "minute")].compactMap { $0 }.joined(separator: " ")
    }

    private static func count(_ number: Int, _ word: String) -> String? {
        number == 0 ? nil : "\(number) \(word)\(number == 1 ? "" : "s")"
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
        let seasons = about.seasons.flatMap { $0 > 0 ? count($0, "season") : nil }
        return [about.genres.first, seasons ?? about.runtime.flatMap(runtime), about.release.flatMap(year)].compactMap { $0 }.filter { !$0.isEmpty }
    }

    /// The first year of "2019-2023".
    static func year(_ release: String) -> String? {
        let year = release.trimmingCharacters(in: .whitespaces).prefix(4)
        return year.count == 4 && year.allSatisfy { $0.isASCII && $0.isNumber } ? String(year) : nil
    }

    private static let abbreviations: Set<String> = ["dr", "mr", "mrs", "ms", "st", "jr", "sr", "prof", "lt", "col", "gen", "sgt", "capt", "vs"]
    private static let beforeNumbers: Set<String> = ["no", "vol", "pt", "ch"]

    static func firstSentence(_ text: String) -> String? {
        let text = text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        guard !text.isEmpty else { return nil }
        var place = text.startIndex
        while place < text.endIndex {
            let mark = text[place]
            var after = text.index(after: place)
            if "。！？".contains(mark) { return String(text[..<after]) }
            if ".!?…".contains(mark) {
                while after < text.endIndex, ".!?…\"”’')".contains(text[after]) { after = text.index(after: after) }
                if after == text.endIndex { return text }
                let next = text[text.index(after: after)...].first
                let isShortened = mark == "." && isAbbreviation(text[..<place], before: next)
                if text[after] == " ", !isShortened, next?.isLowercase != true { return String(text[..<after]) }
                place = after
            } else {
                place = after
            }
        }
        return text
    }

    /// "Dr", "No" with a number and the "J" of a name don't end a sentence.
    private static func isAbbreviation(_ before: Substring, before next: Character?) -> Bool {
        let word = before.split(separator: " ").last?.drop { !$0.isLetter } ?? ""
        return word.count == 1 && word != "I" || word.contains(".") || abbreviations.contains(word.lowercased())
            || next?.isNumber == true && beforeNumbers.contains(word.lowercased())
    }
}
