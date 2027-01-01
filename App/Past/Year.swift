import Foundation

/// What someone watched in one year, as far as the device knows it.
///
/// Stremio only keeps when a title was last watched, and how long in all since it was begun. So a title belongs to the year of its last time,
/// and nothing here says how many hours a year had. Films in the diary from Letterboxd count with the day that is written there.
struct Year: Equatable {
    struct Title: Codable, Equatable, Identifiable {
        var title: TitleRef
        /// "2026-12-23"
        var day: String
        /// In all, since it was begun.
        var seconds: TimeInterval = 0
        /// Up to 5, in halves, from Letterboxd.
        var rating: Double?
        /// PPlay doesn't know that it was watched in this year.
        var isFromDiary = false

        /// What Letterboxd said of it comes from there each time.
        private enum CodingKeys: String, CodingKey { case title, day, seconds }

        var id: String { "\(title.type)/\(title.id)" }
        var month: Int { Int(day.dropFirst(5).prefix(2)) ?? 0 }
    }

    /// One of the pictures that the year is told in.
    enum Page: Hashable { case start, numbers, month, most, ends, stars, wall }

    var number: Int
    /// The last ones first.
    private(set) var titles: [Title]

    /// With fewer there is nothing to tell.
    static let fewest = 5

    /// What the account dates in this year, the last ones first.
    static func titles(of past: WatchedPast, year: Int, calendar: Calendar = .viewers) -> [Title] {
        past.titles.compactMap { entry in
            guard ["movie", "series"].contains(entry.title.type), let last = entry.last else { return nil }
            let parts = calendar.dateComponents([.year, .month, .day], from: last)
            guard parts.year == year, let month = parts.month, let day = parts.day else { return nil }
            return Title(title: TitleRef(entry.title), day: Self.day(year, month, day), seconds: entry.seconds)
        }
    }

    /// `nil` for a year with too little in it.
    /// - Parameter kept: what was known of the year before some of it was gone on with in the next one.
    static func of(past: WatchedPast, diary: LetterboxdDiary, year: Int, kept: [Title] = [], calendar: Calendar = .viewers) -> Year? {
        let all = KeptYear(number: year, titles: kept).with(Self.titles(of: past, year: year, calendar: calendar)).titles
        let byHand = PastWords.byHand(all.filter { !$0.title.isSeries }.map { ($0.title.id, $0.seconds, $0.day) })
        var titles = all.filter { $0.title.isSeries || !byHand.contains($0.title.id) }
        // Films with the same name can't be told apart, because the library doesn't know their years.
        var places: [String: Int] = [:], known: [String: TitleRef] = [:]
        for (place, title) in titles.enumerated() where !title.title.isSeries && places[FilmName.plain(title.title.name)] == nil {
            places[FilmName.plain(title.title.name)] = place
        }
        for film in past.titles.filter({ $0.title.type == "movie" }).map({ TitleRef($0.title) }) + all.map(\.title).filter({ !$0.isSeries }) {
            let name = FilmName.plain(film.name)
            if known[name] == nil { known[name] = film }
        }
        for film in diary.films {
            guard let day = film.watchedOn, day.count == 10, day.hasPrefix("\(year)-"), 1...12 ~= Int(day.dropFirst(5).prefix(2)) ?? 0 else { continue }
            let name = FilmName.plain(film.name)
            if let place = places[name] {
                titles[place].rating = titles[place].rating ?? film.rating
            } else {
                let title = known[name] ?? TitleRef(type: "movie", id: "letterboxd/\(film.id)", name: film.name)
                // Only one of the diary's films can be it.
                known[name] = nil
                titles.append(Title(title: title, day: day, rating: film.rating, isFromDiary: true))
            }
        }
        guard titles.count >= fewest else { return nil }
        // On the same day they stay in their order.
        let sorted = titles.enumerated().sorted { ($0.element.day, $1.offset) > ($1.element.day, $0.offset) }
        return Year(number: year, titles: sorted.map(\.element))
    }

    /// The year to look back on: from the first of December until the end of January.
    static func toShow(on date: Date, calendar: Calendar = .viewers) -> Int? {
        let now = MonthOfYear(date, calendar)
        return now.month == 12 ? now.year : now.month == 1 ? now.year - 1 : nil
    }

    private static func day(_ year: Int, _ month: Int, _ day: Int) -> String { String(format: "%04d-%02d-%02d", year, month, day) }

    // MARK: What there is to tell

    var films: Int { titles.count(where: { !$0.title.isSeries }) }
    var series: Int { titles.count(where: \.title.isSeries) }
    var hasDiary: Bool { titles.contains(where: \.isFromDiary) }

    /// The month with the most, or the later one of two. `nil` when no month has three.
    var fullest: (month: Int, titles: [Title])? {
        let months = Dictionary(grouping: titles, by: \.month)
        guard let most = months.max(by: { ($0.value.count, $0.key) < ($1.value.count, $1.key) }), most.value.count >= 3 else { return nil }
        return (most.key, most.value)
    }

    /// The three that took most of the time. Less isn't a list.
    var most: [Title] {
        let found = titles.filter { $0.seconds >= 60 }.enumerated().sorted { ($0.element.seconds, $1.offset) > ($1.element.seconds, $0.offset) }.prefix(3)
        return found.count == 3 ? found.map(\.element) : []
    }

    /// The first film and the last title. A series that went on for months only has its last day here, so it can't be the first.
    var ends: (first: Title, last: Title)? {
        guard let first = titles.last(where: { !$0.title.isSeries }), let last = titles.first, first.id != last.id, first.day != last.day else { return nil }
        return (first, last)
    }

    /// The film with the most stars, and the last one of several.
    var starred: Title? {
        guard let most = titles.compactMap(\.rating).max(), most > 0 else { return nil }
        return titles.first { $0.rating == most }
    }

    var pages: [Page] {
        [.start, .numbers, fullest == nil ? nil : .month, most.isEmpty ? nil : .most, ends == nil ? nil : .ends, starred == nil ? nil : .stars, .wall].compactMap { $0 }
    }

    /// The title that gives a page its colour.
    func first(on page: Page) -> Title? {
        switch page {
        case .start, .wall: titles.first
        // Another one than on the page before.
        case .numbers: titles.dropFirst().first
        case .month: fullest?.titles.first
        case .most: most.first
        case .ends: ends?.first
        case .stars: starred
        }
    }
}

/// How many posters stand beside each other so that all of them fit, and how large they are.
struct YearWall: Equatable {
    var columns: Int
    var poster: CGSize

    static let gap = 6.0
    /// More would be too small to see, and take their time to load.
    static let most = 60

    init(count: Int, in room: CGSize) {
        let gap = Self.gap, count = max(1, count)
        var columns = 3, width = 0.0
        while true {
            let rows = Double((count + columns - 1) / columns)
            width = ((room.width - gap * Double(columns - 1)) / Double(columns)).rounded(.down)
            // As high as the rows are, or else no wider than the height lets them be.
            if columns >= count || rows * width * 1.5 + (rows - 1) * gap <= room.height || width < 24 {
                width = min(width, ((room.height - (rows - 1) * gap) / rows / 1.5).rounded(.down))
                break
            }
            columns += 1
        }
        self.columns = columns
        poster = CGSize(width: max(1, width), height: (max(1, width) * 1.5).rounded(.down))
    }
}
