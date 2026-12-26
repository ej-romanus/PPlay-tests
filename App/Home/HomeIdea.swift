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
        return words.isEmpty || title.speaks(of: words)
    }
}

extension AlikeTitle {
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
    ///   - taste: the genres of that, the most frequent first.
    ///   - day: as "2026-12-26".
    static func ideas(only: String?, watching: [AlikeTitle], loved: [AlikeTitle] = [], taste: [String], day: String) -> [HomeIdea] {
        var dice = Dice(day)
        var others = Dice(day + "/loved")
        let watched = watching.map { HomeIdea(id: "like/\($0.id)", name: "Because you watched \($0.name)", way: .like($0)) }
        let current = Set(watching.map(\.id))
        let favourites = loved.filter { !current.contains($0.id) }.prefix(60).shuffled(using: &others).prefix(20)
            .map { HomeIdea(id: "loved/\($0.id)", name: "Because you loved \($0.name)", way: .like($0)) }
        // One of each in turn.
        var likes = (0..<max(watched.count, favourites.count)).flatMap { place in
            [watched, favourites].compactMap { $0.indices.contains(place) ? $0[place] : nil }
        }
        likes += (0..<40).map { HomeIdea(id: "seen/\($0)", name: "", pages: usual(only), way: .likeSeen($0)) }
        if let only { likes.removeAll { if case .like(let title) = $0.way { title.type != only } else { false } } }
        let people = (0..<60).map { HomeIdea(id: "person/\($0)", name: "", pages: usual(only), way: .person($0)) }

        var ideas = known(only: only, day: day)
        var rest = many(only: only, day: day).shuffled(using: &dice)
        // What the viewer likes comes about twice as early.
        let liked = Set(taste.prefix(5))
        if !liked.isEmpty {
            rest = rest.enumerated().sorted { one, other in
                func place(_ idea: (offset: Int, element: HomeIdea)) -> Int { liked.isDisjoint(with: idea.element.genres) ? idea.offset * 2 : idea.offset }
                return (place(one), one.offset) < (place(other), other.offset)
            }.map(\.element)
        }
        ideas += rest

        // One for the viewer comes second, and then every sixth. Someone's films come in between.
        var mixed: [HomeIdea] = [], like = likes.makeIterator(), person = people.makeIterator()
        for (place, idea) in ideas.enumerated() {
            mixed.append(idea)
            if place % 5 == 0, let next = like.next() { mixed.append(next) }
            if place > 12, place % 7 == 3, let next = person.next() { mixed.append(next) }
        }
        return mixed
    }

    /// After all of those: further and further down each genre's list. It ends where the lists do.
    static func further(_ round: Int, only: String?) -> [HomeIdea] {
        types(only).flatMap { type in
            genres(type).map { genre in
                HomeIdea(id: "more/\(type)/\(genre)/\(round)", name: "\(round == 0 ? "More" : "Even more") \(small(name(genre, type)))",
                         pages: [PopularLists.Page(type: type, genre: genre, number: 3 + round)], genres: [genre])
            }
        }
    }

    // MARK: Those that everyone knows

    private static func known(only: String?, day: String) -> [HomeIdea] {
        let year = Int(day.prefix(4)) ?? 2026, today = day.suffix(5)
        func idea(_ id: String, _ name: String, _ type: String?, _ genres: [String]? = nil, _ change: (inout HomeIdea) -> Void = { _ in }) -> HomeIdea? {
            if let type, let only, type != only { return nil }
            var idea = HomeIdea(id: id, name: name, pages: genres.map { pages(type ?? films, $0) } ?? usual(type ?? only), order: .trend)
            change(&idea)
            return idea
        }
        let season: HomeIdea? = switch today {
        case "11-20"..."12-31": idea("christmas", "Christmas films", films) { $0.words = ["christmas", "santa", "xmas", "grinch", "scrooge"] }
        case "10-10"..."10-31": idea("halloween", "For Halloween", films, ["Horror"])
        case "02-07"..."02-14": idea("valentine", "For Valentine’s Day", films, ["Romance"]) { $0.genres = ["Romance"] }
        default: nil
        }
        return [
            idea("trending", "Trending now", nil),
            season,
            idea("retro", "Retro TV", series) { $0.years = 1950...1999 },
            idea("hidden/movie", "Hidden gems", films, ["Drama", "Comedy", "Thriller", "Sci-Fi"]) {
                ($0.isHidden, $0.rating, $0.order) = (true, 7.1, .rating)
                $0.pages = fartherDown($0.pages)
            },
            idea("acclaimed/series", "Top rated series", series) { $0.rating = 8.6 },
            idea("oscar", "Oscar winners", films) { $0.prize = "Oscar" },
            idea("anime", "Anime", series, ["Animation"]) { ($0.genres, $0.countries) = (["Animation"], ["Japan"]) },
            idea("eighties", "80s and 90s films", films) { $0.years = 1980...1999 },
            idea("crime", "True crime", nil, ["Documentary", "Crime"]) {
                $0.pages = types(only).flatMap { pages($0, ["Documentary"]) }
                $0.genres = ["Documentary", "Crime"]
            },
            idea("new/series", "New series this year", series) { $0.years = year...year },
            idea("short", "Films under 90 minutes", films) { $0.longest = 90 },
            idea("emmy", "Emmy winners", series) { $0.prize = "Emmy" },
            idea("romcom", "Romantic comedies", films, ["Romance"]) { $0.genres = ["Romance", "Comedy"] },
            idea("british", "British series", series) { $0.countries = ["United Kingdom"] },
            idea("new/movie", "New films this year", films) { $0.years = year...year },
            idea("korean", "Korean series", series, ["Drama", "Romance", "Thriller", "Reality-TV", "Fantasy"]) { $0.countries = ["South Korea"] },
            idea("acclaimed/movie", "Top rated films", films) { $0.rating = 8.2 },
            idea("hidden/series", "Series you may have missed", series, ["Drama", "Comedy", "Crime", "Sci-Fi"]) {
                ($0.isHidden, $0.rating, $0.order) = (true, 7.7, .rating)
                $0.pages = fartherDown($0.pages)
            },
            idea("family", "For the whole family", films, ["Family", "Animation"]) { ($0.genres, $0.rating) = (["Family"], 7) },
            idea("classics", "Classics", films) { $0.years = 1920...1969 },
        ].compactMap { $0 }
    }

    // MARK: The many

    private static let pairs: [String: [(genres: [String], name: String)]] = [
        films: [
            (["Action", "Comedy"], "Action comedies"), (["Crime", "Thriller"], "Crime thrillers"), (["Horror", "Sci-Fi"], "Sci-fi horror"),
            (["Horror", "Comedy"], "Horror comedies"), (["Crime", "Comedy"], "Crime comedies"), (["Sci-Fi", "Action"], "Sci-fi action"),
            (["Fantasy", "Adventure"], "Fantasy adventures"), (["Mystery", "Thriller"], "Mysteries that keep you guessing"),
            (["Biography", "Sport"], "True sports stories"), (["War", "Drama"], "War dramas"), (["Romance", "Drama"], "Romantic dramas"),
            (["History", "Drama"], "Historical dramas"), (["Animation", "Family"], "Animated family films"),
            (["Animation", "Comedy"], "Animated comedies"), (["Documentary", "History"], "Documentaries about history"),
            (["Sport", "Documentary"], "Sports documentaries"), (["Action", "Thriller"], "Action thrillers"), (["Sport", "Comedy"], "Sports comedies"),
            (["Horror", "Mystery"], "Horror mysteries"), (["Fantasy", "Romance"], "Fantasy romances"), (["Biography", "Crime"], "Real-life criminals"),
            (["Sci-Fi", "Comedy"], "Sci-fi comedies"), (["War", "History"], "War stories from history"), (["Comedy", "Drama"], "Bittersweet comedies"),
            (["Western", "Action"], "Action-packed westerns"), (["Fantasy", "Horror"], "Dark fantasy"),
            (["Sci-Fi", "Thriller"], "Sci-fi thrillers"), (["Family", "Adventure"], "Family adventures"), (["Biography", "Drama"], "Based on real lives"),
        ],
        series: [
            (["Crime", "Drama"], "Crime dramas"), (["Comedy", "Drama"], "Comedy dramas"), (["Sci-Fi", "Drama"], "Sci-fi dramas"),
            (["Crime", "Mystery"], "Detectives and mysteries"), (["Animation", "Comedy"], "Animated comedies"), (["Animation", "Action"], "Animated action"),
            (["Fantasy", "Drama"], "Fantasy dramas"), (["History", "Drama"], "Historical dramas"), (["Horror", "Drama"], "Horror dramas"),
            (["Crime", "Comedy"], "Crime comedies"), (["Documentary", "History"], "History documentaries"), (["Romance", "Comedy"], "Romantic comedy series"),
            (["Romance", "Drama"], "Romantic series"), (["Action", "Crime"], "Action-packed crime series"), (["Sport", "Documentary"], "Sports documentary series"),
            (["Mystery", "Thriller"], "Mysteries that keep you guessing"), (["Fantasy", "Adventure"], "Fantasy adventure series"),
            (["Animation", "Family"], "Cartoons for the family"), (["Animation", "Fantasy"], "Animated fantasy"), (["War", "Drama"], "Series about war"),
        ],
    ]

    private static let themes: [(films: String, series: String, words: [String])] = [
        ("Heists and robberies", "Series about heists", ["heist", "robber", "robbery", "robberies", "rob a", "thief", "thieves", "burglar"]),
        ("Spies and secret agents", "Spy series", ["spy", "spies", "cia", "mi6", "secret agent", "espionage", "undercover", "intelligence agent"]),
        ("Lost in space", "Series set in space", ["outer space", "space", "astronaut", "spaceship", "galaxy", "galaxies", "distant planet"]),
        ("Vampires, zombies and werewolves", "Vampire, zombie and werewolf series", ["vampire", "zombie", "werewolf", "werewolves", "undead"]),
        ("Detectives on the case", "Detective series", ["detective", "sleuth", "investigator"]), ("Serial killers", "Series about serial killers", ["serial killer", "murderer", "killer"]),
        ("Lawyers and courtrooms", "Courtroom series", ["lawyer", "attorney", "courtroom", "on trial"]),
        ("Time travel", "Time travel series", ["time travel", "back in time", "time loop", "through time", "timeline", "time machine", "travels to the past"]),
        ("Hospitals and doctors", "Medical series", ["hospital", "doctor", "surgeon", "medical", "nurse"]),
        ("School and college", "School and college series", ["high school", "school", "college", "student", "teacher"]),
        ("Superheroes", "Superhero series", ["superhero", "superpower", "avenger", "batman", "spider-man", "superman", "x-men", "mutant"]),
        ("Robots and artificial minds", "Series about robots and AI", ["robot", "android", "cyborg", "artificial intelligence"]),
        ("Mobsters", "Mobster series", ["mob", "mafia", "gangster", "cartel", "mob boss", "drug lord", "crime family"]),
        ("Kings, queens and thrones", "Series about kings and queens", ["throne", "kingdom", "royal family", "princess", "prince", "queen", "monarch"]),
        ("The end of the world", "End-of-the-world series", ["apocalypse", "apocalyptic", "extinction", "pandemic", "end of the world", "survivor"]),
        ("Magic and witches", "Series full of magic", ["magic", "magical", "witch", "witches", "wizard", "sorcerer"]),
        ("Animals", "Animal series", ["dog", "cat", "horse", "bear", "wolf", "wolves", "lion", "penguin", "animal"]),
        ("Revenge", "Revenge series", ["revenge", "vengeance", "avenge"]), ("Haunted houses and ghosts", "Ghost series", ["haunted", "ghost", "supernatural", "demon", "demonic"]),
        ("Music and musicians", "Music series", ["music", "singer", "rock band", "concert", "musician", "songwriter"]),
        ("In New York", "Series set in New York", ["new york", "manhattan", "brooklyn"]), ("At sea", "Series set at sea", ["ship", "ocean", "pirate", "at sea", "submarine"]),
        ("Police and patrols", "Police series", ["police", "cop", "sheriff", "fbi", "police officer"]),
        ("Fighters and assassins", "Series about fighters and assassins", ["assassin", "hitman", "mercenary", "warrior", "samurai"]),
        ("Soldiers", "Military series", ["soldier", "army", "world war", "battalion", "platoon"]),
        ("On the road", "Road trip series", ["road trip", "cross-country", "journey across", "travel across"]),
        ("Weddings", "Wedding series", ["wedding", "bride", "groom", "honeymoon"]), ("In the kitchen", "Series for food lovers", ["chef", "restaurant", "cooking", "baker", "kitchen"]),
    ]

    private static let places: [(word: String, countries: [String])] = [
        ("British", ["United Kingdom"]), ("French", ["France"]), ("Japanese", ["Japan"]), ("Korean", ["South Korea"]), ("Spanish", ["Spain"]),
        ("German", ["Germany"]), ("Italian", ["Italy"]), ("Canadian", ["Canada"]), ("Australian", ["Australia"]), ("Indian", ["India"]),
        ("Nordic", ["Denmark", "Sweden", "Norway", "Finland", "Iceland"]), ("Chinese", ["China", "Hong Kong", "Taiwan"]), ("Irish", ["Ireland"]),
        ("Mexican", ["Mexico"]), ("Dutch", ["Netherlands"]), ("Turkish", ["Turkey", "Türkiye"]), ("Brazilian", ["Brazil"]), ("Polish", ["Poland"]),
    ]

    private static let times: [(name: String, years: ClosedRange<Int>)] = [
        ("from the 70s", 1970...1979), ("from the 80s", 1980...1989), ("from the 90s", 1990...1999),
        ("from the 2000s", 2000...2009), ("from the 2010s", 2010...2019),
    ]

    private static func many(only: String?, day: String) -> [HomeIdea] {
        types(only).flatMap { type in
            var ideas: [HomeIdea] = []
            for genre in genres(type) {
                let name = name(genre, type), id = "\(type)/\(genre)", all = pages(type, [genre], 3), isForWatching = !["Talk-Show", "Game-Show"].contains(genre)
                ideas.append(HomeIdea(id: id, name: name, pages: pages(type, [genre]), genres: [genre]))
                ideas.append(HomeIdea(id: id + "/trend", name: "\(name) everyone is watching", pages: pages(type, [genre]), genres: [genre], order: .trend))
                guard isForWatching else { continue }
                ideas.append(HomeIdea(id: id + "/rated", name: "Highly rated \(small(name))", pages: all, genres: [genre], rating: type == films ? 7.8 : 8.3))
                ideas.append(HomeIdea(id: id + "/hidden", name: "\(name) you may have missed", pages: fartherDown(pages(type, [genre])), genres: [genre],
                                      rating: type == films ? 7 : 7.6, isHidden: true, order: .rating))
                ideas.append(HomeIdea(id: id + "/won", name: "Award-winning \(small(name))", pages: all, genres: [genre], prize: type == films ? "Oscar" : "Emmy"))
                if type == films { ideas.append(HomeIdea(id: id + "/short", name: "\(name) under 95 minutes", pages: all, genres: [genre], longest: 95)) }
                ideas.append(HomeIdea(id: id + "/classic", name: "Classic \(small(name))", pages: all, genres: [genre], years: 1900...1969))
                ideas += times.map { HomeIdea(id: id + "/\($0.years.lowerBound)", name: "\(name) \($0.name)", pages: all, genres: [genre], years: $0.years) }
                ideas += places.map { HomeIdea(id: id + "/\($0.word)", name: "\($0.word) \(small(name))", pages: all, genres: [genre], countries: $0.countries) }
            }
            ideas += (pairs[type] ?? []).map { pair in
                HomeIdea(id: "\(type)/\(pair.genres.joined(separator: "+"))", name: pair.name, pages: pages(type, pair.genres, 2), genres: pair.genres)
            }
            ideas += themes.map { theme in
                HomeIdea(id: "\(type)/theme/\(theme.films)", name: type == films ? theme.films : theme.series, pages: usual(type), words: theme.words, order: .trend)
            }
            ideas += places.map { place in
                HomeIdea(id: "\(type)/place/\(place.word)", name: "\(place.word) \(type == films ? "films" : "series")", pages: usual(type),
                         countries: place.countries, order: .trend)
            }
            return ideas
        }
    }

    // MARK: Lists and names

    private static func types(_ only: String?) -> [String] { only.map { [$0] } ?? [films, series] }

    private static func genres(_ type: String) -> [String] { AlikeGenres.listed.sorted() + (type == series ? AlikeGenres.listedForSeries.sorted() : []) }

    private static func pages(_ type: String, _ genres: [String], _ count: Int = 1, from first: Int = 0) -> [PopularLists.Page] {
        genres.flatMap { genre in (first..<first + count).map { PopularLists.Page(type: type, genre: genre, number: $0) } }
    }

    /// The first pages have what everyone knows.
    private static func fartherDown(_ pages: [PopularLists.Page]) -> [PopularLists.Page] {
        pages.flatMap { page in (2...4).map { PopularLists.Page(type: page.type, genre: page.genre, number: $0) } }
    }

    /// A few genres that have most of everything between them, so that the first rows don't ask for all of the lists.
    private static func usual(_ only: String?) -> [PopularLists.Page] {
        types(only).flatMap { type in
            pages(type, type == films ? ["Action", "Comedy", "Drama", "Horror", "Animation", "Romance", "Sci-Fi", "Family"]
                : ["Drama", "Comedy", "Crime", "Animation", "Mystery", "Sci-Fi", "Action"])
        }
    }

    /// "Comedies", or "Comedy series".
    static func name(_ genre: String, _ type: String) -> String {
        if type == films {
            return switch genre {
            case "Animation": "Animated films"
            case "Biography": "Biographies"
            case "Comedy": "Comedies"
            case "Documentary": "Documentaries"
            case "Drama": "Dramas"
            case "History": "Historical films"
            case "Mystery": "Mysteries"
            case "Romance": "Romantic films"
            case "Sci-Fi": "Sci-fi films"
            case "Sport": "Sports films"
            case "Thriller": "Thrillers"
            case "Western": "Westerns"
            default: "\(genre) films"
            }
        }
        return switch genre {
        case "Animation": "Animated series"
        case "Biography": "Biographical series"
        case "History": "Historical series"
        case "Romance": "Romantic series"
        case "Sci-Fi": "Sci-fi series"
        case "Sport": "Sports series"
        case "Reality-TV": "Reality TV"
        case "Talk-Show": "Talk shows"
        case "Game-Show": "Game shows"
        default: "\(genre) series"
        }
    }

    /// Inside a sentence.
    private static func small(_ name: String) -> String { name == "Reality TV" ? "reality TV" : name.lowercased() }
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
