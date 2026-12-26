import SwiftUI

/// The name of a row and what is in it.
struct HomeSection<Content: View>: View {
    let name: String
    /// Leads to everything in it.
    var all: PageStep?
    @ViewBuilder let content: Content
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: measures.kind == .phone ? 13 : 14) {
            RowHead(name, all: all)
            content
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// One row of an add-on. It is asked for once it is about to show.
struct HomeRow: View {
    let row: HomeShown.Row
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        HomeSection(name: row.name, all: .discover(choice: row.id)) {
            if row.items.isEmpty {
                BlankStrip(size: measures.poster)
            } else {
                Strip {
                    ForEach(row.items) { poster in
                        NavigationLink(value: TitleRef(poster)) { PosterView(name: poster.name, address: poster.poster) }
                            .buttonStyle(.lift)
                    }
                }
            }
        }
        .onAppear(perform: ask)
        .onChange(of: row.isWaiting) { ask() }
    }

    private func ask() {
        if row.isWaiting, let place = row.place { core.send(.showRows(from: place, to: place)) }
    }
}
