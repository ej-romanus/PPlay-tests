import SwiftUI

struct LibraryPage: View {
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @State private var filter = LibraryFilter()
    @FocusState private var isFocused: Bool

    private struct Wanted: Equatable {
        var all: Bool
        var have: Int
    }

    var body: some View {
        let library = core.library, shown = filter.of(library.items)
        NamedPage(name: "Library", limit: measures.grid) {
            if !library.items.isEmpty { SortMenu() }
        } content: {
            if library.items.isEmpty {
                if library.sort != nil { empty }
            } else {
                SearchField(text: $filter.text, isFocused: $isFocused, prompt: "Search your library", label: "Search your library") { isFocused = false }
                    .padding(.horizontal, measures.margin)
                chips(library)
                if core.account.libraryFailed { Remark("Your account’s library didn’t load, so this is what the device remembers.") }
                if !shown.isEmpty { KeptGrid(items: shown, more: library.more && !filter.isOn) }
                else if !library.more { nothing(library) }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        // One page after the other, until all of it can be looked through.
        .task(id: Wanted(all: filter.isOn && library.more, have: library.items.count)) {
            if filter.isOn, library.more { core.send(.moreOfLibrary) }
        }
        .refreshable { core.refresh() }
        .onAppear { if core.library.sort == nil { core.send(.openLibrary(type: nil, sort: nil)) } }
        .onChange(of: library.items.isEmpty) { _, isEmpty in
            // The last one of its type is gone.
            if isEmpty, core.library.type != nil { core.send(.openLibrary(type: nil, sort: core.library.sort)) }
        }
    }

    private func chips(_ library: Library) -> some View {
        ScrollViewReader { row in
            ScrollView(.horizontal) { chipRow(library) }
                .scrollIndicators(.hidden)
                .contentMargins(.horizontal, measures.margin, for: .scrollContent)
                .scrollClipDisabled()
                .showsArrows(32)
                // On an iPhone the last ones begin past the edge.
                .onChange(of: filter.seen) { _, seen in if let seen { withAnimation { row.scrollTo(seen) } } }
        }
    }

    private func chipRow(_ library: Library) -> some View {
        HStack(spacing: 6) {
            if library.types.count > 1 {
                ForEach(library.types, id: \.self) { type in
                    Chip(text: type.map(TypeName.of) ?? "All", isOn: type == library.type) {
                        core.send(.openLibrary(type: type, sort: library.sort))
                    }
                }
                Color.clear.frame(width: 8, height: 1)
            }
            ForEach(LibraryFilter.Seen.allCases, id: \.self) { seen in
                Chip(text: seen.rawValue, isOn: filter.seen == seen) { filter.seen = filter.seen == seen ? nil : seen }.id(seen)
            }
        }
    }

    /// Nothing in the library fits.
    private func nothing(_ library: Library) -> some View {
        let words = filter.words
        return Notice(icon: .search, title: words.isEmpty ? "Nothing here" : "Not in your library",
                      text: words.isEmpty ? filter.seen == .watched ? "You haven’t watched any of these yet." : "You have watched all of these." : "Nothing you kept has “\(words)” in its name.") {
            if !words.isEmpty {
                Button("Search everywhere") {
                    places.searchText = words
                    places.show(.search)
                }
                .buttonStyle(.theme(.main, height: 50, fills: true))
            }
            Button("Show everything") {
                filter = LibraryFilter()
                if library.type != nil { core.send(.openLibrary(type: nil, sort: library.sort)) }
            }
            .buttonStyle(.theme(words.isEmpty ? .main : .quiet, height: 50, fills: true))
        }
        .padding(.horizontal, 24)
        .padding(.top, 40)
    }

    private var empty: some View {
        Notice(icon: .library, title: "Nothing saved yet",
               text: "\(Device.taps) the plus on any film or series and it waits for you here, on every device you sign in on.") {
            Button("Find something") { places.show(.home) }.buttonStyle(.theme(.main, height: 50, fills: true))
        }
        .padding(.horizontal, 24)
        .padding(.top, measures.kind == .phone ? 110 : 90)
    }
}

/// The order, beside the page's name.
private struct SortMenu: View {
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme

    var body: some View {
        let library = core.library
        Menu {
            Picker("Order", selection: Binding { library.sort } set: { core.send(.openLibrary(type: library.type, sort: $0)) }) {
                ForEach(library.sorts, id: \.self) { Text($0.name).tag(Optional($0)) }
            }
            .pickerStyle(.inline)
        } label: {
            HStack(spacing: 6) {
                Text(library.sort?.name ?? "Order").lettering(15, .semibold).lineLimit(1)
                IconView(.down, size: 16)
            }
            .foregroundStyle(theme.muted)
            .frame(minHeight: 44)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel("Order")
        .accessibilityValue(library.sort?.name ?? "")
    }
}

private struct KeptGrid: View {
    let items: [KeptTitle]
    let more: Bool
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        // The page is no wider than this.
        let grid = PosterGrid(width: measures.grid - 2 * measures.margin, gap: theme.gap, isPhone: measures.kind == .phone)
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(grid.poster.width), spacing: theme.gap, alignment: .top), count: grid.columns),
                  alignment: .leading, spacing: theme.gap) {
            ForEach(items) { KeptPoster(title: $0, size: grid.poster) }
            if more { Color.clear.frame(height: 1).onAppear { core.send(.moreOfLibrary) }.id(items.count).accessibilityHidden(true) }
        }
        .padding(.horizontal, measures.margin)
    }
}

private struct KeptPoster: View {
    let title: KeptTitle
    let size: CGSize
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme

    var body: some View {
        NavigationLink(value: TitleRef(title)) { PosterView(name: title.name, address: title.poster, size: size) }
            .buttonStyle(.lift)
            #if os(iOS)
            .contentShape(.contextMenuPreview, RoundedRectangle(cornerRadius: theme.posterCorner))
            #endif
            .contextMenu {
                if title.progress > 0 { Button("Forget my place", action: forget) }
                Button("Remove from library", role: .destructive, action: remove)
            }
            .accessibilityValue(place ?? "")
            .accessibilityActions {
                if title.progress > 0 { Button("Forget my place", action: forget) }
                Button("Remove from library", action: remove)
            }
    }

    private func forget() { core.send(.forgetProgress(id: title.id)) }
    private func remove() { core.send(.removeFromLibrary(id: title.id)) }

    private var place: String? {
        if title.newEpisodes > 0 { return "New episodes: \(title.newEpisodes)" }
        if let episode = title.episode {
            guard let season = title.season else { return "Episode \(episode)" }
            let overall = AnimeCounts.shared.overall(title: title.id, season: season, episode: episode)
            return "Season \(season), episode \(episode)" + (overall.map { " (\($0))" } ?? "")
        }
        return title.watched ? "Watched" : nil
    }
}
