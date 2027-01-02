import SwiftUI

/// The genres of a list, each over a picture of a title that is known already.
struct GenreGrid: View {
    let genres: [Discover.Choice]
    let posters: [Poster]
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var pictures: [String: GenrePicture] = [:]

    /// More pictures can be found once this changes.
    private struct Known: Equatable {
        var genres: [Discover.Choice]
        var titles: Int
    }

    private var titles: Int { core.board.reduce(core.about.count) { $0 + $1.items.count } }

    var body: some View {
        let isPhone = measures.kind == .phone, isLarge = textSize.isAccessibilitySize
        let columns = isPhone ? isLarge ? 1 : 2 : isLarge ? 2 : 4
        // The page is no wider than this.
        let width = measures.grid - 2 * measures.margin - theme.gap * Double(columns - 1)
        let size = CGSize(width: max(1, (width / Double(columns)).rounded(.down)), height: isPhone ? 112 : (140 * measures.growth).rounded())
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(size.width), spacing: theme.gap), count: columns),
                  alignment: .leading, spacing: theme.gap) {
            ForEach(genres) { GenreTile(genre: $0, picture: pictures[$0.name], size: size) }
        }
        .padding(.horizontal, measures.margin)
        .onChange(of: Known(genres: genres, titles: titles), initial: true) {
            pictures = GenrePicture.add(to: pictures, for: genres.map(\.name), about: core.about,
                                        posters: core.board.flatMap(\.items) + posters)
        }
    }
}

private struct GenreTile: View {
    let genre: Discover.Choice
    let picture: GenrePicture?
    let size: CGSize
    @Environment(\.theme) private var theme

    var body: some View {
        NavigationLink(value: PageStep.discover(choice: genre.id)) {
            ZStack(alignment: .bottomLeading) {
                Artwork(address: picture?.address, size: size, shape: .still,
                        anchor: picture?.isWide == true ? UnitPoint(x: 0.78, y: 0.5) : UnitPoint(x: 0.5, y: 0.3))
                if picture != nil {
                    // It has the picture's own corners, so nothing has to be cut.
                    RoundedRectangle(cornerRadius: theme.stillCorner)
                        .fill([Theme.Stop(tone: .black.opacity(0.05), at: 0.2), Theme.Stop(tone: .black.opacity(0.78), at: 1)].gradient())
                }
                Text(tr(known: genre.name))
                    .lettering(17, .bold)
                    .lineLimit(2)
                    .minimumScaleFactor(0.7)
                    .multilineTextAlignment(.leading)
                    .foregroundStyle(picture == nil ? theme.text : .white)
                    .padding(.leading, 13).padding(.trailing, 10).padding(.bottom, 11)
            }
            .frame(width: size.width, height: size.height)
        }
        .buttonStyle(.lift)
        .accessibilityLabel(tr(known: genre.name))
    }
}
