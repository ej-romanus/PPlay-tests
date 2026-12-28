import SwiftUI

/// The name of a row and what is in it.
struct HomeSection<Content: View>: View {
    let name: String
    /// Leads to everything in it.
    var all: PageStep?
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 11) {
            RowHead(name, all: all)
            content
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A row that Home made by itself.
struct MadeRow: View {
    let row: RowMaker.Row
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        // Made before the viewer said what they aren't interested in.
        let unwanted = Unwanted.shared.ids.subtracting(core.saved), items = row.items.filter { !unwanted.contains($0.id) }
        if !items.isEmpty {
            HomeSection(name: row.name) {
                Strip {
                    ForEach(items) { poster in
                        if row.isWide { WideCard(poster: poster) } else { TitleCard(poster, size: measures.poster).titleMenu(poster) }
                    }
                }
            }
        }
    }
}

/// One row of an add-on. It is asked for once it is about to show.
struct HomeRow: View {
    let row: HomeShown.Row
    /// Its first ten have large numbers. The rest is behind the row's name.
    var isRanked = false
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: isRanked ? row.type == HomeKind.series.rawValue ? tr("Top 10 series") : tr("Top 10 films") : row.name, all: .discover(choice: row.id)) {
            HandsOver(isHere: !row.items.isEmpty) { posters } blank: { BlankStrip(size: isRanked ? measures.rankedPoster : measures.poster) }
        }
        .onAppear(perform: ask)
        .onChange(of: row.isWaiting) { ask() }
    }

    @ViewBuilder private var posters: some View {
        if isRanked {
            Strip {
                ForEach(Array(row.items.prefix(10).enumerated()), id: \.element.id) { place, poster in
                    TitleCard(title: TitleRef(poster), preview: poster, art: { TitlePicture(title: TitleRef(poster), size: measures.rankedPoster) }) {
                        RankedPoster(number: place + 1, poster: poster)
                    }
                    .titleMenu(poster)
                }
            }
        } else {
            Strip {
                ForEach(row.items) { poster in
                    TitleCard(poster, size: measures.poster).titleMenu(poster)
                }
            }
        }
    }

    private func ask() {
        if row.isWaiting, let place = row.place { core.send(.showRows(from: place, to: place)) }
    }
}
