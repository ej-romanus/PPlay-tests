import Foundation

/// A row that Home can fill by itself: which lists it looks in, and what it takes from them.
struct HomeIdea: Identifiable, Equatable, Sendable {
    enum Way: Equatable, Sendable {
        /// What fits all of the rules below.
        case fitting
        /// What is most like a title.
        case like(AlikeTitle)
        /// The same, for one of those that the viewer has seen. Which one is only known once the lists are there.
        case likeSeen(Int)
        /// Films with someone who is in many of them, or who made many.
        case person(Int)
        /// The best for the viewer of all that there is.
        case picks
        /// What most people in the viewer's country watch this week.
        case chart
        /// What belongs together because it feels alike.
        case mood(Mood)
    }

    enum Order: Sendable { case usual, trend, rating }

    var id: String
    /// Empty where it is only known later.
    var name: String
    var pages: [PopularLists.Page] = []
    var way = Way.fitting
    /// All of them.
    var genres: [String] = []
    var years: ClosedRange<Int>?
    /// One of them.
    var countries: [String] = []
    /// One that it won, such as "Oscar".
    var prize: String?
    /// One of them in the name or the story.
    var words: [String] = []
    /// And one of each of these.
    var alsoWords: [[String]] = []
    var longest: Int?
    var rating: Double?
    /// Good, but not so good that everyone knows it, few people watch it now, and it hasn't won much.
    var isHidden = false
    var order = Order.usual

    func takes(_ title: AlikeTitle, usualTrend: Int) -> Bool {
        if !genres.allSatisfy(title.genres.contains) { return false }
        if let years { guard let year = title.year, years.contains(year) else { return false } }
        if !countries.isEmpty { guard let country = title.country, countries.contains(country) else { return false } }
        if let prize, !title.hasWon(prize) { return false }
        if let longest { guard let minutes = title.minutes, minutes > 40, minutes <= longest else { return false } }
        if let rating, (title.rating ?? 0) < rating { return false }
        if isHidden { guard let trend = title.trend, trend <= usualTrend, title.wins < 40, let rating, (title.rating ?? 0) < rating + 0.9 else { return false } }
        return (words.isEmpty || title.speaks(of: words)) && alsoWords.allSatisfy(title.speaks)
    }

    /// Those of these titles that it takes, in its order.
    /// - Parameter day: as "2026-12-26". What isn't out by then can't be watched.
    func fitting(_ titles: [AlikeTitle], day: String) -> [AlikeTitle] {
        let out = titles.filter { AlikeOrder.isOut($0, day) }, trends = out.compactMap(\.trend).sorted()
        let usual = trends.isEmpty ? 0 : trends[trends.count / 2], fitting = out.filter { takes($0, usualTrend: usual) }
        return switch order {
        case .usual: fitting
        case .trend: Self.sorted(fitting) { Double($0.trend ?? 0) }
        case .rating: Self.sorted(fitting) { $0.rating ?? 0 }
        }
    }

    /// The highest first. Those that are even stay in their order.
    private static func sorted(_ titles: [AlikeTitle], by value: (AlikeTitle) -> Double) -> [AlikeTitle] {
        titles.map { ($0, value($0)) }.enumerated().sorted { ($1.element.1, $0.offset) < ($0.element.1, $1.offset) }.map(\.element.0)
    }
}

extension HomeIdea {
    static func watched(_ title: AlikeTitle) -> HomeIdea { HomeIdea(id: "like/\(title.id)", name: tr("Because you watched \(title.name)"), way: .like(title)) }
    static func loved(_ title: AlikeTitle) -> HomeIdea { HomeIdea(id: lovedID(title.id), name: tr("Because you loved \(title.name)"), way: .like(title)) }
    static func liked(_ title: AlikeTitle) -> HomeIdea { HomeIdea(id: "liked/\(title.id)", name: tr("Because you liked \(title.name)"), way: .like(title)) }
    static func mood(_ mood: Mood) -> HomeIdea { HomeIdea(id: "mood/\(mood.key)", name: mood.name, way: .mood(mood)) }
    static func lovedID(_ id: String) -> String { "loved/\(id)" }
}

extension AlikeTitle {
    /// A title as this row would have them.
    init(idea: HomeIdea) {
        self.init(id: "", type: idea.pages.first?.type ?? HomePlan.films, name: "", release: idea.years.map { String(($0.lowerBound + $0.upperBound) / 2) },
                  genres: idea.genres, country: idea.countries.first)
    }

    /// "Won 6 Oscars. 177 wins", but not "Nominated for 1 Oscar".
    func hasWon(_ prize: String) -> Bool {
        guard let awards, awards.hasPrefix("Won "), let sentence = awards.split(separator: ".").first else { return false }
        return sentence.contains(prize)
    }

    /// Of all prizes together.
    var wins: Int {
        guard let awards, let found = awards.firstMatch(of: #/(\d+) wins?/#) else { return 0 }
        return Int(found.1) ?? 0
    }

    /// Also with an "s" at the end. Of a long word its beginning is enough, and more than one word has to be there as it is.
    func speaks(of words: [String]) -> Bool {
        let text = (name + " " + (about ?? "")).lowercased()
        return text.split { !$0.isLetter }.contains { said in words.contains { said == $0 || said.count == $0.count + 1 && said.last == "s" && said.hasPrefix($0) || $0.count > 5 && said.hasPrefix($0) } }
            || words.contains { $0.contains(" ") && text.contains($0) }
    }
}

/// Which rows Home makes, in order: a few that everyone knows first, and then hundreds, in another order every day.
enum HomePlan {
    static let films = "movie", series = "series"

    /// - Parameters:
    ///   - only: one of the two types, or `nil` for both.
    ///   - watching: what the viewer is in the middle of.
    ///   - loved: what they said was good. Some of it gets rows, and others of it on another day.
    ///   - liked: what was good enough for one thumb. It takes turns with the others.
    ///   - finished: what they have watched to its end lately.
    ///   - taste: decides which rows come early.
    ///   - day: as "2026-12-26".
    ///   - seed: another one gives the rows of the same day in another order.
    static func ideas(only: String?, watching: [AlikeTitle], loved: [AlikeTitle] = [], liked: [AlikeTitle] = [], finished: WatchedPast.Lately = .init(), taste: TasteOrder,
                      day: String, seed: String? = nil) -> [HomeIdea] {
        let seed = seed ?? day
        var dice = Dice(seed)
        var others = Dice(seed + "/loved")
        let watched = watching.map(HomeIdea.watched)
        let current = Set(watching.map(\.id))
        // A film can be in both: in PPlay and on Letterboxd.
        var had = current
        let all = (loved.map(HomeIdea.loved) + liked.map(HomeIdea.liked)).filter { if case .like(let title) = $0.way { had.insert(title.id).inserted } else { false } }
        let favourites = Array(all.prefix(60).shuffled(using: &others).prefix(20))
        // One of each in turn.
        var likes = (0..<max(watched.count, favourites.count)).flatMap { place in
            [watched, favourites].compactMap { $0.indices.contains(place) ? $0[place] : nil }
        }
        // "And now?" is what someone asks right after the end.
        let ended = finished.titles.filter { !had.contains($0.id) }, first = ended.first?.id == finished.justNow ? 1 : 0
        likes = ended.prefix(first).map(HomeIdea.watched) + likes + ended.dropFirst(first).map(HomeIdea.watched)
        likes += (0..<40).map { HomeIdea(id: "seen/\($0)", name: "", pages: usual(only), way: .likeSeen($0)) }
        if let only { likes.removeAll { if case .like(let title) = $0.way { title.type != only } else { false } } }
        let people = (0..<60).map { HomeIdea(id: "person/\($0)", name: "", pages: usual(only), way: .person($0)) }

        // What the viewer likes comes earlier, and chance has as much to say, so that every day has other rows. What goes against their
        // taste waits behind everything else.
        func early(_ ideas: [HomeIdea], more: (HomeIdea) -> Double = { _ in 0 }, _ place: (HomeIdea) -> TastePlace?) -> [HomeIdea] {
            let scored = ideas.shuffled(using: &dice).map { idea in
                let fit = taste.isKnown ? place(idea).map(taste.fit) ?? 0 : 0
                return (idea: idea, isAgainst: fit < 0, score: fit + more(idea) + Double.random(in: 0..<0.35, using: &dice))
            }
            return scored.sorted { $0.isAgainst == $1.isAgainst ? $0.score > $1.score : $1.isAgainst }.map(\.idea)
        }
        let hasMoods = !taste.table.titles.isEmpty
        var moods = !hasMoods ? [] : early(Mood.all.map(HomeIdea.mood)) { idea in
            if case .mood(let mood) = idea.way { taste.table.middle(of: mood.key) } else { nil }
        }
        var known = known(only: only, day: day), rest = many(only: only, day: day, hasMoods: hasMoods)
        if taste.isKnown {
            let ids = Set(known.map(\.id))
            rest = early(known + rest, more: { ids.contains($0.id) ? 0.12 : 0 }) { taste.table.entry(AlikeTitle(idea: $0)).place }
            known = []
        } else {
            // Of someone new nothing is known, so it starts with what most people like.
            rest = early(rest) { _ in nil }
            moods = moods.filter { broad.contains($0.id) } + moods.filter { !broad.contains($0.id) }
        }
        // The best for the viewer, what everyone talks about, and then a mood in every second place as long as there are any.
        var ideas = [HomeIdea(id: "picks", name: "", pages: usual(only), way: .picks), trending(only)], mood = moods.makeIterator()
        if let season = season(only: only, day: day, hasMoods: hasMoods) { ideas.append(season) }
        for idea in known + rest {
            if let next = mood.next() { ideas.append(next) }
            ideas.append(idea)
        }

        // One for the viewer comes third, and then every sixth. Someone's films come in between.
        var mixed: [HomeIdea] = [], like = likes.makeIterator(), person = people.makeIterator()
        for (place, idea) in ideas.enumerated() {
            mixed.append(idea)
            if place % 5 == 1, let next = like.next() { mixed.append(next) }
            if place > 12, place % 7 == 3, let next = person.next() { mixed.append(next) }
        }
        return mixed
    }

    /// After all of those: further and further down each genre's list. It ends where the lists do.
    static func further(_ round: Int, only: String?) -> [HomeIdea] {
        types(only).flatMap { type in
            genres(type).map { genre in
                HomeIdea(id: "more/\(type)/\(genre)/\(round)", name: round == 0 ? tr("More \(small(name(genre, type)))") : tr("Even more \(small(name(genre, type)))"),
                         pages: [PopularLists.Page(type: type, genre: genre, number: 3 + round)], genres: [genre])
            }
        }
    }

    // MARK: Those that everyone knows

    /// The moods that most people like.
    private static let broad: Set = Set(["twists", "crimecapers", "familyfilms", "warmcomedy", "space", "prestigecop", "romcoms", "superheroes", "mysterybox",
                                         "fantasyepic", "inspiring", "actionfast"].map { "mood/" + $0 })

    /// One that everyone knows, from a few genres or from all of them.
    private static func idea(_ id: String, _ name: String, _ type: String?, _ genres: [String]? = nil, only: String?, _ change: (inout HomeIdea) -> Void = { _ in }) -> HomeIdea? {
        if let type, let only, type != only { return nil }
        var idea = HomeIdea(id: id, name: name, pages: genres.map { pages(type ?? films, $0) } ?? usual(type ?? only), order: .trend)
        change(&idea)
        return idea
    }

    private static func trending(_ only: String?) -> HomeIdea { HomeIdea(id: "trending", name: tr("Trending now"), pages: usual(only), way: .chart, order: .trend) }

    private static func season(only: String?, day: String, hasMoods: Bool) -> HomeIdea? {
        switch day.suffix(5) {
        case "11-20"..."12-26":
            hasMoods ? .mood(.christmas) : idea("christmas", tr("Christmas films"), films, only: only) { $0.words = ["christmas", "santa", "xmas", "grinch", "scrooge"] }
        case "10-10"..."10-31": idea("halloween", tr("For Halloween"), films, ["Horror"], only: only)
        case "02-07"..."02-14": idea("valentine", tr("For Valentine’s Day"), films, ["Romance"], only: only) { $0.genres = ["Romance"] }
        default: nil
        }
    }

    private static func known(only: String?, day: String) -> [HomeIdea] {
        let year = Int(day.prefix(4)) ?? 2026
        func idea(_ id: String, _ name: String, _ type: String?, _ genres: [String]? = nil, _ change: (inout HomeIdea) -> Void = { _ in }) -> HomeIdea? {
            Self.idea(id, name, type, genres, only: only, change)
        }
        return [
            // The lists of popular series hardly have any. With this order those of the table come too.
            idea("retro", tr("Retro TV"), series) { ($0.years, $0.order) = (1950...1994, .usual) },
            idea("hidden/movie", tr("Hidden gems"), films, ["Drama", "Comedy", "Thriller", "Sci-Fi"]) {
                ($0.isHidden, $0.rating, $0.order) = (true, 7.1, .rating)
                $0.pages = fartherDown($0.pages)
            },
            idea("acclaimed/series", tr("Top rated series"), series) { $0.rating = 8.6 },
            idea("oscar", tr("Oscar winners"), films) { $0.prize = "Oscar" },
            idea("anime", tr("Anime"), series, ["Animation"]) { ($0.genres, $0.countries) = (["Animation"], ["Japan"]) },
            idea("eighties", tr("80s and 90s films"), films) { $0.years = 1980...1999 },
            idea("crime", tr("True crime"), nil, ["Documentary", "Crime"]) {
                $0.pages = types(only).flatMap { pages($0, ["Documentary"]) }
                $0.genres = ["Documentary", "Crime"]
            },
            idea("new/series", tr("New series this year"), series) { $0.years = year...year },
            idea("short", tr("Films under 90 minutes"), films) { $0.longest = 90 },
            idea("emmy", tr("Emmy winners"), series) { $0.prize = "Emmy" },
            idea("romcom", tr("Romantic comedies"), films, ["Romance"]) { $0.genres = ["Romance", "Comedy"] },
            idea("british", tr("British series"), series) { $0.countries = ["United Kingdom"] },
            idea("new/movie", tr("New films this year"), films) { $0.years = year...year },
            idea("korean", tr("Korean series"), series, ["Drama", "Romance", "Thriller", "Reality-TV", "Fantasy"]) { $0.countries = ["South Korea"] },
            idea("acclaimed/movie", tr("Top rated films"), films) { $0.rating = 8.2 },
            idea("hidden/series", tr("Series you may have missed"), series, ["Drama", "Comedy", "Crime", "Sci-Fi"]) {
                ($0.isHidden, $0.rating, $0.order) = (true, 7.7, .rating)
                $0.pages = fartherDown($0.pages)
            },
            idea("family", tr("For the whole family"), films, ["Family", "Animation"]) { ($0.genres, $0.rating) = (["Family"], 7) },
            idea("classics", tr("Classics"), films) { $0.years = 1920...1969 },
        ].compactMap { $0 }
    }

    // MARK: The many

    private static let pairs: [String: [(genres: [String], name: String)]] = [
        films: [
            (["Action", "Comedy"], tr("Action comedies")), (["Crime", "Thriller"], tr("Crime thrillers")), (["Horror", "Sci-Fi"], tr("Sci-fi horror")),
            (["Horror", "Comedy"], tr("Horror comedies")), (["Crime", "Comedy"], tr("Crime comedies")), (["Sci-Fi", "Action"], tr("Sci-fi action")),
            (["Fantasy", "Adventure"], tr("Fantasy adventures")), (["Mystery", "Thriller"], tr("Mysteries that keep you guessing")),
            (["Biography", "Sport"], tr("True sports stories")), (["War", "Drama"], tr("War dramas")), (["Romance", "Drama"], tr("Romantic dramas")),
            (["History", "Drama"], tr("Historical dramas")), (["Animation", "Family"], tr("Animated family films")),
            (["Animation", "Comedy"], tr("Animated comedies")), (["Documentary", "History"], tr("Documentaries about history")),
            (["Sport", "Documentary"], tr("Sports documentaries")), (["Action", "Thriller"], tr("Action thrillers")), (["Sport", "Comedy"], tr("Sports comedies")),
            (["Horror", "Mystery"], tr("Horror mysteries")), (["Fantasy", "Romance"], tr("Fantasy romances")), (["Biography", "Crime"], tr("Real-life criminals")),
            (["Sci-Fi", "Comedy"], tr("Sci-fi comedies")), (["War", "History"], tr("War stories from history")), (["Comedy", "Drama"], tr("Bittersweet comedies")),
            (["Western", "Action"], tr("Action-packed westerns")), (["Fantasy", "Horror"], tr("Dark fantasy")),
            (["Sci-Fi", "Thriller"], tr("Sci-fi thrillers")), (["Family", "Adventure"], tr("Family adventures")), (["Biography", "Drama"], tr("Based on real lives")),
        ],
        series: [
            (["Crime", "Drama"], tr("Crime dramas")), (["Comedy", "Drama"], tr("Comedy dramas")), (["Sci-Fi", "Drama"], tr("Sci-fi dramas")),
            (["Crime", "Mystery"], tr("Detectives and mysteries")), (["Animation", "Comedy"], tr("Animated comedies")), (["Animation", "Action"], tr("Animated action")),
            (["Fantasy", "Drama"], tr("Fantasy dramas")), (["History", "Drama"], tr("Historical dramas")), (["Horror", "Drama"], tr("Horror dramas")),
            (["Crime", "Comedy"], tr("Crime comedies")), (["Documentary", "History"], tr("History documentaries")), (["Romance", "Comedy"], tr("Romantic comedy series")),
            (["Romance", "Drama"], tr("Romantic series")), (["Action", "Crime"], tr("Action-packed crime series")), (["Sport", "Documentary"], tr("Sports documentary series")),
            (["Mystery", "Thriller"], tr("Mysteries that keep you guessing")), (["Fantasy", "Adventure"], tr("Fantasy adventure series")),
            (["Animation", "Family"], tr("Cartoons for the family")), (["Animation", "Fantasy"], tr("Animated fantasy")), (["War", "Drama"], tr("Series about war")),
        ],
    ]

    static let themes: [(id: String, films: String, series: String, words: [String])] = [
        ("Heists and robberies", tr("Heists and robberies"), tr("Series about heists"), ["heist", "robber", "robbery", "robberies", "rob a", "thief", "thieves", "burglar"]),
        ("Spies and secret agents", tr("Spies and secret agents"), tr("Spy series"), ["spy", "spies", "cia", "mi6", "secret agent", "espionage", "undercover", "intelligence agent"]),
        ("Lost in space", tr("Lost in space"), tr("Series set in space"), ["outer space", "space", "astronaut", "spaceship", "galaxy", "galaxies", "distant planet"]),
        ("Vampires, zombies and werewolves", tr("Vampires, zombies and werewolves"), tr("Vampire, zombie and werewolf series"), ["vampire", "zombie", "werewolf", "werewolves", "undead"]),
        ("Detectives on the case", tr("Detectives on the case"), tr("Detective series"), ["detective", "sleuth", "investigator"]), ("Serial killers", tr("Serial killers"), tr("Series about serial killers"), ["serial killer", "murderer", "killer"]),
        ("Lawyers and courtrooms", tr("Lawyers and courtrooms"), tr("Courtroom series"), ["lawyer", "attorney", "courtroom", "on trial"]),
        ("Time travel", tr("Time travel"), tr("Time travel series"), ["time travel", "back in time", "time loop", "through time", "timeline", "time machine", "travels to the past"]),
        ("Hospitals and doctors", tr("Hospitals and doctors"), tr("Medical series"), ["hospital", "doctor", "surgeon", "medical", "nurse"]),
        ("School and college", tr("School and college"), tr("School and college series"), ["high school", "school", "college", "student", "teacher"]),
        ("Superheroes", tr("Superheroes"), tr("Superhero series"), ["superhero", "superpower", "avenger", "batman", "spider-man", "superman", "x-men", "mutant"]),
        ("Robots and artificial minds", tr("Robots and artificial minds"), tr("Series about robots and AI"), ["robot", "android", "cyborg", "artificial intelligence"]),
        ("Mobsters", tr("Mobsters"), tr("Mobster series"), ["mob", "mafia", "gangster", "cartel", "mob boss", "drug lord", "crime family"]),
        ("Kings, queens and thrones", tr("Kings, queens and thrones"), tr("Series about kings and queens"), ["throne", "kingdom", "royal family", "princess", "prince", "queen", "monarch"]),
        ("The end of the world", tr("The end of the world"), tr("End-of-the-world series"), ["apocalypse", "apocalyptic", "extinction", "pandemic", "end of the world", "survivor"]),
        ("Magic and witches", tr("Magic and witches"), tr("Series full of magic"), ["magic", "magical", "witch", "witches", "wizard", "sorcerer"]),
        ("Animals", tr("Animals"), tr("Animal series"), ["dog", "cat", "horse", "bear", "wolf", "wolves", "lion", "penguin", "animal"]),
        ("Revenge", tr("Revenge"), tr("Revenge series"), ["revenge", "vengeance", "avenge"]), ("Haunted houses and ghosts", tr("Haunted houses and ghosts"), tr("Ghost series"), ["haunted", "ghost", "supernatural", "demon", "demonic"]),
        ("Music and musicians", tr("Music and musicians"), tr("Music series"), ["music", "singer", "rock band", "concert", "musician", "songwriter"]),
        ("In New York", tr("In New York"), tr("Series set in New York"), ["new york", "manhattan", "brooklyn"]), ("At sea", tr("At sea"), tr("Series set at sea"), ["ship", "ocean", "pirate", "at sea", "submarine"]),
        ("Police and patrols", tr("Police and patrols"), tr("Police series"), ["police", "cop", "sheriff", "fbi", "police officer"]),
        ("Fighters and assassins", tr("Fighters and assassins"), tr("Series about fighters and assassins"), ["assassin", "hitman", "mercenary", "warrior", "samurai"]),
        ("Soldiers", tr("Soldiers"), tr("Military series"), ["soldier", "army", "world war", "battalion", "platoon"]),
        ("On the road", tr("On the road"), tr("Road trip series"), ["road trip", "cross-country", "journey across", "travel across"]),
        ("Weddings", tr("Weddings"), tr("Wedding series"), ["wedding", "bride", "groom", "honeymoon"]), ("In the kitchen", tr("In the kitchen"), tr("Series for food lovers"), ["chef", "restaurant", "cooking", "baker", "kitchen"]),
    ]

    /// The themes that no mood is about.
    private static let wordsAlone: Set = ["Animals", "Revenge", "In New York", "At sea", "Police and patrols", "Weddings"]

    static let places: [(word: String, countries: [String])] = [
        ("British", ["United Kingdom"]), ("French", ["France"]), ("Japanese", ["Japan"]), ("Korean", ["South Korea"]), ("Spanish", ["Spain"]),
        ("German", ["Germany"]), ("Italian", ["Italy"]), ("Canadian", ["Canada"]), ("Australian", ["Australia"]), ("Indian", ["India"]),
        ("Nordic", ["Denmark", "Sweden", "Norway", "Finland", "Iceland"]), ("Chinese", ["China", "Hong Kong", "Taiwan"]), ("Irish", ["Ireland"]),
        ("Mexican", ["Mexico"]), ("Dutch", ["Netherlands"]), ("Turkish", ["Turkey", "Türkiye"]), ("Brazilian", ["Brazil"]), ("Polish", ["Poland"]),
    ]

    private static let times: [ClosedRange<Int>] = [
        1970...1979, 1980...1989, 1990...1999,
        2000...2009, 2010...2019,
    ]

        /// In whole sentences, because in most languages the words stand in another order or change with each other.
    private static func name(_ name: String, from years: ClosedRange<Int>) -> String {
        switch years.lowerBound {
        case 1970: tr("\(name) from the 70s")
        case 1980: tr("\(name) from the 80s")
        case 1990: tr("\(name) from the 90s")
        case 2000: tr("\(name) from the 2000s")
        default: tr("\(name) from the 2010s")
        }
    }

    private static func name(_ name: String, from place: String) -> String {
        let name = small(name)
        return switch place {
        case "British": tr("British \(name)")
        case "French": tr("French \(name)")
        case "Japanese": tr("Japanese \(name)")
        case "Korean": tr("Korean \(name)")
        case "Spanish": tr("Spanish \(name)")
        case "German": tr("German \(name)")
        case "Italian": tr("Italian \(name)")
        case "Canadian": tr("Canadian \(name)")
        case "Australian": tr("Australian \(name)")
        case "Indian": tr("Indian \(name)")
        case "Nordic": tr("Nordic \(name)")
        case "Chinese": tr("Chinese \(name)")
        case "Irish": tr("Irish \(name)")
        case "Mexican": tr("Mexican \(name)")
        case "Dutch": tr("Dutch \(name)")
        case "Turkish": tr("Turkish \(name)")
        case "Brazilian": tr("Brazilian \(name)")
        case "Polish": tr("Polish \(name)")
        default: "\(place) \(name)"
        }
    }

    /// - Parameter hasMoods: then what they are about has no row by a few words of the stories too.
    private static func many(only: String?, day: String, hasMoods: Bool) -> [HomeIdea] {
        types(only).flatMap { type in
            var ideas: [HomeIdea] = []
            for genre in genres(type) {
                let name = name(genre, type), id = "\(type)/\(genre)", all = pages(type, [genre], 3), isForWatching = !["Talk-Show", "Game-Show"].contains(genre)
                ideas.append(HomeIdea(id: id, name: name, pages: pages(type, [genre]), genres: [genre]))
                ideas.append(HomeIdea(id: id + "/trend", name: tr("\(name) everyone is watching"), pages: pages(type, [genre]), genres: [genre], order: .trend))
                guard isForWatching else { continue }
                ideas.append(HomeIdea(id: id + "/rated", name: tr("Highly rated \(small(name))"), pages: all, genres: [genre], rating: type == films ? 7.8 : 8.3))
                ideas.append(HomeIdea(id: id + "/hidden", name: tr("\(name) you may have missed"), pages: fartherDown(pages(type, [genre])), genres: [genre],
                                      rating: type == films ? 7 : 7.6, isHidden: true, order: .rating))
                ideas.append(HomeIdea(id: id + "/won", name: tr("Award-winning \(small(name))"), pages: all, genres: [genre], prize: type == films ? "Oscar" : "Emmy"))
                if type == films { ideas.append(HomeIdea(id: id + "/short", name: tr("\(name) under 95 minutes"), pages: all, genres: [genre], longest: 95)) }
                ideas.append(HomeIdea(id: id + "/classic", name: tr("Classic \(small(name))"), pages: all, genres: [genre], years: 1900...1969))
                ideas += times.map { HomeIdea(id: id + "/\($0.lowerBound)", name: self.name(name, from: $0), pages: all, genres: [genre], years: $0) }
                ideas += places.map { HomeIdea(id: id + "/\($0.word)", name: self.name(name, from: $0.word), pages: all, genres: [genre], countries: $0.countries) }
            }
            ideas += (pairs[type] ?? []).map { pair in
                HomeIdea(id: "\(type)/\(pair.genres.joined(separator: "+"))", name: pair.name, pages: pages(type, pair.genres, 2), genres: pair.genres)
            }
            ideas += themes.filter { !hasMoods || wordsAlone.contains($0.id) }.map { theme in
                HomeIdea(id: "\(type)/theme/\(theme.id)", name: type == films ? theme.films : theme.series, pages: usual(type), words: theme.words, order: .trend)
            }
            ideas += places.map { place in
                HomeIdea(id: "\(type)/place/\(place.word)", name: self.name(type == films ? tr("Films") : tr("Series"), from: place.word), pages: usual(type),
                         countries: place.countries, order: .trend)
            }
            return ideas
        }
    }

    // MARK: Lists and names

    private static func types(_ only: String?) -> [String] { only.map { [$0] } ?? [films, series] }

    private static func genres(_ type: String) -> [String] { AlikeGenres.listed.sorted() + (type == series ? AlikeGenres.listedForSeries.sorted() : []) }

    static func pages(_ type: String, _ genres: [String], _ count: Int = 1, from first: Int = 0) -> [PopularLists.Page] {
        genres.flatMap { genre in (first..<first + count).map { PopularLists.Page(type: type, genre: genre, number: $0) } }
    }

    /// The first pages have what everyone knows.
    static func fartherDown(_ pages: [PopularLists.Page]) -> [PopularLists.Page] {
        pages.flatMap { page in (2...4).map { PopularLists.Page(type: page.type, genre: page.genre, number: $0) } }
    }

    /// A few genres that have most of everything between them, so that the first rows don't ask for all of the lists.
    static func usual(_ only: String?) -> [PopularLists.Page] {
        types(only).flatMap { type in
            pages(type, type == films ? ["Action", "Comedy", "Drama", "Horror", "Animation", "Romance", "Sci-Fi", "Family"]
                : ["Drama", "Comedy", "Crime", "Animation", "Mystery", "Sci-Fi", "Action"])
        }
    }

    /// "Comedies", or "Comedy series".
    static func name(_ genre: String, _ type: String) -> String {
        if type == films {
            return switch genre {
            case "Animation": tr("Animated films")
            case "Biography": tr("Biographies")
            case "Comedy": tr("Comedies")
            case "Documentary": tr("Documentaries")
            case "Drama": tr("Dramas")
            case "History": tr("Historical films")
            case "Mystery": tr("Mysteries")
            case "Romance": tr("Romantic films")
            case "Sci-Fi": tr("Sci-fi films")
            case "Sport": tr("Sports films")
            case "Thriller": tr("Thrillers")
            case "Western": tr("Westerns")
            default: tr("\(tr(known: genre)) films")
            }
        }
        return switch genre {
        case "Animation": tr("Animated series")
        case "Biography": tr("Biographical series")
        case "History": tr("Historical series")
        case "Romance": tr("Romantic series")
        case "Sci-Fi": tr("Sci-fi series")
        case "Sport": tr("Sports series")
        case "Reality-TV": tr("Reality TV")
        case "Talk-Show": tr("Talk shows")
        case "Game-Show": tr("Game shows")
        default: tr("\(tr(known: genre)) series")
        }
    }

    /// Inside a sentence.
    private static func small(_ name: String) -> String { name == "Reality TV" ? "reality TV" : name.inSentence }
}

/// Throws the same on the same day, so that Home doesn't change each time it opens.
struct Dice: RandomNumberGenerator {
    private var state: UInt64 = 0xcbf2_9ce4_8422_2325

    init(_ seed: String) { for byte in seed.utf8 { state = (state ^ UInt64(byte)) &* 0x100_0000_01b3 } }

    mutating func next() -> UInt64 {
        state &+= 0x9e37_79b9_7f4a_7c15
        var mixed = state
        mixed = (mixed ^ (mixed >> 30)) &* 0xbf58_476d_1ce4_e5b9
        mixed = (mixed ^ (mixed >> 27)) &* 0x94d0_49bb_1331_11eb
        return mixed ^ (mixed >> 31)
    }
}
