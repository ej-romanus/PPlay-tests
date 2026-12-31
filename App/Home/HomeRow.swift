import SwiftUI

/// The name of a row and what is in it.
struct HomeSection<Content: View>: View {
    let name: String
    /// A few quiet words beside the name.
    var note: String?
    /// Leads to everything in it.
    var all: PageStep?
    /// The same, where that is another place.
    var open: (() -> Void)?
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 11) {
            RowHead(name, note: note, all: all, open: open)
            content
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A row that Home made by itself.
struct MadeRow: View {
    let row: RowMaker.Row
    /// Leads to where all of them are.
    var open: (() -> Void)?
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        // Made before the viewer said what they aren't interested in.
        let unwanted = Unwanted.shared.ids.subtracting(core.saved), items = row.items.filter { !unwanted.contains($0.id) }
        if !items.isEmpty {
            HomeSection(name: row.name, open: open) {
                Strip {
                    ForEach(items) { poster in
                        if row.isWide { WideCard(poster: poster) } else { TitleCard(poster, size: measures.poster).titleMenu(poster) }
                    }
                }
            }
        }
    }
}

/// One row of an add-on. It is asked for once it is about to show, and so are the next ones, which then have their posters by the time one gets there.
struct HomeRow: View {
    let row: HomeShown.Row
    /// Where the core has the next ones that nobody has asked for, see `HomeShown.ahead`.
    var ahead: [Int] = []
    /// The first with popular films or series. What is most popular in the viewer's country takes its place, with large numbers, and the
    /// add-on's own list is behind the row's name. Only that list is there when nobody knows a chart.
    var isRanked = false
    @State private var charts = Charts.shared
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures
    @Environment(\.scenePhase) private var scene

    private struct Asked: Equatable { var isRanked, isActive, isOffline: Bool }

    var body: some View {
        let kind = isRanked ? HomeKind(rawValue: row.type) : nil, top = kind.flatMap { charts.top($0) }, isTop = top != nil || kind != nil && charts.isWaiting
        HomeSection(name: !isTop ? row.name : kind == .series ? tr("Top 10 series") : tr("Top 10 films"),
                    note: top == nil ? nil : [charts.place, "JustWatch"].compactMap { $0 }.joined(separator: " · "), all: .discover(choice: row.id)) {
            HandsOver(isHere: isTop ? top != nil : !row.items.isEmpty) {
                if let kind, let top { numbered(top, kind) } else { posters }
            } blank: {
                BlankStrip(size: isTop ? measures.rankedPoster : measures.poster)
            }
        }
        .onAppear(perform: ask)
        .onChange(of: row.isWaiting) { ask() }
        // The places are only known once the board is there.
        .onChange(of: ahead) { ask() }
        .task(id: Asked(isRanked: isRanked, isActive: scene == .active, isOffline: core.isOffline)) { if isRanked, scene != .background { await charts.look() } }
    }

    /// Whoever isn't interested in one of them sees a gap in the numbers, as the others keep theirs.
    private func numbered(_ top: [Charts.Entry], _ kind: HomeKind) -> some View {
        let unwanted = Unwanted.shared.ids.subtracting(core.saved)
        return Strip {
            ForEach(top.filter { !unwanted.contains($0.id) }, id: \.id) { entry in
                let poster = Poster(entry, kind)
                TitleCard(title: TitleRef(poster), preview: poster, art: { TitlePicture(title: TitleRef(poster), size: measures.rankedPoster) }) {
                    RankedPoster(number: entry.rank, poster: poster)
                }
                .titleMenu(poster)
            }
        }
    }

    private var posters: some View {
        Strip {
            ForEach(row.items) { poster in
                TitleCard(poster, size: measures.poster).titleMenu(poster)
            }
        }
    }

    private func ask() {
        // One by one, as the viewer's order can be another one than the core's.
        for place in (row.isWaiting ? [row.place].compactMap { $0 } : []) + ahead { core.send(.showRows(from: place, to: place)) }
    }
}
