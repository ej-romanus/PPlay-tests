import Foundation

/// A question in everyday words that has films or series for an answer, such as "highest rated Metacritic movie", "longest film ever" or
/// "Nolan films ranked": who or what puts them in order, and which of them. What it can't make sense of is no question.
struct Question: Equatable, Sendable {
    enum Order: String, CaseIterable, Sendable {
        case rating, length, day, oscars, bestPicture, emmys, money, fame
    }

    enum Role: Sendable { case played, made }

    struct Name: Equatable, Sendable {
        /// As it was typed, which can be a last name alone.
        var text: String
        var role: Role?
    }

    var order = Order.rating
    /// The highest, longest, newest or best known comes first.
    var isHighest = true
    /// `nil` when nobody is named.
    var rater: Rater?
    /// "Top 10"
    var count: Int?
    /// Someone who played in them or made them, or something else that a few titles have to do with, such as "marvel". Whoever answers has
    /// to know it.
    var name: Name?
    /// Which of them. Its kind is `nil` when both were asked for, or none was named.
    var findings = Findings()

    var types: [String] { findings.type.map { [$0] } ?? [HomePlan.films, HomePlan.series] }

    init(order: Order = .rating, isHighest: Bool = true, rater: Rater? = nil, count: Int? = nil, name: Name? = nil, findings: Findings = Findings()) {
        (self.order, self.isHighest, self.rater, self.count, self.name, self.findings) = (order, isHighest, rater, count, name, findings)
    }

    /// - Parameters:
    ///   - year: this one.
    ///   - languages: what it may be written in besides English.
    init?(_ text: String, year: Int, languages: [WishWords] = WishWords.questionsInUse()) {
        for language in languages {
            if let question = Self.read(text, year: year, in: language) { self = question; return }
        }
        guard let question = Self.english(text, year: year) else { return nil }
        self = question
    }
}

// MARK: What was said

extension Question {
    /// What a word can say besides what a description has.
    enum Meaning: String, Sendable {
        /// "Highest" and "lowest" say something only together with a rating.
        case high, low, best, worst, longest, shortest, newest, oldest, mostPopular, oscars, bestPicture, emmys, money, ranked, inOrder, score, count
        case critics, audience, thisYear, lastYear, thisDecade, thisCentury, films, series, filler
    }

    /// Puts together what the words said.
    fileprivate struct Reading {
        let year: Int
        var findings = Findings()
        var rater: Rater?
        var count: Int?
        var name: Name?
        /// It came after "by" or "with". "Of" says nothing: "The Best of Youth".
        var isMarked = false
        private var order: (what: Order, isHighest: Bool)?
        private var level: Bool?, isBest: Bool?
        private var isMixed = false, hasScore = false, isRanked = false, isInOrder = false
        private(set) var types: Set<String> = []

        init(year: Int) { self.year = year }

        /// Something that puts them in order was said.
        var hasOrder: Bool { order != nil || level != nil || isBest != nil || isRanked || isInOrder }

        mutating func add(_ meaning: Meaning, _ number: Int? = nil) {
            switch meaning {
            case .high: level = level ?? true
            case .low: level = level ?? false
            // "Best Worst Movie" is one.
            case .best: isMixed = isMixed || isBest == false; isBest = isBest ?? true
            case .worst: isMixed = isMixed || isBest == true; isBest = isBest ?? false
            case .longest: put(.length, true)
            case .shortest: put(.length, false)
            case .newest: put(.day, true)
            case .oldest: put(.day, false)
            case .mostPopular: put(.fame, true)
            case .oscars: put(.oscars, true)
            case .bestPicture: put(.bestPicture, true)
            case .emmys: put(.emmys, true)
            case .money: put(.money, true)
            case .ranked: isRanked = true
            case .inOrder: isInOrder = true
            case .score: hasScore = true
            case .count: count = number
            case .critics: rater = rater ?? .metacritic
            // "Rotten Tomatoes audience score"
            case .audience: rater = rater == nil || rater == .tomatoes ? .audience : rater
            case .thisYear: years(year...year)
            case .lastYear: years(year - 1...year - 1)
            case .thisDecade: years(year / 10 * 10...year)
            case .thisCentury: years(2000...year)
            case .films: types.insert(HomePlan.films)
            case .series: types.insert(HomePlan.series)
            case .filler: break
            }
        }

        mutating func add(_ rater: Rater) { self.rater = self.rater == .audience && rater == .tomatoes ? .audience : rater }

        mutating func years(_ years: ClosedRange<Int>) { (findings.years, findings.isSure) = (years, true) }

        private mutating func put(_ what: Order, _ isHighest: Bool) { order = order ?? (what, isHighest) }

        /// `nil` when they aren't enough of a question. "Best" alone isn't, and "best comedy" could be a name.
        func question() -> Question? {
            let asked: (what: Order, isHighest: Bool)
            if let order { asked = order }
            else if let isBest { asked = (.rating, isBest) }
            else if let level, hasScore || rater != nil { asked = (.rating, level) }
            else if isRanked || rater != nil && hasScore { asked = (.rating, true) }
            else if isInOrder { asked = (.day, false) }
            // "Top 10"
            else if count != nil { asked = (.rating, true) }
            else { return nil }
            // Those are found in a way of their own.
            guard !isMixed, !findings.isHidden, (count ?? 1) > 0, (count ?? 1) <= 100 else { return nil }
            let hasKind = !types.isEmpty || findings.isSure, saysEnough = [.oscars, .bestPicture, .emmys, .money].contains(asked.what)
            guard hasKind || rater != nil && asked.what == .rating || isMarked || saysEnough, name == nil || isMarked || hasKind else { return nil }
            var findings = findings
            findings.type = types.count == 1 ? types.first : nil
            return Question(order: asked.what, isHighest: asked.isHighest, rater: asked.what == .rating ? rater : nil, count: count, name: name, findings: findings)
        }
    }
}

// MARK: Who rates

extension Rater {
    /// Without gaps, as "Rotten Tomatoes" and "letter boxd" are written in many ways.
    private static let written: [(name: String, rater: Rater)] = [
        ("imdb", .imdb), ("internetmoviedatabase", .imdb), ("metacritic", .metacritic), ("metascore", .metacritic), ("metacriticscore", .metacritic),
        ("rottentomatoes", .tomatoes), ("rottentomato", .tomatoes), ("tomatometer", .tomatoes), ("rt", .tomatoes), ("popcornmeter", .audience),
        ("letterboxd", .letterboxd), ("letterbox", .letterboxd), ("trakt", .trakt), ("tmdb", .tmdb), ("themoviedb", .tmdb), ("themoviedatabase", .tmdb),
        ("ebert", .ebert), ("eberts", .ebert), ("rogerebert", .ebert), ("rogereberts", .ebert), ("myanimelist", .anime), ("mdblist", .together),
        ("메타크리틱", .metacritic), ("로튼토마토", .tomatoes), ("레터박스", .letterboxd), ("メタクリティック", .metacritic), ("ロッテントマト", .tomatoes),
        ("ロッテントマトズ", .tomatoes), ("烂番茄", .tomatoes), ("метакритик", .metacritic),
    ]
    private static let exact = Dictionary(uniqueKeysWithValues: written.map { ($0.name, $0.rater) })
    /// Longer names can be mistyped.
    private static let long = written.filter { $0.name.count > 6 }.map { (letters: Array($0.name.utf8), rater: $0.rater) }

    /// The site that these words begin with, and how many of them are its name.
    static func named(_ words: ArraySlice<String>) -> (rater: Rater, count: Int)? {
        let joined = (1...3).reversed().compactMap { count in words.count >= count ? (name: words.prefix(count).joined(), count: count) : nil }
        for (name, count) in joined { if let rater = exact[name] { return (rater, count) } }
        for (name, count) in joined.reversed() where name.count > 6 {
            let letters = Array(name.utf8)
            if let found = long.first(where: { isNearly(letters, $0.letters) }) { return (found.rater, count) }
        }
        return nil
    }

    /// One letter is missing, too many or wrong, or two are in each other's place.
    private static func isNearly(_ one: [UInt8], _ other: [UInt8]) -> Bool {
        guard abs(one.count - other.count) < 2, let place = zip(one, other).enumerated().first(where: { $1.0 != $1.1 })?.offset else { return abs(one.count - other.count) < 2 }
        let rest = one[place...], others = other[place...]
        if one.count != other.count { return one.count > other.count ? rest.dropFirst().elementsEqual(others) : rest.elementsEqual(others.dropFirst()) }
        return rest.dropFirst().elementsEqual(others.dropFirst())
            || rest.count > 1 && rest.first == others.dropFirst().first && rest.dropFirst().first == others.first && rest.dropFirst(2).elementsEqual(others.dropFirst(2))
    }
}

// MARK: English

extension Question {
    private static let phrases: [String: Meaning] = {
        let all: [(Meaning, String)] = [
            (.high, "highest"), (.low, "lowest"),
            (.best, "best, top, greatest, finest, favourite, favorite, favourites, favorites, most acclaimed, most loved, most liked, most beloved, most praised, highest rated, top rated, best rated, best reviewed"),
            (.worst, "worst, bottom, poorest, least liked, most hated, most disliked, lowest rated, worst rated, worst reviewed"),
            (.longest, "longest"), (.shortest, "shortest"), (.newest, "newest, latest, most recent"), (.oldest, "oldest, earliest"),
            (.mostPopular, "most popular, most watched, most famous, most known, best known, most well known, biggest"),
            (.oscars, "most oscars, most oscar, most oscar wins, most oscars won, most academy awards, most academy award wins, most awards, most award wins, most awarded, most prizes, most decorated"),
            (.bestPicture, "bestpicture, bestpictures, bestpicture oscar, bestpicture oscars, bestpicture winner, bestpicture winners, bestpicture oscar winners, oscar bestpicture, oscar bestpicture winner, "
                + "oscar bestpicture winners, oscars bestpicture, oscar for bestpicture"),
            (.emmys, "most emmys, most emmy, most emmy wins, most emmys won, most emmy awards"),
            (.money, "highest grossing, highest earning, biggest box office, highest box office, most money, most successful, most profitable, top grossing, best selling"),
            (.ranked, "ranked, ranking, rankings, in order of rating, from best to worst, best to worst"),
            (.inOrder, "in order, in order of release, in release order, by release date, in chronological order, chronologically, by year"),
            (.score, "rated, rating, ratings, score, scores, scored, scoring, rates, reviewed, reviews, review, stars"),
            (.critics, "critics, critic, critics score, the critics"), (.audience, "audience, audiences, audience score, audiences score, viewers"),
            (.thisYear, "this year, of the year, this years"), (.lastYear, "last year, last years"), (.thisDecade, "this decade, of the decade"),
            (.thisCentury, "this century, of the century, 21st century"),
            (.filler, "show me, give me, tell me, of all time, all time, ever made, ever, what, whats, which, who, whos, do, does, did, think, thinks, say, says, give, list, lists, according, "
                + "according to, there, be, been, have, or, all, average, overall, right now, currently, can, could, you, im, looking, in the world, as, per, win, wins, won, winning, how, get, got, gets, got the, "
                + "out there, exists, id, just, only, released, called, ranks, at"),
        ]
        return Dictionary(all.flatMap { meaning, words in words.split(separator: ",").map { ($0.trimmingCharacters(in: .whitespaces), meaning) } }, uniquingKeysWith: { first, _ in first })
    }()
    private static let longestPhrase = 4

    private static let markers: [String: Role?] = ["by": .made, "with": .played, "starring": .played, "featuring": .played, "from": .made, "of": nil, "director": .made, "actor": .played, "actress": .played]
    private static let numbers = ["three": 3, "five": 5, "ten": 10, "twenty": 20, "thirty": 30, "fifty": 50, "hundred": 100]

    private static func phrase(_ words: ArraySlice<String>) -> (meaning: Meaning, count: Int)? {
        for count in (1...longestPhrase).reversed() where count <= words.count {
            if let meaning = phrases[words.prefix(count).joined(separator: " ")] { return (meaning, count) }
        }
        return nil
    }

    /// Says how many of these words mean something here. `nil` for a name.
    private static func understood(_ words: ArraySlice<String>, after findings: Findings, year: Int) -> Int? {
        guard let word = words.first else { return nil }
        if let site = Rater.named(words) { return site.count }
        if let phrase = phrase(words) { return phrase.count }
        if ["directed", "made", "by"].contains(word) || markers[word] != nil || Findings.kinds[word] != nil { return 1 }
        var findings = findings
        return findings.read(words, year: year)
    }

    private static func english(_ text: String, year: Int) -> Question? {
        // Elsewhere that is any film with an Oscar.
        let text = text.replacing(#/best picture/#.ignoresCase(), with: "bestpicture")
        var words = Wished.words(text)[...], reading = Reading(year: year)
        guard 2...18 ~= words.count else { return nil }
        /// The word before was "by" or "with", or it put them in order, or was "in".
        var marker: Role??, wasOrder = false, wasIn = false

        while let word = words.first {
            let (role, afterOrder, afterIn) = (marker, wasOrder, wasIn)
            (marker, wasOrder, wasIn) = (nil, false, word == "in")

            // "With Oscar Isaac"
            if role != nil, words.count > 1, Rater.named(words) == nil, phrase(words) == nil, !Findings.fillers.contains(word), Findings.kinds[word] == nil {
                var findings = reading.findings
                if findings.read(words, year: year) == 1, understood(words.dropFirst(), after: findings, year: year) == nil {
                    guard take(&words, 2, role, &reading, year: year) else { return nil }
                    continue
                }
            }
            if let site = Rater.named(words) {
                reading.add(site.rater)
                words.removeFirst(site.count)
                continue
            }
            if let phrase = phrase(words) {
                let hadOrder = reading.hasOrder
                reading.add(phrase.meaning)
                wasOrder = reading.hasOrder && !hadOrder || afterOrder && phrase.meaning == .score
                words.removeFirst(phrase.count)
                continue
            }
            if let kind = Findings.kinds[word] {
                // "Best in show" is a prize for dogs.
                if afterIn, !kind.isMany { return nil }
                reading.add(kind.type == HomePlan.films ? .films : .series)
                words.removeFirst()
                continue
            }
            if let count = Int(word) ?? numbers[word], count < 1000, afterOrder || phrase(words.dropFirst()).map({ [.best, .worst, .high, .low, .longest, .shortest, .newest, .oldest, .mostPopular].contains($0.meaning) }) == true {
                reading.add(.count, count)
                words.removeFirst()
                continue
            }
            if let (years, count) = years(words, year: year) {
                reading.years(years)
                words.removeFirst(count)
                continue
            }
            if ["directed", "made"].contains(word) { marker = .some(.made); words.removeFirst(); continue }
            if let role = markers[word] { marker = .some(role); words.removeFirst(); continue }
            if let count = reading.findings.read(words, year: year) {
                // "By the Coens"
                if Findings.fillers.contains(word) { marker = role }
                words.removeFirst(count)
                continue
            }
            guard take(&words, 1, role, &reading, year: year) else { return nil }
        }
        return reading.question()
    }

    /// A name, up to the next word that means something. There can only be one, and without "by" or "with" it stands before the kind.
    private static func take(_ words: inout ArraySlice<String>, _ least: Int, _ role: Role??, _ reading: inout Reading, year: Int) -> Bool {
        guard reading.name == nil, role != nil || reading.types.isEmpty, let first = words.first, first.contains(where: \.isLetter) else { return false }
        var name = Array(words.prefix(least))
        words.removeFirst(name.count)
        while let word = words.first, name.count < 5, understood(words, after: reading.findings, year: year) == nil {
            name.append(word)
            words.removeFirst()
        }
        (reading.name, reading.isMarked) = (Name(text: name.joined(separator: " "), role: role ?? nil), (role ?? nil) != nil)
        return true
    }

    /// "Between 1990 and 1999", "1990 to 1999"
    private static func years(_ words: ArraySlice<String>, year: Int) -> (years: ClosedRange<Int>, count: Int)? {
        let all = Array(words.prefix(4)), start = all.first == "between" ? 1 : 0
        guard all.count > start + 1, let first = Int(all[start]), 1900...year ~= first else { return nil }
        let second = ["to", "and", "until", "till"].contains(all[start + 1]) ? start + 2 : start + 1
        guard all.count > second, let last = Int(all[second]), first...max(first, year) ~= last else { return nil }
        return (first...last, second + 1)
    }
}

// MARK: Other languages

extension Question {
    /// The site is written the same everywhere, and so is most people's name. The language's own list has to know everything else.
    private static func read(_ text: String, year: Int, in language: WishWords) -> Question? {
        var parts = parts(text, hasGaps: language.hasGaps), rater: Rater?
        guard parts.count < 20, parts.count > 1 || !language.hasGaps else { return nil }
        var place = 0
        while place < parts.count {
            if parts[place].isLatin, let site = Rater.named(parts[place...].prefix { $0.isLatin }.map(\.text)[...]) {
                rater = site.rater
                parts.removeSubrange(place..<place + site.count)
                // What it was stands apart from what comes after it.
                if parts.indices.contains(place) { parts[place].isApart = true }
            } else { place += 1 }
        }
        func question(_ parts: [Part], _ name: String?) -> Question? {
            let text = parts.reduce(into: "") { $0 += ($1.isApart ? " " : "") + $1.text }
            guard let said = language.read(text) else { return nil }
            var reading = Reading(year: year)
            if let rater { reading.add(rater) }
            if let name { reading.name = Name(text: name) }
            for one in said {
                if let meaning = Meaning(rawValue: one.meaning) {
                    reading.add(meaning, one.number)
                    if one.isSure { reading.findings.isSure = true }
                } else { guard reading.findings.add(one, year: year) else { return nil } }
            }
            return reading.question()
        }
        if let found = question(parts, nil) { return found }
        // One of the others may be a name.
        for count in 1...4 {
            for start in parts.indices where start + count <= parts.count {
                let name = parts[start..<start + count]
                guard name.allSatisfy({ $0.isLatin && !$0.text.allSatisfy(\.isNumber) }), name.reduce(0, { $0 + $1.text.count }) > 3 else { continue }
                var rest = parts
                rest.removeSubrange(start..<start + count)
                if rest.indices.contains(start) { rest[start].isApart = true }
                if let found = question(rest, name.map(\.text).joined(separator: " ")) { return found }
            }
        }
        return nil
    }

    private struct Part {
        var text: String
        var isLatin: Bool
        /// There was a gap before it.
        var isApart: Bool
    }

    /// The words, and "imdb에서" as two of them.
    private static func parts(_ text: String, hasGaps: Bool) -> [Part] {
        var parts: [Part] = [], isApart = true
        // Without gaps `plain` would join the words of a name.
        let text = hasGaps ? WishWords.plain(text, true) : text.folding(options: [.caseInsensitive, .widthInsensitive], locale: nil).precomposedStringWithCanonicalMapping.lowercased()
        for letter in text {
            guard letter.isLetter || letter.isNumber || letter == "ー" else { isApart = true; continue }
            let isLatin = letter.isASCII && (letter.isLetter || letter.isNumber), isNumber = letter.isNumber
            if !isApart, let last = parts.last, last.isLatin == isLatin || isNumber && !last.isLatin { parts[parts.count - 1].text.append(letter) }
            else { parts.append(Part(text: String(letter), isLatin: isLatin, isApart: isApart)) }
            isApart = false
        }
        return parts
    }
}
