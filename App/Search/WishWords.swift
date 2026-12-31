import Foundation

/// What one language calls the things a description is made of. English has rules of its own in `Findings`; the others are lists, in
/// WishLists.swift, because their words change with each other and some languages put no gaps between them.
struct WishWords: Sendable {
    /// One thing that was said.
    struct Said: Equatable, Sendable {
        /// "films", "Comedy", "Japan", "time", "before" and so on.
        var meaning: String
        var number: Int?
        var isSure: Bool
    }

    struct Like: Equatable, Sendable {
        var said: [Said]
        var name: String
    }

    private struct Form: Sendable {
        /// "#" is a number and "*" the rest of a word.
        var letters: [Character]
        var meanings: [String]
        var isSure: Bool
    }

    /// "~" is a kind, "@" a name: "~ como @" and "@ gibi ~".
    private struct LikeForm: Sendable {
        var before: [Character], between: [Character]
        var isNameFirst: Bool
    }

    let hasGaps: Bool
    /// By their first letter, the longest first.
    private let forms: [Character: [Form]]
    private let likes: [LikeForm]
    /// What "^" stands for.
    private let endings: String
    /// A word has at most so many letters where a list has "*".
    private static let longestEnd = 7

    /// - Parameter list: a line for each meaning, "Comedy! = comedias, pelicula(s|) comica(s|)". "!" says that nobody means a name by it, "^" stands
    ///   for the usual endings, which the line `endings` has, and "&" joins two meanings.
    init(_ list: String, hasGaps: Bool = true) { self.init(list, hasGaps: hasGaps, endings: "", forms: [:], likes: []) }

    /// The same language with more words. What both have means what the new one says.
    init(_ more: String, before other: WishWords) {
        self.init(more, hasGaps: other.hasGaps, endings: other.endings, forms: other.forms, likes: other.likes)
    }

    private init(_ list: String, hasGaps: Bool, endings: String, forms others: [Character: [Form]], likes: [LikeForm]) {
        var forms: [Character: [Form]] = [:], likes = likes, endings = endings
        for line in list.split(separator: "\n") {
            let halves = line.split(separator: "=", maxSplits: 1).map { $0.trimmingCharacters(in: .whitespaces) }
            guard halves.count == 2 else { continue }
            if halves[0] == "endings" { endings = "(\(halves[1]))"; continue }
            let isSure = halves[0].hasSuffix("!"), meanings = halves[0].filter { $0 != "!" }.split(separator: "&").map { $0.trimmingCharacters(in: .whitespaces) }
            for word in halves[1].split(separator: ",") {
                for word in Set(Self.spelt(word.trimmingCharacters(in: .whitespaces).replacing("^", with: endings))) {
                    if meanings == ["like"] { likes.append(Self.like(word, hasGaps)); continue }
                    let letters = Array(Self.plain(word, hasGaps, keeping: "#*"))
                    guard let first = letters.first else { continue }
                    forms[first, default: []].append(Form(letters: letters, meanings: meanings, isSure: isSure))
                }
            }
        }
        // Sorting keeps the order of those that are as long.
        self.forms = forms.merging(others) { $0 + $1 }.mapValues { $0.sorted { $0.letters.count > $1.letters.count } }
        (self.hasGaps, self.endings, self.likes) = (hasGaps, endings, likes.sorted { $0.between.count > $1.between.count })
    }

    /// All that is in the list, for the tests.
    var everything: [(word: String, meanings: [String])] { forms.values.joined().map { (String($0.letters), $0.meanings) } }

    /// Everything that a text says, or `nil` when it has a word that isn't in the list.
    func read(_ text: String) -> [Said]? {
        let letters = Array(Self.plain(text, hasGaps))
        return letters.isEmpty || letters.count > 90 ? nil : read(letters[...])
    }

    /// "Something like Heat", and the name in it.
    func likeness(_ text: String) -> Like? {
        let letters = Array(Self.plain(text, hasGaps))
        guard letters.count <= 90 else { return nil }
        for form in likes {
            for place in letters.indices where letters[place...].starts(with: form.between) {
                let first = letters[..<place], second = letters[(place + form.between.count)...]
                var name = form.isNameFirst ? first : second
                let kind = form.isNameFirst ? second : first
                guard name.starts(with: form.before), !kind.isEmpty else { continue }
                name = name.dropFirst(form.before.count)
                guard name.contains(where: { $0 != " " }), let said = read(Self.trimmed(kind)),
                      said.allSatisfy({ ["films", "series", "something", "filler"].contains($0.meaning) }), said.contains(where: { $0.meaning != "filler" }) else { continue }
                return Like(said: said, name: String(Self.trimmed(name)))
            }
        }
        return nil
    }

    // MARK: Reading

    /// The longest words first. Where those leave something over, shorter ones are tried.
    private func read(_ letters: ArraySlice<Character>) -> [Said]? {
        var dead: Set<Int> = []
        func rest(_ start: Int) -> [Said]? {
            if start >= letters.endIndex { return [] }
            if dead.contains(start) { return nil }
            for form in (forms[letters[start]] ?? []) + (letters[start].isNumber ? forms["#"] ?? [] : []) {
                guard let found = end(of: form, letters, start) else { continue }
                if let others = rest(found.end) { return form.meanings.map { Said(meaning: $0, number: found.number, isSure: form.isSure) } + others }
            }
            if letters[start].isNumber, let found = number(letters, start), found.value > 999, let end = wordEnd(letters, found.end), let others = rest(end) {
                return [Said(meaning: "year", number: found.value, isSure: false)] + others
            }
            dead.insert(start)
            return nil
        }
        return rest(letters.startIndex)
    }

    private func end(of form: Form, _ letters: ArraySlice<Character>, _ start: Int) -> (end: Int, number: Int?)? {
        var place = start, value: Int?
        for letter in form.letters {
            switch letter {
            case "#":
                guard let found = number(letters, place) else { return nil }
                (value, place) = (found.value, found.end)
            case "*":
                var count = 0
                while place < letters.endIndex, letters[place] != " " { (place, count) = (place + 1, count + 1) }
                if count > Self.longestEnd { return nil }
            default:
                guard place < letters.endIndex, letters[place] == letter else { return nil }
                place += 1
            }
        }
        return wordEnd(letters, place).map { ($0, value) }
    }

    /// Where the next word begins, if one ends here.
    private func wordEnd(_ letters: ArraySlice<Character>, _ place: Int) -> Int? {
        if !hasGaps || place >= letters.endIndex { return place }
        return letters[place] == " " ? place + 1 : nil
    }

    private func number(_ letters: ArraySlice<Character>, _ start: Int) -> (value: Int, end: Int)? {
        let digits = letters[start...].prefix { $0.isASCII && $0.isNumber }
        return digits.count > 4 ? nil : Int(String(digits)).map { ($0, digits.endIndex) }
    }

    // MARK: Spelling

    /// Small letters without accents and signs, and one gap between words, or none where the language has none. What someone types without
    /// its accents is understood too.
    static func plain(_ text: String, _ hasGaps: Bool, keeping marks: String = "") -> String {
        // Folding an accent away would make another letter of a Japanese one.
        var text = hasGaps ? text.replacing("ı", with: "i").replacing("İ", with: "i").replacing("ß", with: "ss") : text
        text = text.folding(options: hasGaps ? [.caseInsensitive, .diacriticInsensitive, .widthInsensitive] : [.caseInsensitive, .widthInsensitive], locale: nil)
            .precomposedStringWithCanonicalMapping.lowercased()
        // "2h" is "2 h".
        if hasGaps, marks.isEmpty { text = text.replacing(#/(\d)(h|std|min)\b/#) { "\($0.1) \($0.2)" } }
        let words = text.split { !$0.isLetter && !$0.isNumber && !marks.contains($0) && $0 != "ー" }
        return words.joined(separator: hasGaps ? " " : "")
    }

    private static func trimmed(_ letters: ArraySlice<Character>) -> ArraySlice<Character> {
        var letters = letters.drop { $0 == " " }
        while letters.last == " " { letters.removeLast() }
        return letters
    }

    /// "corean(o|a)" is "coreano" and "coreana". The innermost come first: "(anterior(|es) a|antes de) #".
    private static func spelt(_ word: String) -> [String] {
        guard let close = word.firstIndex(of: ")"), let open = word[..<close].lastIndex(of: "(") else {
            return [word]
        }
        let parts = word[word.index(after: open)..<close].split(separator: "|", omittingEmptySubsequences: false)
        let begins = word[..<open], ends = word[word.index(after: close)...]
        return parts.flatMap { spelt("\(begins)\($0)\(ends)") }
    }

    private static func like(_ word: String, _ hasGaps: Bool) -> LikeForm {
        func part(_ text: some StringProtocol) -> [Character] {
            let plain = Array(plain(String(text), hasGaps))
            return plain.isEmpty || !hasGaps ? plain : [" "] + plain + [" "]
        }
        let isNameFirst = word.last == "~", halves = word.split(omittingEmptySubsequences: false) { $0 == "@" || $0 == "~" }.map(String.init)
        // What stands before the name begins the text.
        return LikeForm(before: Array(part(halves[0]).drop { $0 == " " }), between: part(halves[1]), isNameFirst: isNameFirst)
    }
}

extension WishWords {
    /// The viewer's own language first, then the others that their device is set to. English is always understood.
    static func inUse(_ code: String = AppLanguage.code, _ others: [String] = Locale.preferredLanguages) -> [WishWords] {
        var seen: Set<String> = []
        return ([code] + others).map { String($0.prefix(2)) }.filter { seen.insert($0).inserted }.compactMap(named)
    }

    /// Each list is read when it is first needed.
    static func named(_ code: String) -> WishWords? {
        switch code.prefix(2) {
        case "es": spanish
        case "pt": portuguese
        case "fr": french
        case "de": german
        case "it": italian
        case "ru": russian
        case "tr": turkish
        case "ja": japanese
        case "ko": korean
        case "zh": chinese
        default: nil
        }
    }

    /// Home's themes, by a word for each. `WishTopic` has two of them itself.
    static let themes = [
        "heists": "Heists and robberies", "spies": "Spies and secret agents", "space": "Lost in space", "vampires": "Vampires, zombies and werewolves",
        "detectives": "Detectives on the case", "killers": "Serial killers", "lawyers": "Lawyers and courtrooms", "time": "Time travel",
        "hospitals": "Hospitals and doctors", "school": "School and college", "superheroes": "Superheroes", "robots": "Robots and artificial minds",
        "mobsters": "Mobsters", "kings": "Kings, queens and thrones", "apocalypse": "The end of the world", "magic": "Magic and witches", "animals": "Animals",
        "revenge": "Revenge", "ghosts": "Haunted houses and ghosts", "musicians": "Music and musicians", "newyork": "In New York", "sea": "At sea",
        "police": "Police and patrols", "assassins": "Fighters and assassins", "soldiers": "Soldiers", "road": "On the road", "weddings": "Weddings", "kitchen": "In the kitchen",
    ]

    static let genres: Set = [
        "Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy", "History", "Horror", "Mystery", "Romance",
        "Sci-Fi", "Sport", "Thriller", "War", "Western", "Reality-TV", "Talk-Show", "Game-Show",
    ]
}
