import SwiftUI

/// Finds pictures of films and series: where the add-on says, where Cinemeta keeps them, and in TVmaze's open list of series.
@MainActor
final class TitlePictures: PictureFinder {
    static let shared = TitlePictures(list: .shared)

    /// A poster, or a wide picture. A poster stands in for a wide one, but never the other way round.
    enum Kind { case poster, wide }

    /// What is known of a title whose picture is wanted.
    struct Wanted: Hashable, Sendable {
        var id: String
        var type: String
        var kind: Kind
        var poster: URL?
        var background: URL?
        /// More may become known of it in a moment. Until then only its own picture will do.
        var isDecided: Bool

        init(_ title: TitleRef, _ kind: Kind, isDecided: Bool = true) {
            (id, type, self.kind, poster, self.isDecided) = (title.id, title.type, kind, title.poster, isDecided)
            background = kind == .wide ? title.background : nil
        }
    }

    enum Way: Equatable {
        case at(URL)
        case listed
    }

    typealias Search = PictureSearch<Way>

    private let list: TVmaze
    /// What was found since the app started, so that a list that scrolls doesn't search again.
    private var kept: [Wanted: (search: Search, at: Date)] = [:]
    private let now: () -> Date

    init(list: TVmaze, now: @escaping () -> Date = { Date() }) { (self.list, self.now) = (list, now) }

    func search(for wanted: Wanted) -> Search {
        // Where nothing was found, the connection can have been bad.
        if let (known, at) = kept[wanted], !known.isOver || now().timeIntervalSince(at) < 10 * 60 { return known }
        var ways = Self.ways(to: wanted)
        guard case .at(let first) = ways.first else { return Search(left: ways) }
        ways.removeFirst()
        return Search(address: first, left: ways)
    }

    func next(after search: Search, for wanted: Wanted) async -> Search {
        var next = Search(left: search.left), isSure = true
        while next.address == nil, let way = next.left.first {
            next.left.removeFirst()
            switch way {
            case .at(let address): next.address = address
            case .listed: if let answer = await list.poster(of: wanted.id) { next.address = answer.picture } else { isSure = false }
            }
        }
        // The list may answer the next time.
        if isSure, !Task.isCancelled { kept[wanted] = (next, now()) }
        return next
    }

    /// The places to look in, the best ones first.
    static func ways(to wanted: Wanted) -> [Way] {
        guard wanted.isDecided else { return [wanted.kind == .wide ? wanted.background : wanted.poster].compactMap { $0.map(Way.at) } }
        var addresses = [wanted.poster, usual("poster", wanted.id, unlike: wanted.poster)]
        if wanted.kind == .wide { addresses = [wanted.background, usual("background", wanted.id, unlike: wanted.background)] + addresses }
        // It has no films.
        return addresses.compactMap { $0.map(Way.at) } + (wanted.type == "series" ? [.listed] : [])
    }

    /// Where Cinemeta, which every account has, keeps the pictures of whatever IMDb numbers.
    /// - Parameter given: what is known already. `nil` comes back if that is there too.
    nonisolated static func usual(_ kind: String, _ id: String, unlike given: URL? = nil) -> URL? {
        guard Wikidata.isTitle(id), given?.host()?.hasSuffix("metahub.space") != true else { return nil }
        return URL(string: "https://images.metahub.space/\(kind)/medium/\(id)/img")
    }
}

extension Title.Details {
    /// The title with the pictures that its own page has.
    func pictured(_ title: TitleRef) -> TitleRef {
        var title = title
        (title.name, title.poster, title.background) = (name, poster ?? title.poster, background ?? title.background)
        return title
    }
}

extension Showing {
    /// What plays, with the best picture there is of it. `nil` for a file that is no title.
    var pictured: TitleRef? {
        guard var title else { return nil }
        (title.poster, title.background) = (title.poster ?? about.poster, title.background ?? about.art)
        return details?.pictured(title) ?? title
    }
}

extension Download {
    /// The title with the picture that was up when it was downloaded, which can be of its episode.
    var pictured: TitleRef {
        var title = self.title
        (title.poster, title.background) = (title.poster ?? about.poster, about.art ?? title.background)
        return title
    }
}

/// The picture of a film or series, wherever there is one. When there is none, one is drawn.
struct TitlePicture: View {
    let title: TitleRef
    var kind = TitlePictures.Kind.poster
    let size: CGSize
    var shape = Artwork.Shape.poster
    var anchor = UnitPoint.center
    /// Shows its picture while this one isn't there yet.
    var before: PageOrigin?
    /// The number of an episode that has no picture of its own.
    var number: String?
    /// Off where the name stands over the picture or beside it.
    var writesName = true
    /// More may become known of the title in a moment.
    var isDecided = true
    var isUrgent = false
    /// Its own poster has another shape than posters have. One that was found elsewhere hasn't.
    var isFitted = false

    var body: some View {
        SearchedPicture(finder: TitlePictures.shared, wanted: TitlePictures.Wanted(title, kind, isDecided: isDecided)) { search, onMissing in
            // The list takes a while, so the drawn one doesn't wait for its answer.
            let isBetween = search.isAsking && search.left.first != .listed
            Artwork(address: search.address, size: size, shape: shape, anchor: anchor, before: before,
                    drawing: isBetween || !isDecided ? nil : Drawing(title, writesName: writesName, number: number), hasMore: !search.left.isEmpty,
                    number: number, isUrgent: isUrgent, wholeOver: isFitted && search.address == title.poster ? title.name : nil, onMissing: onMissing)
        }
    }
}
