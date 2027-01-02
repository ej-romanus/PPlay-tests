import Foundation

/// What a question has for an answer: the first films, the first series, or both.
struct Answer: Equatable, Sendable {
    struct Entry: Identifiable, Equatable, Sendable {
        var poster: Poster
        /// What put it there, as "97%" or "3 h 58 min". `nil` where that has no number.
        var value: String?

        var id: String { poster.id }
    }

    struct Part: Identifiable, Equatable, Sendable {
        var type: String
        /// Whose rating it goes by, which can be another one than was asked for.
        var rater: Rater?
        var entries: [Entry]

        var id: String { type }
    }

    /// Why it goes by somebody else.
    enum Lack: Equatable, Sendable { case key(Rater), refused, usedUp }

    var question: Question
    /// The name as it is written, "Christopher Nolan".
    var person: String?
    var parts: [Part]
    var lack: Lack?
}

/// Looks for the answer: in what comes with PPlay, in the lists of popular titles, and with the viewer's own key at MDBList.
struct Answers: Sendable {
    /// What is known of a title from all of them together.
    private struct Known {
        var fact: Fact
        var listed: AlikeTitle?
        var ratings: [Rater: Double] = [:]
        var votes: [Rater: Int] = [:]
        /// Everyone knows it, whatever the votes say.
        var isWellKnown = false
        var day: String?
    }

    static let most = 60
    private static let usual = 30
    /// With fewer it goes on looking elsewhere.
    private static let enough = 8

    var facts: @Sendable () -> [Fact] = { FactTable.shipped }
    var people: @Sendable () -> PeopleFinder = { everyone }
    var lists = PopularLists.shared
    var table = TasteTable.shared
    var base = MDBList.shared
    var works: @Sendable (String) async -> [Work]? = { await Works.shared.of($0) }
    /// All that MDBList has for one title.
    var ratings: @Sendable (Poster) async -> [Rater: Double] = { await MDBList.shared.ratings(of: $0) }

    private static let everyone = PeopleFinder()

    /// `nil` when there is none.
    /// - Parameter day: today, as "2026-12-26".
    func answer(_ question: Question, day: String) async -> Answer? {
        var known: [String: Known] = [:], person: Person?
        for fact in facts() { known[fact.id] = Known(fact: fact, isWellKnown: true) }
        if let name = question.name {
            guard let found = people().find(name.text).people.first else { return nil }
            person = found
            await take(found, name.role, into: &known)
        }
        // The lists know IMDb's ratings and what is watched these days. Nothing else does.
        let isByIMDb = question.order == .rating && (question.rater ?? .imdb) == .imdb
        if isByIMDb || person == nil && [.day, .fame, .length].contains(question.order) || !question.findings.themes.isEmpty || !question.findings.topics.isEmpty {
            await takeLists(question, into: &known, isPerson: person != nil)
        }
        var lack: Answer.Lack?, parts: [Answer.Part] = []
        if question.order == .rating, let rater = question.rater, rater != .imdb || base.hasKey, person == nil, base.hasKey {
            do { for type in question.types { try await takeCatalogue(question, type, rater, day, into: &known) } }
            catch { lack = switch error as? MDBList.Failure { case .refused: .refused; case .usedUp: .usedUp; default: nil } }
        }
        for type in question.types {
            var fitting = known.values.filter { $0.fact.type == type && fits($0, question.findings) && isOut($0, day) }
            if question.order == .rating {
                var rater = question.rater ?? .imdb
                if person != nil { fitting = await rated(fitting, rater) }
                if person != nil, question.rater == nil { rater = speaker(for: fitting) }
                let best = sorted(fitting, question, rater)
                if best.count >= (person == nil && question.rater != nil && rater != .imdb ? Self.enough : 1) { parts.append(part(type, rater, best, question)) }
                else if rater != .imdb {
                    if lack == nil, !base.hasKey { lack = .key(rater) }
                    if known.values.allSatisfy({ $0.listed == nil }) { await takeLists(question, into: &known, isPerson: person != nil) }
                    fitting = known.values.filter { $0.fact.type == type && fits($0, question.findings) && isOut($0, day) }
                    // The few that it has are still what was asked for.
                    let others = sorted(fitting, question, .imdb)
                    if !others.isEmpty { parts.append(part(type, .imdb, others, question)) } else if !best.isEmpty { parts.append(part(type, rater, best, question)) }
                }
                // Without a connection only the critics' scores are here.
                if parts.last?.type != type, let other = [Rater.metacritic, .tomatoes].first(where: { !sorted(fitting, question, $0).isEmpty }) {
                    parts.append(part(type, other, sorted(fitting, question, other), question))
                }
            } else {
                let best = sorted(fitting, question, nil)
                if !best.isEmpty { parts.append(part(type, nil, best, question)) }
            }
        }
        // "Most Oscars" isn't about the one series that has any.
        if question.findings.type == nil, parts.contains(where: { $0.entries.count >= Self.enough }) { parts.removeAll { $0.entries.count < 3 } }
        return parts.isEmpty ? nil : Answer(question: question, person: person?.name, parts: parts, lack: lack)
    }

    /// Nobody was named, so it goes by whoever has rated nearly all of someone's titles.
    private func speaker(for titles: [Known]) -> Rater {
        func count(_ rater: Rater) -> Int { titles.filter { score($0, rater) != nil }.count }
        let imdb = count(.imdb), metacritic = count(.metacritic), tomatoes = count(.tomatoes)
        if imdb * 10 >= max(metacritic, tomatoes) * 7 { return .imdb }
        return metacritic * 10 >= tomatoes * 7 ? .metacritic : .tomatoes
    }

    private func part(_ type: String, _ rater: Rater?, _ titles: [Known], _ question: Question) -> Answer.Part {
        Answer.Part(type: type, rater: rater, entries: titles.prefix(min(question.count ?? Self.usual, Self.most)).map { title in
            Answer.Entry(poster: poster(title), value: value(title, question.order, rater))
        })
    }

    private func poster(_ title: Known) -> Poster { title.listed.map(\.asPoster).flatMap { $0.poster == nil ? nil : $0 } ?? title.fact.poster }

    // MARK: Where they come from

    /// Only what this person did stays.
    private func take(_ person: Person, _ role: Question.Role?, into known: inout [String: Known]) async {
        let number = Int32(person.id.dropFirst()) ?? 0
        var theirs = known.filter { role != .played && $0.value.fact.makers.contains(number) || role != .made && $0.value.fact.cast.contains(number) }
        for work in await works(person.id) ?? [] {
            let isMeant = switch role { case .played: work.job == .played; case .made: work.job != .played; case nil: true }
            guard isMeant else { continue }
            var title = theirs[work.id] ?? known[work.id] ?? Known(fact: Fact(id: work.id, type: work.type, name: work.name, year: work.year.flatMap { Int($0) }, fame: work.fame))
            title.day = work.day
            theirs[work.id] = title
        }
        known = theirs
    }

    private func takeLists(_ question: Question, into known: inout [String: Known], isPerson: Bool) async {
        let genres = question.findings.genres + question.findings.topics.flatMap(\.genres)
        let pages = question.types.flatMap { type -> [PopularLists.Page] in
            let named = genres.filter { AlikeGenres.listed.contains($0) || AlikeGenres.listedForSeries.contains($0) }
            let usual = named.isEmpty ? (0..<3).flatMap { number in HomePlan.usual(type).map { PopularLists.Page(type: type, genre: $0.genre, number: number) } } : HomePlan.pages(type, named, 5)
            // The best ones of all times, which aren't what most people watch now.
            return question.order == .rating && question.isHighest ? usual + PopularLists.best(type, named) : usual
        }
        for title in await lists.titles(pages) ?? [] {
            if known[title.id] == nil {
                if isPerson { continue }
                known[title.id] = Known(fact: Fact(id: title.id, type: title.type, name: title.name, year: title.year, minutes: title.minutes, countries: FactTable.codes([title.country].compactMap { $0 }),
                                                   genres: title.genres), isWellKnown: table.entry(title.id) != nil)
            }
            known[title.id]?.listed = title
            if let day = title.day { known[title.id]?.day = day }
            if let rating = title.rating, rating > 0 { known[title.id]?.ratings[.imdb] = rating }
        }
    }

    /// Asks for the site's own order and for what most people know. An order by a rating alone begins with titles that three people have seen.
    private func takeCatalogue(_ question: Question, _ type: String, _ rater: Rater, _ day: String, into known: inout [String: Known]) async throws {
        let findings = question.findings
        var asked: [(name: String, value: String)] = [("limit", "100"), ("released_to", day), ("append_to_response", "poster,ratings_all,genres")]
        for genre in findings.genres { asked.append(("genre", genre == "Sci-Fi" ? "science-fiction" : genre.lowercased())) }
        if findings.genres.count > 1 { asked.append(("genre_mode", "and")) }
        let countries = FactTable.codes(findings.countries)
        if !countries.isEmpty { asked.append(("country", countries.joined(separator: ",").lowercased())) }
        if let years = findings.years { asked += [("year_min", "\(years.lowerBound)"), ("year_max", "\(years.upperBound)")] }
        if let longest = findings.longest, type == HomePlan.films { asked += [("runtime_min", "41"), ("runtime_max", "\(longest)")] }
        let common: [(name: String, value: String)] = [("sort", "imdbvotes"), ("sort_order", "desc")], range = question.isHighest ? ("score_min", "70") : ("score_max", "50")
        var ways = [asked + common + [range], asked + common]
        if let order = rater.catalogueOrder { ways.append(asked + [("sort", order), ("sort_order", question.isHighest ? "desc" : "asc")]) }
        let path = "catalog/" + (type == HomePlan.films ? "movie" : "show")
        for (place, way) in ways.enumerated() {
            let answer = try await base.page(path, way).answer
            for title in ListedTitle.read(answer)?.titles ?? [] where title.type == type {
                var one = known[title.id] ?? Known(fact: Fact(id: title.id, type: type, name: title.name, year: title.year, countries: countries, genres: findings.genres))
                one.ratings.merge(title.ratings) { _, new in new }
                one.votes.merge(title.votes) { _, new in new }
                if place < 2 { one.isWellKnown = true }
                known[title.id] = one
            }
        }
    }

    /// The best known of someone's titles, with what the site says about each.
    private func rated(_ titles: [Known], _ rater: Rater) async -> [Known] {
        let missing = titles.filter { score($0, rater) == nil }.sorted { ($0.fact.fame, $1.fact.id) > ($1.fact.fame, $0.fact.id) }.prefix(24)
        guard base.hasKey, !missing.isEmpty else { return titles }
        let found = await withTaskGroup(of: (String, [Rater: Double]).self) { group in
            for title in missing { group.addTask { [ratings] in (title.fact.id, await ratings(title.fact.poster)) } }
            return await group.reduce(into: [String: [Rater: Double]]()) { $0[$1.0] = $1.1 }
        }
        return titles.map { title in
            var title = title
            title.ratings.merge(found[title.fact.id] ?? [:]) { old, _ in old }
            return title
        }
    }

    // MARK: Which of them

    private func fits(_ title: Known, _ findings: Findings) -> Bool {
        let fact = title.fact, listed = title.listed
        guard findings.genres.allSatisfy({ fact.genres.contains($0) || listed?.genres.contains($0) == true }) else { return false }
        if let years = findings.years { guard let year = fact.year ?? listed?.year, years.contains(year) else { return false } }
        if !findings.countries.isEmpty { guard !Set(FactTable.codes(findings.countries)).isDisjoint(with: fact.countries) else { return false } }
        if let longest = findings.longest, fact.type == HomePlan.films { guard let minutes = fact.minutes ?? listed?.minutes, 41...longest ~= minutes else { return false } }
        if findings.prize { guard fact.oscars > 0 || fact.emmys > 0 || listed?.hasWon("Oscar") == true || listed?.hasWon("Emmy") == true else { return false } }
        let story = listed ?? AlikeTitle(id: fact.id, type: fact.type, name: fact.name, release: fact.year.map { String($0) }, genres: fact.genres)
        guard findings.themes.allSatisfy({ story.speaks(of: $0) }) else { return false }
        return findings.topics.allSatisfy { topic in topic.takes(story, known: topic.collections.reduce(into: []) { $0.formUnion(table.collections[$1] ?? []) }) }
    }

    private func isOut(_ title: Known, _ day: String) -> Bool {
        if let first = title.day { return first <= day }
        return title.fact.year.map { $0 <= Int(day.prefix(4)) ?? $0 } ?? true
    }

    private func score(_ title: Known, _ rater: Rater) -> Double? {
        title.ratings[rater] ?? (rater == .metacritic ? title.fact.metacritic.map(Double.init) : rater == .tomatoes ? title.fact.tomatoes.map(Double.init) : nil)
    }

    private func sorted(_ titles: [Known], _ question: Question, _ rater: Rater?) -> [Known] {
        func ordered(_ titles: [Known], _ number: (Known) -> Double?) -> [Known] {
            titles.compactMap { title in number(title).map { (title: title, number: question.isHighest ? $0 : -$0) } }
                .sorted { ($0.number, $0.title.fact.fame, $1.title.fact.id) > ($1.number, $1.title.fact.fame, $0.title.fact.id) }.map(\.title)
        }
        switch question.order {
        case .rating:
            guard let rater else { return [] }
            // A handful of votes can put anything at the top.
            var least = question.findings.saysWhich || question.findings.years != nil || !question.findings.countries.isEmpty || question.name != nil ? Double(rater.votes) / 10 : Double(rater.votes)
            while true {
                let found = titles.filter { title in
                    guard score(title, rater) != nil else { return false }
                    return title.votes[rater].map { Double($0) >= least } ?? title.isWellKnown
                }
                if found.count >= Self.enough || least < 1 { return ordered(found.isEmpty ? titles : found) { score($0, rater) } }
                least /= 2
            }
        case .length:
            // Films of a minute from the beginning of cinema aren't what anyone means.
            return ordered(titles) { title in
                if title.fact.type == HomePlan.series { return title.fact.seasons.map(Double.init) }
                return (title.fact.minutes ?? title.listed?.minutes).flatMap { $0 >= 40 ? Double($0) : nil }
            }
        case .day:
            return ordered(titles) { title in title.day.flatMap { Double($0.filter(\.isNumber)) } ?? title.fact.year.map { Double($0 * 10_000) } }
        case .bestPicture: return ordered(titles) { title in title.fact.isBestPicture ? title.fact.year.map(Double.init) : nil }
        case .oscars: return ordered(titles) { $0.fact.oscars > 0 ? Double($0.fact.oscars) : nil }
        case .emmys: return ordered(titles) { $0.fact.emmys > 0 ? Double($0.fact.emmys) : nil }
        case .money: return ordered(titles) { $0.fact.money }
        case .fame: return ordered(titles) { title in title.listed.map { Double($0.trend ?? 0) + 1000 } ?? Double(title.fact.fame) }
        }
    }

    private func value(_ title: Known, _ order: Question.Order, _ rater: Rater?) -> String? {
        let fact = title.fact
        return switch order {
        case .rating: rater.flatMap { rater in score(title, rater).map(rater.text) }
        case .length: fact.type == HomePlan.series ? fact.seasons.map { tr("\(count: $0) seasons") } : (fact.minutes ?? title.listed?.minutes).map(HomeWords.length)
        case .day: title.day.map { String($0.prefix(4)) } ?? fact.year.map { String($0) }
        case .bestPicture: fact.year.map { String($0) }
        case .oscars: tr("\(count: fact.oscars) Oscars")
        case .emmys: tr("\(count: fact.emmys) Emmys")
        case .money: fact.money.map(Self.money)
        case .fame: nil
        }
    }

    /// "$2.9B", "$845M"
    static func money(_ dollars: Double) -> String { tr("$\(dollars.formatted(.number.notation(.compactName).precision(.fractionLength(0...1))))") }
}

extension MDBList {
    /// What each site gives one title. Only IMDb's own ids are sent.
    func ratings(of title: Poster) async -> [Rater: Double] {
        guard Wikidata.isTitle(title.id), let page = try? await page("imdb/\(title.type == HomePlan.films ? "movie" : "show")/\(title.id)"),
              let entry = try? JSONSerialization.jsonObject(with: page.answer) as? [String: Any] else { return [:] }
        return ListedTitle.ratings(entry).mapValues(\.value)
    }
}

extension Rater {
    /// So many people or critics have to have rated something before it can be the best of all.
    fileprivate var votes: Int {
        switch self {
        case .imdb: 25_000
        case .letterboxd: 10_000
        case .metacritic: 15
        case .tomatoes: 40
        case .audience, .trakt, .tmdb: 1000
        case .ebert: 1
        case .anime, .together: 20
        }
    }
}

extension PopularLists {
    /// The best of all times, as the add-on has them.
    static func best(_ type: String, _ genres: [String]) -> [Page] {
        (genres.isEmpty ? [""] : genres).flatMap { genre in (0..<5).map { Page(type: type, genre: genre, number: $0, list: "imdbRating") } }
    }
}
