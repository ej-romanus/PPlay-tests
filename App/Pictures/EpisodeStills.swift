import SwiftUI

/// What is known of an episode whose picture is wanted.
struct WantedStill: Hashable, Sendable {
    /// The add-on's id, such as "tt12343534:2:1".
    var id: String
    var name: String
    var season: Int?
    var episode: Int?
    var released: Date?
    /// Where the add-on says its picture is.
    var given: URL?
    /// The series is drawn.
    var isDrawn = false

    /// Its name and picture are kept from the viewer, or the add-on knows nothing about it either.
    fileprivate var isSecret: Bool { name.isEmpty && given == nil }

    /// The usual add-on gives every episode an address, made from its own numbers. The server behind it counts as TMDB does,
    /// which has most anime in one long season. So past the first season there is often nothing there, or another episode.
    fileprivate var isDoubtful: Bool { isDrawn && (season ?? 0) > 1 && given?.host()?.hasSuffix("metahub.space") == true }
}

extension WantedStill {
    init(_ episode: Episode, genres: [String]) {
        self.init(id: episode.id, name: episode.title, season: episode.season, episode: episode.episode, released: episode.released,
                  given: episode.thumbnail, isDrawn: AnimeIndex.isDrawn(genres))
    }

    init(_ video: About.Video, genres: [String]) {
        self.init(id: video.id, name: video.title, season: video.season, episode: video.episode, given: video.thumbnail,
                  isDrawn: AnimeIndex.isDrawn(genres))
    }
}

/// Finds pictures of episodes: where the add-on says, and in TVmaze's open list where that leads nowhere.
@MainActor
final class EpisodeStills {
    static let shared = EpisodeStills(list: .shared)

    enum Way { case given, listed }

    /// How far the search for one picture is.
    struct Search: Equatable {
        /// The picture to show. `nil` while the next place is asked, and when there is none anywhere.
        var address: URL?
        /// The places that weren't tried yet.
        var left: [Way]

        var isOver: Bool { address == nil && left.isEmpty }
        var isAsking: Bool { address == nil && !left.isEmpty }
    }

    private let list: TVmaze
    /// What was found since the app started, so that a list that scrolls doesn't search again.
    private var kept: [WantedStill: (search: Search, at: Date)] = [:]
    private let now: () -> Date

    init(list: TVmaze, now: @escaping () -> Date = { Date() }) { (self.list, self.now) = (list, now) }

    /// Where the search is now, without asking anyone.
    func search(for wanted: WantedStill) -> Search {
        // Where nothing was found, the connection can have been bad.
        if let (known, at) = kept[wanted], !known.isOver || now().timeIntervalSince(at) < 10 * 60 { return known }
        if wanted.isSecret { return Search(left: []) }
        guard let given = wanted.given else { return Search(left: [.listed]) }
        return wanted.isDoubtful ? Search(left: [.listed, .given]) : Search(address: given, left: [.listed])
    }

    /// Goes on to the next place that has a picture. Call it when there is no address, or when nothing was there.
    func next(after search: Search, for wanted: WantedStill) async -> Search {
        var next = Search(left: search.left), isSure = true
        while next.address == nil, let way = next.left.first {
            next.left.removeFirst()
            switch way {
            case .given: next.address = wanted.given
            case .listed:
                if let answer = await list.picture(of: wanted) { next.address = answer.picture } else { isSure = false }
            }
        }
        // The list may answer the next time.
        if isSure, !Task.isCancelled { kept[wanted] = (next, now()) }
        return next
    }
}

/// The picture of an episode, wherever there is one. When there is none, the title's own picture stands in for it.
struct EpisodePicture: View {
    let wanted: WantedStill
    let backdrop: URL?
    let size: CGSize
    let shape: Artwork.Shape
    let name: String?
    var isNumber = false

    /// Another episode can take this one's place.
    @State private var found: (wanted: WantedStill, search: EpisodeStills.Search)?

    private struct Asking: Equatable {
        var wanted: WantedStill
        var isAsking: Bool
    }

    var body: some View {
        let search = found.flatMap { $0.wanted == wanted ? $0.search : nil } ?? EpisodeStills.shared.search(for: wanted)
        Artwork(address: search.isOver ? backdrop : search.address, size: size, shape: shape, name: search.isAsking ? nil : name, isNumber: isNumber,
                isStandIn: isNumber && search.isOver) {
            guard !search.isOver else { return }
            found = (wanted, EpisodeStills.Search(left: search.left))
            // Nowhere is left to ask, which is worth knowing the next time too.
            if search.left.isEmpty { Task { _ = await EpisodeStills.shared.next(after: EpisodeStills.Search(left: []), for: wanted) } }
        }
        .task(id: Asking(wanted: wanted, isAsking: search.isAsking)) {
            guard search.isAsking else { return }
            let next = await EpisodeStills.shared.next(after: search, for: wanted)
            if !Task.isCancelled { found = (wanted, next) }
        }
    }
}
