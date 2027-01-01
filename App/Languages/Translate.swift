import Foundation

/// A sentence for the viewer in their language, from App/Languages/Localizable.xcstrings. What isn't there yet stays in English.
///
///     tr("Try again")
///     tr("Because you watched \(title)")
///     tr("\(count: seasons) seasons")      // also gives "1 season", and the other forms that some languages have
///
/// Write whole sentences, because other languages put their words in another order. A plain `Text("Try again")` or
/// `Button("Try again")` is translated by SwiftUI and needs no `tr`. Run `scripts/words.py` afterwards: it keeps the list of
/// sentences up to date and says what still needs a translation.
///
/// - Parameter sense: tells apart what only English says with the same words, such as "3 left" of a time and of a place. The list
///   has it as "%@ left#side".
func tr(_ sentence: Sentence, _ sense: String? = nil) -> String {
    let key = sense.map { "\(sentence.key)#\($0)" }
    // In English the list only gives the key back.
    if let key, let found = AppLanguage.find(key), found != key { return sentence.fill(found) }
    return sentence.text
}

/// A text that isn't known before the app runs, such as a genre from an add-on or an error of the engine. Those that
/// scripts/words.py lists under `KNOWN` are translated, and all others stay as they are.
func tr(known text: String) -> String {
    if text.isEmpty { return text }
    // The list has better words for a few errors of the engine, and an add-on's genres stay as it wrote them.
    if AppLanguage.isEnglish { return AppLanguage.find(text) ?? text }
    // Some write "Science fiction", others "Science Fiction".
    return AppLanguage.find(text) ?? AppLanguage.find(text.capitalized) ?? text
}

struct Sentence: ExpressibleByStringInterpolation {
    /// As the list of sentences has it, "%@ from %@". A number that the words depend on is "%lld".
    let key: String
    private let values: [String]
    private let count: Int?

    init(stringLiteral value: String) { (key, values, count) = (value, [], nil) }

    init(stringInterpolation parts: StringInterpolation) { (key, values, count) = (parts.key, parts.values, parts.count) }

    var text: String { text(find: AppLanguage.find, form: AppLanguage.form(of:)) }

    /// "1 season" is in the list under "%lld seasons#one".
    func text(find: (String) -> String?, form: (Int) -> String?) -> String {
        let found = count.flatMap(form).flatMap { find("\(key)#\($0)") } ?? find(key) ?? key
        return fill(found)
    }

    func fill(_ pattern: String) -> String { values.isEmpty ? pattern : Self.fill(pattern, with: values) }

    /// Puts the values where "%@" and "%lld" are, or "%2$@" for the second one. "%%" is a percent sign.
    static func fill(_ pattern: String, with values: [String]) -> String {
        var text = "", next = 0, rest = pattern[...]
        while let mark = rest.firstIndex(of: "%") {
            text += rest[..<mark]
            rest = rest[rest.index(after: mark)...]
            if rest.first == "%" {
                text += "%"
                rest.removeFirst()
                continue
            }
            var place = next
            let digits = rest.prefix { $0.isASCII && $0.isNumber }
            if let number = Int(digits), rest.dropFirst(digits.count).first == "$" {
                place = number - 1
                rest = rest.dropFirst(digits.count + 1)
            }
            guard let end = ["@", "lld"].first(where: rest.hasPrefix) else {
                text += "%"
                continue
            }
            rest = rest.dropFirst(end.count)
            if values.indices.contains(place) { text += values[place] }
            next = place + 1
        }
        return text + rest
    }

    struct StringInterpolation: StringInterpolationProtocol {
        fileprivate var key = ""
        fileprivate var values: [String] = []
        fileprivate var count: Int?

        init(literalCapacity: Int, interpolationCount: Int) { key.reserveCapacity(literalCapacity + 4 * interpolationCount) }

        mutating func appendLiteral(_ literal: String) { key += literal.contains("%") ? literal.replacingOccurrences(of: "%", with: "%%") : literal }

        mutating func appendInterpolation(_ value: some CustomStringConvertible) {
            key += "%@"
            values.append(value.description)
        }

        /// A number that the words around it depend on, as in "1 season" and "2 seasons". A sentence has one at most.
        mutating func appendInterpolation(count: Int) {
            key += "%lld"
            values.append(String(count))
            self.count = count
        }
    }
}

/// The language that the app is shown in. The system picks it from those that PPlay has, in the viewer's order, or as they chose
/// it for PPlay alone in the settings of the device.
enum AppLanguage {
    static let code = Bundle.main.preferredLocalizations.first ?? "en"
    static let isEnglish = code.hasPrefix("en")
    /// The viewer's own in English, because that is how dates and numbers were always written.
    static let locale = isEnglish || Locale.current.language.languageCode?.identifier == Locale(identifier: code).language.languageCode?.identifier
        ? Locale.current : Locale(identifier: code)

    /// What people who speak it call it: "Deutsch".
    static var name: String {
        let own = Locale(identifier: code), name = own.localizedString(forIdentifier: code) ?? code
        return name.prefix(1).uppercased(with: own) + name.dropFirst()
    }

    /// For lists such as "a, b and c", which English writes in more than one way.
    static func locale(english: String) -> Locale { isEnglish ? Locale(identifier: english) : locale }

    /// `nil` when the list of sentences doesn't have it.
    static func find(_ key: String) -> String? {
        let found = Bundle.main.localizedString(forKey: key, value: missing, table: nil)
        return found == missing ? nil : found
    }

    private static let missing = "\u{1}"

    static func form(of number: Int) -> String? { form(of: number, in: code) }

    /// The form that a language has for a number, by the names that Unicode gives them. `nil` is the usual one, "2 seasons".
    static func form(of number: Int, in code: String) -> String? {
        let number = abs(number)
        switch code.prefix(2) {
        case "ja", "ko", "zh": return nil
        case "fr", "pt": return number < 2 ? "one" : nil
        case "ru":
            if (11...14).contains(number % 100) { return nil }
            return number % 10 == 1 ? "one" : (2...4).contains(number % 10) ? "few" : nil
        default: return number == 1 ? "one" : nil
        }
    }
}

extension String {
    /// A name inside a sentence. English writes it small there, and most others begin it so. German keeps its capitals, and so do
    /// short forms such as "TV" everywhere.
    var inSentence: String {
        if AppLanguage.isEnglish { return lowercased() }
        guard AppLanguage.code != "de", dropFirst().first?.isUppercase != true else { return self }
        return prefix(1).lowercased(with: AppLanguage.locale) + dropFirst()
    }

    /// After a comma: "42% of 14 GB, 6 min left" begins with a word in some languages, as with "noch 6 Min.".
    var afterComma: String { AppLanguage.isEnglish ? self : prefix(1).lowercased(with: AppLanguage.locale) + dropFirst() }

    /// On its own or at the top of something. Many languages write months and weekdays small.
    var asHeading: String { prefix(1).uppercased(with: AppLanguage.locale) + dropFirst() }
}
