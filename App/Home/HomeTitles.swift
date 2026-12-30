import Foundation

/// Films or series alone.
enum HomeKind: String, CaseIterable, Identifiable {
    case films = "movie", series

    var id: Self { self }
    var name: String { self == .films ? tr("Films") : tr("Series") }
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

    /// "29 min left"
    var left: String? { minutesLeft.map { tr("\(HomeWords.length($0)) left") } }
    /// "29 minutes left", for VoiceOver.
    var spokenLeft: String? { minutesLeft.map { tr("\(HomeWords.spokenLength($0)) left") } }

    private var news: String? {
        title.newEpisodes > 0 ? tr("\(count: title.newEpisodes) new episodes") : nil
    }

    /// Under its name, such as "S1 E2, 29 min left".
    var detail: String? {
        if let news { return news }
        let parts = [episode, left].compactMap { $0 }
        return parts.first.map { ([$0] + parts.dropFirst().map(\.afterComma)).joined(separator: ", ") }
    }

    private var spokenEpisode: String? {
        title.episode.map { number in title.season.map { tr("season \($0) episode \(number)") } ?? tr("episode \(number)") }
    }

    /// The same in full words, for VoiceOver.
    var spoken: String {
        let rest = news.map { [$0.inSentence] } ?? [spokenEpisode, spokenLeft?.afterComma].compactMap { $0 }
        return ([title.name] + rest).joined(separator: ", ")
    }

    var playLabel: String {
        if hasOnlyNew { return tr("Play") }
        return [hasStarted ? tr("Continue") : tr("Play"), episode].compactMap { $0 }.joined(separator: " ")
    }

    /// "Continue season 1 episode 2", for VoiceOver.
    var spokenPlay: String {
        hasOnlyNew ? playLabel : [hasStarted ? tr("Continue") : tr("Play"), spokenEpisode].compactMap { $0 }.joined(separator: " ")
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
    var isDeciding: Bool { about == nil || about?.state == .loading || about?.state == .waiting }
    var story: String? { about?.description.flatMap(HomeWords.story) }
    var facts: [String] { about.map(HomeWords.facts) ?? [] }
    /// "8.4"
    var imdb: String? { Rating.imdb(about?.rating)?.value }
    var inLibrary: Bool { about?.inLibrary ?? (kept != nil) }
    var playLabel: String { kept?.playLabel ?? tr("Play") }
    var spokenPlay: String { kept?.spokenPlay ?? tr("Play") }

    var film: FilmAbout {
        guard let kept else { return FilmAbout(title: title.name, art: title.background, poster: title.poster, logo: about?.logo) }
        return HomeKept(title: kept.title, about: about).film
    }
}
