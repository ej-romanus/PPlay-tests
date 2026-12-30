import Foundation

/// What Play starts on a title's page.
struct NextUp: Equatable {
    var id: String
    var episode: Episode?
    /// There is a place saved in it.
    var isContinued: Bool

    /// "S1 E2, Night Shift". `nil` for a film.
    var label: String? {
        episode?.covered().label
    }

    /// "S1 E2"
    var short: String? { episode?.number }
    /// "season 1 episode 2", for VoiceOver.
    var spoken: String? { episode.flatMap { episode in episode.season.flatMap { season in episode.episode.map { tr("season \(season) episode \($0)") } } } }

    /// Past this only the credits are left.
    private static let finished = 0.9

    /// `nil` for a film without videos. The core finds its sources without one.
    static func of(_ details: Title.Details) -> NextUp? {
        // A film that lists itself as its only video.
        if details.videos.count == 1, let film = details.videos.first, film.number == nil {
            return NextUp(id: film.id, isContinued: film.id == details.lastVideo && details.progress > 0 && details.progress < finished)
        }
        let last = details.videos.first { $0.id == details.lastVideo }
        // Without progress it is the one the core moved on to when the episode before it ended.
        // One with a place in it goes on, even if enough of it was seen to count as watched.
        if let last, details.progress < finished, details.progress > 0 || (!last.watched && !last.upcoming && last.season != 0) {
            return NextUp(id: last.id, episode: last, isContinued: details.progress > 0)
        }

        let inOrder = details.inOrder
        let isNext = { (episode: Episode) in !episode.watched && !episode.upcoming && episode.id != last?.id }
        let after = last.flatMap { last in last.season == 0 ? nil : inOrder.firstIndex { $0.id == last.id } }.map { inOrder[($0 + 1)...] }
        let next = after?.first(where: isNext) ?? inOrder.first(where: isNext) ?? inOrder.first { !$0.upcoming } ?? inOrder.first
        return next.map { NextUp(id: $0.id, episode: $0, isContinued: false) }
    }
}

extension Title.Details {
    /// The episodes as they follow each other. Specials only count when there is nothing else.
    fileprivate var inOrder: [Episode] {
        let usual = videos.filter { $0.season != 0 }
        return (usual.isEmpty ? videos : usual).enumerated()
            .sorted { ($0.element.place, $0.offset) < ($1.element.place, $1.offset) }.map(\.element)
    }

    /// The one that comes after another, watched or not. `nil` after the last one that is out, and after a special.
    func episode(after video: String) -> Episode? {
        let all = inOrder
        guard let at = all.firstIndex(where: { $0.id == video }), all.indices.contains(at + 1), !all[at + 1].upcoming else { return nil }
        // Without numbers nobody knows what follows what.
        return all[at].number == nil || all[at + 1].number == nil ? nil : all[at + 1]
    }
}

extension Title.Details {
    /// Nothing else is known to come after it, not even later.
    func isLast(_ video: String) -> Bool { inOrder.last.map { $0.id == video && $0.number != nil && $0.season != 0 } ?? false }

    /// The one to start with, if it is out. One without a date may only be announced.
    var opening: Episode? {
        guard let first = inOrder.first, first.number != nil, first.season != 0, !first.upcoming,
              let released = first.released, released.timeIntervalSinceNow < 0 else { return nil }
        return first
    }
}

extension Episode {
    /// "S1 E2", or "S2 E1 (25)" for anime.
    var number: String? { season.flatMap { season in episode.map { AnimeCounts.number(season, $0, overall: overall) } } }

    /// "S1 E2, Night Shift"
    var label: String { [number, title.isEmpty ? nil : title].compactMap { $0 }.joined(separator: ", ") }

    /// What happens in it, or `nil` where the add-on says nothing.
    var story: String? { overview.flatMap(HomeWords.story) }

    /// Without its name and picture, for a viewer who hasn't seen it and doesn't want to know.
    func covered(_ isCovered: Bool = PlaybackSettings.hidesSpoilers) -> Episode {
        guard isCovered, !watched, number != nil else { return self }
        var episode = self
        (episode.title, episode.thumbnail, episode.overview) = ("", nil, nil)
        return episode
    }

    /// Episodes without numbers keep the add-on's order, after the others.
    fileprivate var place: Int { (season ?? 99_999) * 100_000 + (episode ?? 99_999) }
}
