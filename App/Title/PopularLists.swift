import Foundation

/// The lists of popular films and series that the usual add-on keeps for each genre. Anyone may ask those, and they only ever get
/// a genre. They stay on this device for two days, each genre in a file of its own, so that one more page doesn't write all of
/// them again.
actor PopularLists {
    struct Page: Hashable, Sendable {
        var type, genre: String
        /// From 0 on. Each has 50 titles.
        var number = 0
    }

    /// The lists of older versions know nothing of wide artwork, so they make way for new ones.
    static let folder: URL = {
        try? FileManager.default.removeItem(at: .appCaches.appending(path: "Popular", directoryHint: .isDirectory))
        return .appCaches.appending(path: "Popular titles", directoryHint: .isDirectory)
    }()
    static let shared = PopularLists(folder: folder, fetch: PublicList.live)
    private static let hour: TimeInterval = 60 * 60
    private static let titlesOnAPage = 50

    private let folder: URL
    private let fetch: PublicList.Fetch
    private let now: @Sendable () -> Date
    private var lists: [String: KeptAnswers<[AlikeTitle]>] = [:]

    init(folder: URL, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        (self.folder, self.fetch, self.now) = (folder, fetch, now)
    }

    /// Each title once, in the pages' order, with the genres of all lists it is in. `nil` when none of them answers.
    func titles(_ pages: [Page]) async -> [AlikeTitle]? {
        let answers = await withTaskGroup(of: (Int, [AlikeTitle]?).self) { group in
            for (place, page) in pages.enumerated() {
                guard let address = Self.address(page) else { continue }
                let list = list(page.type, page.genre)
                group.addTask { (place, await list.value("\(page.number)", at: address)) }
            }
            return await group.reduce(into: [Int: [AlikeTitle]]()) { $0[$1.0] = $1.1 }
        }
        guard !answers.isEmpty else { return nil }
        return AlikeTitle.once(pages.indices.flatMap { place in
            // Being in the list says it too, and one in five doesn't mention it.
            (answers[place] ?? []).map { title in
                var title = title
                title.genres = AlikeGenres.joined(title.genres, [pages[place].genre])
                return title
            }
        })
    }

    private func list(_ type: String, _ genre: String) -> KeptAnswers<[AlikeTitle]> {
        let name = "\(type)-\(genre)"
        if let list = lists[name] { return list }
        let list = KeptAnswers(file: folder.appending(path: "\(name).json"), limit: 12, fetch: fetch, now: now, read: { AlikeTitle.read($0) }) {
            $0.isEmpty ? Self.hour : 48 * Self.hour
        }
        lists[name] = list
        return list
    }

    private static func address(_ page: Page) -> URL? {
        let more = page.number > 0 ? "&skip=\(page.number * titlesOnAPage)" : ""
        return URL(string: "https://v3-cinemeta.strem.io/catalog/\(page.type)/top/genre=\(page.genre)\(more).json")
    }
}

extension AlikeTitle {
    /// Each title once, with the genres of all lists it is in.
    static func once(_ titles: [AlikeTitle]) -> [AlikeTitle] {
        var places: [String: Int] = [:], once: [AlikeTitle] = []
        for title in titles {
            if let place = places[title.id] {
                once[place].genres = AlikeGenres.joined(once[place].genres, title.genres)
            } else {
                places[title.id] = once.count
                once.append(title)
            }
        }
        return once
    }
}

extension AlikeGenres {
    static func joined(_ genres: [String], _ more: [String]) -> [String] { genres + more.filter { !genres.contains($0) } }
}
