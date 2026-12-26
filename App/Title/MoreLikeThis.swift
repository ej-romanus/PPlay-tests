import SwiftUI

/// Others of the same type and a genre in common, out of the rows that Home has loaded. Left out when there are too few.
struct MoreLikeThis: View {
    let title: TitleRef
    let genres: [String]
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    private static let fewest = 3, most = 20

    var body: some View {
        let alike = alike
        if alike.count >= Self.fewest {
            VStack(alignment: .leading, spacing: measures.kind == .phone ? 13 : 14) {
                RowHead("More like this")
                Strip {
                    ForEach(alike) { poster in
                        NavigationLink(value: TitleRef(poster)) { PosterView(name: poster.name, address: poster.poster) }.buttonStyle(.lift)
                    }
                }
            }
        }
    }

    private var alike: [Poster] {
        let genres = Set(genres.map { $0.lowercased() })
        var seen: Set = [title.id], found: [Poster] = []
        for row in core.board {
            for poster in row.items where poster.type == title.type && poster.genres.contains(where: { genres.contains($0.lowercased()) }) {
                if seen.insert(poster.id).inserted { found.append(poster) }
                if found.count == Self.most { return found }
            }
        }
        return found
    }
}
