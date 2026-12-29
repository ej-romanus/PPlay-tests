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
final class EpisodeStills: PictureFinder {
    static let shared = EpisodeStills(list: .shared)

    enum Way { case given, listed }

    typealias Search = PictureSearch<Way>

    private let list: TVmaze
    /// What was found since the app started, so that a list that scrolls doesn't search again.
    private var kept: [WantedStill: (search: Search, at: Date)] = [:]
    private let now: () -> Date

    init(list: TVmaze, now: @escaping () -> Date = { Date() }) { (self.list, self.now) = (list, now) }

    func search(for wanted: WantedStill) -> Search {
        // Where nothing was found, the connection can have been bad.
        if let (known, at) = kept[wanted], !known.isOver || now().timeIntervalSince(at) < 10 * 60 { return known }
        if wanted.isSecret { return Search(left: []) }
        guard let given = wanted.given else { return Search(left: [.listed]) }
        return wanted.isDoubtful ? Search(left: [.listed, .given]) : Search(address: given, left: [.listed])
    }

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

/// The picture of an episode, wherever there is one. When there is none, its title's stands in for it.
struct EpisodePicture: View {
    let wanted: WantedStill
    let title: TitleRef
    let size: CGSize
    let shape: Artwork.Shape
    /// The episode's number, where it is to be shown on a picture that isn't its own.
    var number: String?
    /// Off where the name stands beside it.
    var writesName = true

    var body: some View {
        SearchedPicture(finder: EpisodeStills.shared, wanted: wanted) { search, onMissing in
            if search.isOver {
                TitlePicture(title: title, kind: .wide, size: size, shape: shape, number: number, writesName: writesName)
            } else {
                Artwork(address: search.address, size: size, shape: shape, drawing: search.isAsking ? nil : Drawing(title, writesName: writesName, number: number),
                        hasMore: !search.left.isEmpty, onMissing: onMissing)
            }
        }
    }
}
