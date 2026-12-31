import Foundation

enum SkipKind: String, CaseIterable {
    case opening, recap, credits, preview

    /// As the timeline says it.
    var name: String {
        switch self {
        case .opening: tr("Opening")
        case .recap: tr("Recap")
        case .credits: tr("Credits")
        case .preview: tr("Preview")
        }
    }

    /// "Skip opening"
    var skip: String {
        switch self {
        case .opening: tr("Skip opening")
        case .recap: tr("Skip recap")
        case .credits: tr("Skip credits")
        case .preview: tr("Skip preview")
        }
    }

    /// "Go back to the opening"
    var goBack: String {
        switch self {
        case .opening: tr("Back to the opening")
        case .recap: tr("Back to the recap")
        case .credits: tr("Back to the credits")
        case .preview: tr("Back to the preview")
        }
    }

    /// Where in an episode it belongs.
    var isLate: Bool { self == .credits || self == .preview }
}

/// A part of a film that a viewer may not want to see, in seconds.
struct SkipPart: Equatable {
    var kind: SkipKind
    var start, end: TimeInterval
    /// Which list it is from. Chapters have none.
    var source = ""
    /// How far to believe that list: 1 is fully.
    var weight = 1.0
    /// Sure enough to skip without being asked. Otherwise there is only the button.
    var isSure = false
    /// Two lists say so, or the film's own chapters. Then even the rest of an episode can be left out for it.
    var isAgreed = false
    /// The opening or ending has something of the story in it.
    var isMixed = false

    var length: TimeInterval { end - start }

    func overlaps(_ other: SkipPart) -> Bool { start < other.end && other.start < end }
}

/// How the lists of skip times know a film or episode. Only this and the length ever goes to them.
struct VideoNumber: Hashable {
    enum Site: String { case imdb, tmdb, kitsu, mal, anilist, anidb }

    var site: Site
    /// With "tt" in front for IMDb.
    var number: String
    var season: Int?
    var episode: Int?
    var isSeries: Bool
    /// How many episodes the seasons before this one have, and the number of this season's first. For lists that count on
    /// from season to season.
    var before: Int?
    var first: Int?

    /// `nil` for a title that only its add-on knows.
    init?(title: TitleRef, video: String?, episodes: [Episode] = []) {
        // An add-on can have ids of its own for its titles, and IMDb's for the episodes.
        let known = [video, title.id].lazy.compactMap { $0 }.compactMap(Self.read).sorted { $0.site == .imdb && $1.site != .imdb }.first
        guard let known else { return nil }
        (site, number, isSeries) = (known.site, known.number, title.isSeries)
        let episode = episodes.first { $0.id == video }
        season = episode?.season ?? known.season
        self.episode = episode?.episode ?? known.episode
        if let season, season > 0 {
            before = episodes.filter { ($0.season ?? 0) > 0 && ($0.season ?? 0) < season }.count
            first = episodes.lazy.filter { $0.season == season }.compactMap(\.episode).min()
        }
    }

    /// "tt0903747:1:2", "tmdb:1396:1:2" and "kitsu:7442:5".
    private static func read(_ id: String) -> (site: Site, number: String, season: Int?, episode: Int?)? {
        var parts = id.split(separator: ":").map(String.init)
        guard let first = parts.first else { return nil }
        if first.hasPrefix("tt"), first.count > 2, first.dropFirst(2).allSatisfy(\.isNumber) {
            return (.imdb, first, parts.count == 3 ? Int(parts[1]) : nil, parts.count == 3 ? Int(parts[2]) : nil)
        }
        parts.removeFirst()
        guard let site = Site(rawValue: first), site != .imdb, let number = parts.first, Int(number) != nil else { return nil }
        if site == .tmdb { return (site, number, parts.count == 3 ? Int(parts[1]) : nil, parts.count == 3 ? Int(parts[2]) : nil) }
        // Every season is a title of its own there.
        return (site, number, nil, parts.count >= 2 ? parts.last.flatMap(Int.init) : nil)
    }

    var isAnime: Bool { site != .imdb && site != .tmdb }
}
