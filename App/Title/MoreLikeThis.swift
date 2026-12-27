import SwiftUI

/// Films or series that are most like this one, without those that the viewer has seen or begun. Left out when there are too few.
struct MoreLikeThis: View {
    let title: TitleRef
    let details: Title.Details
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures
    @State private var found: [Poster] = []

    private static let fewest = 3, most = 20

    private struct Asked: Equatable {
        var id: String
        var genres: [String]
        var isOffline: Bool
    }

    var body: some View {
        let shown = Self.shown(found, seen: core.seenTitles)
        // Also there while it is empty, or nothing would ask.
        VStack(alignment: .leading, spacing: measures.kind == .phone ? 13 : 14) {
            if !shown.isEmpty {
                RowHead("More like this")
                Strip {
                    ForEach(shown) { poster in
                        NavigationLink(value: TitleRef(poster)) { PosterView(name: poster.name, address: poster.poster) }.buttonStyle(.lift).titleMenu(poster)
                    }
                }
            }
        }
        .task(id: Asked(id: title.id, genres: details.genres, isOffline: core.isOffline)) {
            let found = await AlikeLibrary.shared.titles(like: AlikeTitle(title, details), orAmong: core.board.flatMap(\.items))
            if !Task.isCancelled, !found.isEmpty { self.found = found }
        }
    }

    static func shown(_ found: [Poster], seen: SeenTitles) -> [Poster] {
        let new = Array(found.lazy.filter { !seen.contains($0) }.prefix(most))
        return new.count < fewest ? [] : new
    }
}
