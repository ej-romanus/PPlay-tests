import Foundation

/// Films or series alone.
enum HomeKind: String, CaseIterable, Identifiable {
    case films = "movie", series

    var id: Self { self }
    var name: String { self == .films ? "Films" : "Series" }
}

/// One title of "Continue watching".
struct HomeKept: Identifiable, Equatable {
    var title: KeptTitle
    var about: About?

    var id: String { title.id }

    /// Not for a viewer who doesn't want to know anything about it yet.
    private var video: About.Video? { PlaybackSettings.hidesSpoilers && episode != nil ? nil : about?.video.flatMap { $0.id == title.video ? $0 : nil } }

    /// The episode, if its own picture is to be shown.
    var still: WantedStill? { isDeciding ? nil : video.map { WantedStill($0, genres: about?.genres ?? []) } }

    /// The title's picture, or else the poster.
    var picture: URL? { isDeciding ? nil : about?.background ?? title.poster }

    /// Which picture it will be isn't known yet.
    var isDeciding: Bool { about?.state == .loading || about?.state == .waiting }

    private var episode: String? {
        AnimeCounts.shared.number(title: title.id, season: title.season, episode: title.episode) ?? title.episode.map { "E\($0)" }
    }

    /// They finished what was there, and more came out since. Which episode is next has to be looked up.
    private var hasOnlyNew: Bool { title.newEpisodes > 0 && title.progress == 0 }

    /// The core puts whoever is about to start the next episode a thousandth of a second into it.
    var hasStarted: Bool { title.progress > 0.0001 }

    private var minutesLeft: Int? { title.left.flatMap { $0 > 0 && $0 < 360_000 ? max(1, Int(($0 / 60).rounded())) : nil } }

    private var news: String? {
        title.newEpisodes > 0 ? title.newEpisodes == 1 ? "New episode" : "\(title.newEpisodes) new episodes" : nil
    }

    /// Under its name, such as "S1 E2, 29 min left".
    var detail: String? {
        if let news { return news }
        let parts = [episode, minutesLeft.map { "\(HomeWords.length($0)) left" }].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: ", ")
    }

    /// The same in full words, for VoiceOver.
    var spoken: String {
        let number = title.episode.map { number in (title.season.map { "season \($0) " } ?? "") + "episode \(number)" }
        let rest = news.map { [$0.lowercased()] } ?? [number, minutesLeft.map { "\(HomeWords.spokenLength($0)) left" }].compactMap { $0 }
        return ([title.name] + rest).joined(separator: ", ")
    }

    var playLabel: String {
        if hasOnlyNew { return "Play" }
        return [hasStarted ? "Continue" : "Play", episode].compactMap { $0 }.joined(separator: " ")
    }

    /// What plays.
    var next: TitleRef {
        var next = TitleRef(title)
        next.background = about?.background
        if hasOnlyNew { next.video = nil }
        return next
    }

    var film: FilmAbout {
        let parts = hasOnlyNew || episode == nil ? [] : [episode, video?.title].compactMap { $0 }.filter { !$0.isEmpty }
        return FilmAbout(title: title.name, detail: parts.isEmpty ? nil : parts.joined(separator: ", "), art: about?.background, poster: title.poster, logo: about?.logo)
    }
}

/// The title at the top of Home.
struct HomeFeatured: Equatable {
    var title: TitleRef
    var about: About?
    /// `nil` for one the viewer hasn't started.
    var kept: HomeKept?

    /// Whether there is a wide picture isn't known yet.
    private var isDeciding: Bool { about == nil || about?.state == .loading || about?.state == .waiting }
    var picture: URL? { title.background ?? (isDeciding ? nil : title.poster) }
    var story: String? { about?.description.flatMap(HomeWords.story) }
    var facts: [String] { about.map(HomeWords.facts) ?? [] }
    /// "8.4"
    var imdb: String? { Rating.imdb(about?.rating)?.value }
    var inLibrary: Bool { about?.inLibrary ?? (kept != nil) }
    var playLabel: String { kept?.playLabel ?? "Play" }

    var film: FilmAbout {
        guard let kept else { return FilmAbout(title: title.name, art: title.background, poster: title.poster, logo: about?.logo) }
        return HomeKept(title: kept.title, about: about).film
    }
}
