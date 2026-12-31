import Foundation

/// Finds public lists on MDBList by their names, with the viewer's own key.
struct ListFinder: Sendable {
    static let most = 24
    var base = MDBList.shared

    /// The ones that fit best first. Two questions at most.
    func lists(_ words: String) async throws -> [TitleList] {
        for question in ListWords.questions(words) {
            let answer = try await base.page("lists/search", [("query", question), ("limit", "50")])
            let found = TitleList.sorted(TitleList.read(answer.answer) ?? [], for: words)
            if !found.isEmpty { return Array(found.prefix(Self.most)) }
        }
        return []
    }

    /// What most people like there, one that keeps itself up to date and one that somebody looks after in turn.
    func popular(_ most: Int = 12) async -> [TitleList] {
        async let top = some("lists/top", most)
        async let curated = some("lists/curated", most)
        let (first, second) = await (top, curated)
        let mixed = (0..<most).flatMap { place in [first, second].compactMap { $0.indices.contains(place) ? $0[place] : nil } }
        return Array(TitleList.once(mixed).prefix(most))
    }

    /// What MDBList says about one whose address was all there was.
    func about(_ list: TitleList) async throws -> TitleList? { TitleList.readOne(try await base.page(list.path).answer) }

    private func some(_ path: String, _ most: Int) async -> [TitleList] {
        guard let page = try? await base.page(path, [("limit", "\(most)"), ("append_to_response", "poster")]) else { return [] }
        return TitleList.read(page.answer) ?? []
    }
}

/// A list that one of the viewer's own add-ons has. It opens in Discover.
struct AddonList: Identifiable, Equatable {
    /// Of its row, which is also the choice in Discover.
    var id: String
    var name: String
    var addon: String
    var posters: [URL]

    static let most = 6

    /// Those whose name has the words, alone or with the add-on's before it. Nobody is asked.
    static func fitting(_ words: String, in board: [BoardRow]) -> [AddonList] {
        let found = board.filter { $0.state != .failed && $0.state != .empty }.enumerated().compactMap { place, row -> (fit: Int, place: Int, row: BoardRow)? in
            let fit = max(ListWords.fit(row.name, words).rawValue, ListWords.fit("\(row.addon) \(row.name)", words).rawValue)
            return fit > ListWords.Fit.none.rawValue ? (fit, place, row) : nil
        }
        return found.sorted { ($1.fit, $0.place) < ($0.fit, $1.place) }.prefix(most).map { _, _, row in
            // An add-on can have films and series under the same name.
            let isShared = board.contains { $0.name == row.name && $0.addon == row.addon && $0.type != row.type }
            return AddonList(id: row.id, name: HomeWords.row(row.name, type: row.type, isShared: isShared), addon: row.addon,
                             posters: Array(row.items.lazy.filter { $0.shape == .poster }.compactMap(\.poster).prefix(3)))
        }
    }
}
