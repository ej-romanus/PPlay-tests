import Foundation

/// What someone looks for without a name, such as "funny korean series from the 90s". Only words that it knows count. One that it doesn't
/// know mostly makes it a name or a person after all.
struct Wished: Equatable, Sendable {
    /// One for films, one for series, or both.
    let ideas: [HomeIdea]
    /// Hardly anyone means a name by it. "Scary movie" can be one, "scary movies" can't.
    let isSure: Bool
    /// The name after "films like". There are no ideas then.
    var like: String?
    /// The one word that means nothing here, as it was typed.
    private(set) var leftOut: String?
    /// All of them have to fit too.
    private(set) var topics: [WishTopic] = []
    /// "zombie", when that is all it is about. The theme has vampires and werewolves as well.
    private(set) var only: String?

    /// - Parameters:
    ///   - year: this one.
    ///   - languages: what it may be written in besides English.
    init?(_ text: String, year: Int, languages: [WishWords] = WishWords.inUse()) {
        // The ranges below begin with 1900, and the year 8 of another calendar would stop the app.
        let year = max(year, 1900)
        for language in languages {
            if let wish = Self(text, year: year, in: language) { self = wish; return }
        }
        self.init(english: text, year: year)
    }

    private init?(_ text: String, year: Int, in language: WishWords) {
        if let like = language.likeness(text) {
            let kinds = like.said.compactMap { ["films": HomePlan.films, "series": HomePlan.series][$0.meaning] }
            self.init(like: like.name, kinds.last)
            return
        }
        guard let said = language.read(text) else { return nil }
        var found = Findings()
        for one in said { guard found.add(one, year: year) else { return nil } }
        self.init(found)
    }

    private init(like name: String, _ type: String?) { (ideas, isSure, like, likeType) = ([], true, name, type) }

    private init?(_ found: Findings) {
        guard found.saysSomething else { return nil }
        ideas = (found.type.map { [$0] } ?? [HomePlan.films, HomePlan.series]).compactMap(found.idea)
        (isSure, topics, leftOut) = (found.isSure, found.topics, found.leftOut)
        only = found.themes.count == 1 && found.topics.isEmpty ? found.themeSaid : nil
        if ideas.isEmpty { return nil }
    }

    private init?(english text: String, year: Int) {
        var words = Self.words(text)
        guard !words.isEmpty, words.count <= 14 else { return nil }
        if let (type, name) = Self.likeness(words) {
            self.init(like: name, type)
            return
        }
        var found = Findings()
        // Names have "the" where nobody who describes something writes it: "Ted: The Animated Series".
        var isCorrected = false
        while let word = words.first {
            if let count = found.read(words[...], year: year) {
                words.removeFirst(count)
            } else if !isCorrected, found.leftOut == nil, let meant = Findings.meant(by: word) {
                (words[0], isCorrected) = (meant, true)
            } else if !isCorrected, found.leftOut == nil, !Findings.denials.contains(word), words.dropFirst().first != "the" {
                found.leftOut = word
                words.removeFirst()
            } else { return nil }
        }
        // With a word that says nothing here it is only a description when the others leave no doubt.
        guard found.leftOut == nil || found.hasManyOfAKind && found.saysWhich else { return nil }
        self.init(found)
    }

    /// Only films, or only series, like that one.
    private(set) var likeType: String?

    /// "Something like Heat", "films similar to Heat"
    private static func likeness(_ words: [String]) -> (type: String?, name: String)? {
        guard let place = words.firstIndex(where: { $0 == "like" || $0 == "similar" }), 1...4 ~= place else { return nil }
        var name = words[(place + 1)...]
        if words[place] == "similar" { guard name.first == "to" else { return nil }; name.removeFirst() }
        let before = words[..<place], kinds = before.compactMap { Findings.kinds[$0]?.type }
        guard !name.isEmpty, !kinds.isEmpty || before.contains("something") || before.contains("anything"),
              before.allSatisfy({ Findings.kinds[$0] != nil || Findings.fillers.contains($0) }) else { return nil }
        return (kinds.last, name.joined(separator: " "))
    }

    /// "Sci-Fi films, from the '90s" is "scifi films from the 90s".
    static func words(_ text: String) -> [String] {
        // "2h" is "2 h".
        let said = text.lowercased().filter { $0 != "'" && $0 != "’" }.replacing(#/(\d)(hours?|hrs?|h|minutes?|mins?)\b/#) { "\($0.1) \($0.2)" }
        var text = " " + said.map { $0.isLetter || $0.isNumber ? String($0) : " " }.joined() + " "
        for (long, short) in [("science fiction", "scifi"), ("sci fi", "scifi"), ("rom com", "romcom"), ("rom coms", "romcom"), ("feel good", "feelgood"),
                              ("tv shows", "series"), ("tv series", "series"), ("tv show", "series"), ("game shows", "gameshows"), ("game show", "gameshows"),
                              ("talk shows", "talkshows"), ("talk show", "talkshows"), ("reality tv", "reality"), ("k drama", "kdrama"), ("k dramas", "kdramas"),
                              ("mini series", "miniseries"), ("limited series", "miniseries"), ("dark comedy", "darkcomedy"), ("dark comedies", "darkcomedies"),
                              ("black comedy", "darkcomedy"), ("black comedies", "darkcomedies"), ("psychological thriller", "psychothriller"),
                              ("psychological thrillers", "psychothrillers"), ("of all time", "ever"), ("all time", "ever"), ("must see", "best"), ("must watch", "best"), ("best picture", "oscar"), ("date night", "romantic"),
                              ("black and white", "blackandwhite"), ("spaghetti western", "spaghettiwestern"), ("spaghetti westerns", "spaghettiwesterns"), ("the series", "show")] {
            text = text.replacingOccurrences(of: " \(long) ", with: " \(short) ")
        }
        return text.split(separator: " ").map(String.init)
    }
}

/// What the words said so far.
struct Findings: Equatable, Sendable {
    var type: String?
    var genres: [String] = []
    var countries: [String] = []
    var years: ClosedRange<Int>?
    var themes: [[String]] = []
    /// The word for the last of them.
    var themeSaid: String?
    var topics: [WishTopic] = []
    var leftOut: String?
    var hasManyOfAKind = false
    /// "Something" alone says that a description comes.
    var isAnything = false
    var prize = false
    var isBest = false, isHidden = false, isPopular = false
    var longest: Int?
    var isSure = false

    /// A good one, or a series, is not enough of a description by itself. Neither is a year, which can be a film's name.
    var saysSomething: Bool {
        saysWhich || !countries.isEmpty || type != nil && (years != nil || prize || isBest || isHidden || isPopular || longest != nil)
            || years.map { $0.count > 1 } == true && isSure || prize || isHidden || isBest && isSure || isAnything && longest != nil
    }

    var saysWhich: Bool { !genres.isEmpty || !themes.isEmpty || !topics.isEmpty }

    /// Says how many of the next words it understood, or `nil` for none.
    mutating func read(_ words: ArraySlice<String>, year: Int) -> Int? {
        let word = words[words.startIndex], next = words.dropFirst().first
        func number(_ place: Int) -> Int? { words.dropFirst(place).first.flatMap { Int($0) } }

        if word == "show", next == "me" { return 2 }
        if let kind = Self.kinds[word] {
            type = kind.type
            if kind.isMany { (isSure, hasManyOfAKind) = (true, true) }
            return 1
        }
        // "Top 10", "IMDb top 250"
        if word == "top", let count = number(1), 1...1000 ~= count {
            isBest = true
            return 2
        }
        // "Under 90 minutes", "less than 2 hours", "shorter than 100 min"
        let under = ["under", "below"].contains(word) ? 1 : ["less", "shorter"].contains(word) && next == "than" ? 2 : 0
        if under > 0, let count = number(under), let unit = words.dropFirst(under + 1).first {
            guard let minutes = ["minutes", "minute", "min", "mins"].contains(unit) ? count : ["hours", "hour", "h", "hr", "hrs"].contains(unit) ? count * 60 : nil,
                  50...240 ~= minutes else { return nil }
            (longest, isSure) = (minutes, true)
            return under + 2
        }
        // "Before 1970", "since 2015"
        if let edge = number(1), 1900...year ~= edge {
            switch word {
            case "before" where edge > 1900: years = 1900...edge - 1
            case "after" where edge < year: years = edge + 1...year
            case "since": years = edge...year
            default: return other(words, year: year)
            }
            isSure = true
            return 2
        }
        return other(words, year: year)
    }

    private mutating func other(_ words: ArraySlice<String>, year: Int) -> Int? {
        let word = words[words.startIndex]
        if let begins = Self.decade(word) {
            (years, isSure) = (begins...begins + 9, true)
            return 1
        }
        if let one = Int(word), 1900...year ~= one {
            years = one...one
            return 1
        }
        if let said = WishTopic.read(words) {
            add(said.topic)
            if said.isSure { isSure = true }
            return said.count
        }
        if let known = Self.genres[word] {
            for genre in known.genres where !genres.contains(genre) { genres.append(genre) }
            if let country = known.country { countries = [country] }
            if known.isMany { isSure = true }
            return 1
        }
        if let place = Self.countries[word] {
            countries = place
            return 1
        }
        if let first = words.dropFirst().first, let place = Self.countries["\(word) \(first)"] {
            countries = place
            return 2
        }
        switch word {
        case "best", "acclaimed", "excellent", "masterpiece", "masterpieces": isBest = true
        case "ever": return isBest ? 1 : nil
        case "imdb", "imdbs": (isBest, isSure) = (true, true)
        case "rated": return isBest || isPopular ? 1 : nil
        case "highly", "top": isBest = true
        case "hidden", "underrated", "overlooked", "unknown": isHidden = true
        case "gems", "gem": return isHidden ? 1 : nil
        case "popular", "trending", "famous": isPopular = true
        case "oscar", "oscars", "emmy", "emmys", "award", "awards", "prize", "prizes": prize = true
        case "winning", "winner", "winners", "won": return prize ? 1 : nil
        case "short": longest = 95
        case "silent": years = 1900...1929
        case "blackandwhite": years = 1900...1960
        case "something", "anything": isAnything = true
        case "old", "older", "classic", "classics": years = 1900...1979
        case "new", "newest", "recent", "latest": years = year - 1...year
        default:
            if let theme = Self.theme(words) {
                themes.append(theme.words)
                themeSaid = theme.said
                return theme.count
            }
            return Self.fillers.contains(word) ? 1 : nil
        }
        return 1
    }

    private mutating func add(_ topic: WishTopic) {
        if !topics.contains(topic) { topics.append(topic) }
        if let only = topic.type { type = only }
        for genre in topic.genres where !genres.contains(genre) { genres.append(genre) }
    }

    /// What a list of another language says. False when it makes no sense, such as "before 3000".
    mutating func add(_ said: WishWords.Said, year: Int) -> Bool {
        let number = said.number ?? 0
        if said.isSure { isSure = true }
        switch said.meaning {
        case "films": type = HomePlan.films
        case "series": type = HomePlan.series
        case "best": isBest = true
        case "hidden": isHidden = true
        case "popular": isPopular = true
        case "prize": prize = true
        case "short": longest = 95
        case "old": years = 1900...1979
        case "new": years = year - 1...year
        case "minutes", "hours":
            let minutes = said.meaning == "hours" ? number * 60 : number
            guard 50...240 ~= minutes else { return false }
            (longest, isSure) = (minutes, true)
        case "before", "after", "since", "year":
            guard 1900...year ~= number else { return false }
            switch said.meaning {
            case "before" where number > 1900: years = 1900...number - 1
            case "after" where number < year: years = number + 1...year
            case "since": years = number...year
            case "year": years = number...number
            default: return false
            }
            if said.meaning != "year" { isSure = true }
        case "decade":
            guard let begins = Self.decade("\(said.number ?? 1)s") ?? (number == 0 && said.number != nil ? 2000 : nil) else { return false }
            (years, isSure) = (begins...begins + 9, true)
        case let decade where Int(decade) != nil:
            guard let begins = Int(decade) else { return false }
            (years, isSure) = (begins...begins + 9, true)
        case let genre where WishWords.genres.contains(genre): if !genres.contains(genre) { genres.append(genre) }
        case let topic where WishTopic.named(topic) != nil: if let topic = WishTopic.named(topic) { add(topic) }
        case let theme where WishWords.themes[theme] != nil:
            guard let words = HomePlan.themes.first(where: { $0.id == WishWords.themes[theme] })?.words else { return false }
            themes.append(words)
        case "filler", "something": break
        case let place:
            guard let found = Self.countries[place.lowercased()] else { return false }
            countries = found
        }
        return true
    }

    /// `nil` for what there can't be, such as films that are talk shows.
    func idea(_ type: String) -> HomeIdea? {
        let isFilms = type == HomePlan.films
        if isFilms, !AlikeGenres.listedForSeries.isDisjoint(with: genres) { return nil }
        // The more is asked for, the farther down the lists it has to look.
        var pages = genres.isEmpty ? (0..<2).flatMap { number in HomePlan.usual(type).map { PopularLists.Page(type: $0.type, genre: $0.genre, number: number) } }
            : HomePlan.pages(type, genres, 4)
        if isHidden { pages = HomePlan.fartherDown(HomePlan.pages(type, genres.isEmpty ? ["Drama", "Comedy", "Thriller", "Sci-Fi", "Crime"] : genres)) }
        var idea = HomeIdea(id: "described/\(type)", name: isFilms ? tr("Films that fit") : tr("Series that fit"), pages: pages, genres: genres, years: years,
                            countries: countries, prize: prize ? isFilms ? "Oscar" : "Emmy" : nil, words: themes.first ?? [], alsoWords: Array(themes.dropFirst()),
                            longest: isFilms ? longest : nil, order: .trend)
        if isHidden { (idea.isHidden, idea.rating, idea.order) = (true, isFilms ? 7 : 7.6, .rating) }
        else if isBest { (idea.rating, idea.order) = (isFilms ? 7.5 : 8, .rating) }
        return idea
    }

    // MARK: Words

    static let kinds: [String: (type: String, isMany: Bool)] = [
        "film": (HomePlan.films, false), "movie": (HomePlan.films, false), "films": (HomePlan.films, true), "movies": (HomePlan.films, true),
        "flicks": (HomePlan.films, true), "show": (HomePlan.series, false), "series": (HomePlan.series, true), "shows": (HomePlan.series, true),
        "tv": (HomePlan.series, false),
    ]

    private static let genres: [String: (genres: [String], country: String?, isMany: Bool)] = {
        var all: [String: (genres: [String], country: String?, isMany: Bool)] = [:]
        func add(_ genres: [String], _ one: [String], _ many: [String] = [], country: String? = nil) {
            for word in one { all[word] = (genres, country, false) }
            for word in many { all[word] = (genres, country, true) }
        }
        add(["Action"], ["action"])
        add(["Adventure"], ["adventure", "adventurous"], ["adventures"])
        add(["Animation"], ["animation", "animated", "cartoon"], ["cartoons", "animations"])
        add(["Animation"], ["anime"], ["animes"], country: "Japan")
        add(["Biography"], ["biography", "biopic", "biographical"], ["biographies", "biopics"])
        add(["Comedy"], ["comedy", "funny", "hilarious", "lighthearted", "feelgood"], ["comedies"])
        add(["Romance", "Comedy"], ["romcom"], ["romcoms"])
        add(["Comedy", "Crime"], ["darkcomedy"], ["darkcomedies"])
        add(["Thriller", "Mystery"], ["psychothriller"], ["psychothrillers"])
        add(["Crime"], ["crime"])
        add(["Documentary"], ["documentary", "doc"], ["documentaries", "docs"])
        add(["Drama"], ["drama", "dramatic", "emotional"], ["dramas"])
        add(["Family"], ["family", "kids", "children", "childrens", "kid"])
        add(["Fantasy"], ["fantasy"], ["fantasies"])
        add(["History"], ["history", "historical", "historic"])
        add(["Horror"], ["horror", "scary", "creepy", "terrifying"], ["horrors"])
        add(["Mystery"], ["mystery", "whodunit"], ["mysteries", "whodunits"])
        add(["Romance"], ["romance", "romantic"], ["romances"])
        add(["Sci-Fi"], ["scifi", "futuristic"])
        add(["Sport"], ["sport", "sports"])
        add(["Thriller"], ["thriller", "suspense", "suspenseful", "tense", "thrilling"], ["thrillers"])
        add(["War"], ["war"])
        add(["Western"], ["western"], ["westerns"])
        add(["Western"], ["spaghettiwestern"], ["spaghettiwesterns"], country: "Italy")
        add(["Reality-TV"], ["reality"])
        add(["Talk-Show"], [], ["talkshows"])
        add(["Game-Show"], [], ["gameshows"])
        return all
    }()

    /// "Korean", and "Korea" too.
    static let countries: [String: [String]] = {
        var all = Dictionary(uniqueKeysWithValues: HomePlan.places.map { ($0.word.lowercased(), $0.countries) })
        for place in HomePlan.places { for country in place.countries { all[country.lowercased()] = [country] } }
        all["turkey"] = all["turkish"]
        all["türkiye"] = all["turkish"]
        for (word, same) in [("uk", "british"), ("english", "british"), ("britain", "british"), ("england", "british"), ("korea", "korean"), ("scandinavian", "nordic"), ("bollywood", "indian")] {
            all[word] = all[same]
        }
        for (word, country) in [("danish", "Denmark"), ("swedish", "Sweden"), ("norwegian", "Norway"), ("finnish", "Finland"), ("icelandic", "Iceland"),
                                ("american", "United States"), ("usa", "United States"), ("belgian", "Belgium"), ("belgium", "Belgium"), ("austrian", "Austria"),
                                ("swiss", "Switzerland"), ("argentinian", "Argentina"), ("thai", "Thailand"), ("thailand", "Thailand"), ("iranian", "Iran"),
                                ("russian", "Russia"), ("israeli", "Israel"), ("taiwanese", "Taiwan")] { all[word] = [country] }
        return all
    }()

    private static let named = ["twenties": 1920, "thirties": 1930, "forties": 1940, "fifties": 1950, "sixties": 1960, "seventies": 1970, "eighties": 1980, "nineties": 1990]

    /// "80s", "1980s" and "eighties"
    private static func decade(_ word: String) -> Int? {
        if let begins = named[word] { return begins }
        guard word.last == "s", let number = Int(word.dropLast()), number % 10 == 0 else { return nil }
        if 1900...2090 ~= number { return number }
        guard word.count == 3, 0...90 ~= number else { return nil }
        return number < 30 ? 2000 + number : 1900 + number
    }

    /// What Home has a row about: "vampires", "time travel", "a heist".
    private static func theme(_ words: ArraySlice<String>) -> (words: [String], said: String, count: Int)? {
        for count in [3, 2, 1] where words.count >= count {
            let said = words.prefix(count).joined(separator: " ")
            for theme in HomePlan.themes {
                if let one = theme.words.first(where: { $0.replacing("-", with: " ") == said || $0 + "s" == said || $0 + "es" == said }) { return (theme.words, one, count) }
            }
        }
        return nil
    }

    /// The one known word that this is with a letter wrong, too few or too many. Short words are too much alike.
    static func meant(by word: String) -> String? {
        guard word.count > 4, !word.contains(where: \.isNumber) else { return nil }
        let letters = Array(word.unicodeScalars)
        // "Thrillers" and "thriller" are both one letter from "thrilles", and mean the same.
        let near = known.filter { abs($0.unicodeScalars.count - letters.count) < 2 && Spelling.distance(letters[...], Array($0.unicodeScalars)[...], limit: 1) != nil }.sorted { $0.count > $1.count }
        guard let first = near.first, near.allSatisfy({ first.hasPrefix($0) }) else { return nil }
        return first
    }

    private static let known = (Array(kinds.keys) + genres.keys + countries.keys + WishTopic.singles + ["popular", "famous", "hidden", "underrated", "classic", "classics", "oscar", "newest", "recent"])
        .filter { $0.count > 4 && !$0.contains(" ") }

    /// "Superheroes but not Marvel" is no wish for Marvel.
    static let denials: Set<String> = ["not", "no", "without", "except", "but", "never"]

    static let fillers: Set<String> = [
        "a", "an", "the", "some", "any", "me", "i", "we", "us", "my", "something", "anything", "stuff", "one", "ones", "to", "watch", "see", "find", "show", "want", "need",
        "for", "about", "with", "from", "in", "of", "on", "and", "that", "thats", "is", "are", "was", "were", "it", "its", "set", "based", "made", "good", "great", "nice",
        "really", "very", "please", "like", "lots", "lot", "full", "years", "year", "tonight", "night", "evening", "during", "over", "by", "story", "stories", "having", "has",
    ]
}

/// Finds what fits a description in the lists of popular titles.
struct DescribedFinder: Sendable {
    struct Row: Identifiable, Equatable, Sendable {
        var id: String
        var name: String
        var items: [Poster]
    }

    static let most = 60
    /// So many pages of each list are looked through for a name.
    private static let pages = 3
    var lists = PopularLists.shared
    var alike = AlikeLibrary.shared
    var table = TasteTable.shared
    var shelf = TitleFinder.Shelf.shared

    /// What the viewer has seen comes last: they may want to see it again, but more likely something else.
    /// - Parameter day: as "2026-12-26". `nil` when the lists don't answer.
    func rows(_ described: Wished, seen: SeenTitles, day: String) async -> [Row]? {
        if let name = described.like { return await rows(like: name, described.likeType, seen: seen) }
        var rows: [Row] = [], hasAnswer = false
        for idea in described.ideas {
            let listed = await lists.titles(idea.pages), own = known(idea, described.topics)
            if listed == nil, own.isEmpty { continue }
            hasAnswer = true
            let items = fitting(idea, listed ?? [], own, described, day).filter { $0.poster != nil }.map(\.asPoster)
            let new = items.filter { !seen.contains($0) }, old = items.filter { seen.contains($0) }
            if !items.isEmpty { rows.append(Row(id: idea.id, name: idea.name, items: Array((new + old).prefix(Self.most)))) }
        }
        return hasAnswer ? rows : nil
    }

    /// What PPlay ships with: the topics' collections, or otherwise the good titles of a genre or a time. They have no story, country, length or
    /// rating, so whoever asks for one of those gets the lists alone.
    private func known(_ idea: HomeIdea, _ topics: [WishTopic]) -> [AlikeTitle] {
        guard !topics.isEmpty || !idea.genres.isEmpty || idea.years != nil, !idea.isHidden else { return [] }
        let ids = topics.map(ids)
        // They are all good ones.
        var idea = idea
        idea.rating = nil
        return table.titles.filter { title in idea.id == "described/\(title.type)" && ids.allSatisfy { $0.contains(title.id) } && idea.takes(title, usualTrend: 0) }
    }

    private func ids(_ topic: WishTopic) -> Set<String> { topic.collections.reduce(into: []) { $0.formUnion(table.collections[$1] ?? []) } }

    private func fitting(_ idea: HomeIdea, _ listed: [AlikeTitle], _ own: [AlikeTitle], _ described: Wished, _ day: String) -> [AlikeTitle] {
        if let only = described.only {
            var narrow = idea
            narrow.words = [only]
            let found = narrow.fitting(listed, day: day)
            if found.count >= Self.enough { return found }
        }
        let topics = described.topics, ids = topics.map(ids), found = idea.fitting(listed, day: day).filter { title in zip(topics, ids).allSatisfy { $0.takes(title, known: $1) } }
        guard !own.isEmpty, !topics.isEmpty || found.count < Self.enough else { return found }
        return AlikeTitle.once(found + own).map { (title: $0, quality: table.entry($0).quality) }.enumerated()
            .sorted { ($1.element.quality, $0.offset) < ($0.element.quality, $1.offset) }.map(\.element.title)
    }

    /// With fewer than these the search goes further.
    private static let enough = 12

    private func rows(like name: String, _ type: String?, seen: SeenTitles) async -> [Row]? {
        guard let title = await title(called: name) else { return nil }
        let found = await alike.titles(like: title, orAmong: []).filter { !seen.contains($0) && $0.poster != nil }
        // Films that are like a series aren't in any list, so whoever asks for those gets series.
        return found.isEmpty ? [] : [Row(id: "described/like/\(title.id)", name: tr("Like \(title.name)"), items: Array(found.prefix(Self.most)))]
    }

    /// The one that the Search page has first for this name.
    func title(called name: String) async -> AlikeTitle? {
        let pages = [HomePlan.films, HomePlan.series].flatMap { type in
            (0..<Self.pages).flatMap { number in HomePlan.usual(type).map { PopularLists.Page(type: $0.type, genre: $0.genre, number: number) } }
        }
        let listed = await lists.titles(pages) ?? []
        let finder = TitleFinder(shelf: shelf, popular: listed.enumerated().map { ($0.element.asPoster, $0.offset) })
        guard let id = finder.find(name).top.first?.id else { return nil }
        return listed.first { $0.id == id } ?? table.titles.first { $0.id == id }
    }
}
