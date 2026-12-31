import SwiftUI

/// What the search page shows before anything is typed: recent searches, what one can describe, genres, and the first list of Discover.
struct SearchIdeas: View {
    let isOnScreen: Bool
    let recents: RecentSearches
    /// It stays when the core opens another list, and while something is typed.
    @Binding var found: Found?
    let search: (String) -> Void

    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @State private var id = UUID()

    struct Found {
        /// The add-ons there were. With others it counts no more.
        var addons: [String]
        var discover: Discover
    }

    private struct Wish: Equatable {
        var isOnScreen: Bool
        var isOffline: Bool
        var addons: [String]
    }

    private var addons: [String] { core.addons.map(\.id) }
    private var ideas: Discover? { found.flatMap { $0.addons == addons ? $0.discover : nil } }

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            if !recents.texts.isEmpty { RecentStrip(recents: recents, search: search) }
            if !core.isOffline { DescribeStrip(search: search) }
            if let ideas {
                if !ideas.genres.isEmpty { GenreGrid(genres: ideas.genres, posters: ideas.items) }
                if !ideas.items.isEmpty {
                    HomeSection(name: ideas.name ?? tr("Discover"), all: .discover(choice: nil)) {
                        Strip {
                            ForEach(ideas.items) { poster in
                                TitleCard(poster, size: measures.poster).titleMenu(poster)
                            }
                        }
                    }
                    .padding(.top, 10)
                }
            }
            ListIdeas(isOnScreen: isOnScreen)
        }
        .task(id: Wish(isOnScreen: isOnScreen, isOffline: core.isOffline, addons: addons)) { await ask() }
        .onChange(of: places.discoverOwner == id ? core.discover : nil) { _, discover in take(discover) }
        .onDisappear { if places.discoverOwner == id { places.closeDiscover(core) } }
    }

    private func ask() async {
        guard isOnScreen, ideas == nil else { return }
        await places.openDiscover([], for: id, core)
        take(core.discover)
    }

    /// Once they are here, the core needn’t keep them.
    private func take(_ discover: Discover?) {
        guard places.discoverOwner == id, let discover, discover.standing != .loading else { return }
        if discover.standing == .showing || !discover.genres.isEmpty { found = Found(addons: addons, discover: discover) }
        places.closeDiscover(core)
    }
}

/// The last searches beside each other. A tap searches again.
private struct RecentStrip: View {
    let recents: RecentSearches
    let search: (String) -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @State private var asksToClear = false

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                ForEach(recents.texts, id: \.self) { text in
                    HStack(spacing: 0) {
                        Button { search(text) } label: {
                            Text(text).lettering(15, .semibold).lineLimit(1).padding(.leading, 17).frame(minHeight: 44)
                        }
                        .buttonStyle(.press)
                        .accessibilityLabel(tr("Search for \(text)"))
                        IconButton(tr("Forget \(text)"), .close, size: 15) { recents.remove(text) }.foregroundStyle(theme.muted)
                    }
                    // As a chip has it, which this can't be with two things to press.
                    .background {
                        let shape = RoundedRectangle(cornerRadius: ChipFace.round)
                        shape.fill(theme.faint(0.08)).overlay { shape.strokeBorder(theme.faint(0.22), lineWidth: 1) }.padding(.vertical, 3)
                    }
                }
                // One or two are gone as fast by themselves.
                if recents.texts.count > 2 {
                    Button("Clear") { asksToClear = true }.buttonStyle(.theme(.quiet, height: 44))
                }
            }
        }
        .scrollIndicators(.hidden)
        .contentMargins(.horizontal, measures.margin, for: .scrollContent)
        .scrollClipDisabled()
        .showsArrows(32)
        .padding(.vertical, -3)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Recent searches")
        .confirmationDialog("Clear all recent searches?", isPresented: $asksToClear, titleVisibility: .visible) {
            Button("Clear", role: .destructive) { recents.clear() }
        }
    }
}
