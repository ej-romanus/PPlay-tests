import SwiftUI

/// Everything in one list of an add-on, with the choices that lead to the others.
struct DiscoverPage: View {
    /// A list of its own to begin with. `nil` for the first there is.
    let start: String?
    let place: Place
    let isOnScreen: Bool
    /// `nil` where it is the first page.
    var goBack: (() -> Void)?
    let openAddons: () -> Void

    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @State private var id = UUID()
    /// The choices that were made, in their order. `nil` until the first time it is asked for.
    @State private var trail: [String]?
    /// What was here before another page needed the core's one list.
    @State private var kept: Discover?

    private struct Turn: Equatable {
        var isOnScreen: Bool
        var isMine: Bool
    }

    var body: some View {
        let isMine = places.discoverOwner == id, now = isMine ? core.discover : nil
        let shown = now.flatMap { $0.standing == .loading && kept != nil ? nil : $0 } ?? kept
        NamedPage(name: name(shown), goBack: goBack, limit: measures.grid) {
            if let shown { DiscoverChoices(discover: shown) { choose($0, in: shown) } }
            content(shown, shown?.standing, isMine: isMine)
        }
        .refreshable { core.refresh() }
        // Only one list is open in the core. The page that is on screen asks for its own again.
        .task(id: Turn(isOnScreen: isOnScreen, isMine: isMine)) { if isOnScreen, !isMine { await ask() } }
        .onChange(of: now) { _, now in if let now, now.standing != .loading { kept = now } }
        .onDisappear {
            // A title that lies over this page also hides it.
            if places.discoverOwner == id, !places.holdsDiscover(place) { places.closeDiscover(core) }
        }
    }

    private func name(_ shown: Discover?) -> String {
        guard goBack != nil, let start else { return tr("Discover") }
        return shown?.name ?? core.board.first { $0.id == start }.map { HomeWords.row($0.name, type: $0.type) } ?? tr("Discover")
    }

    @ViewBuilder private func content(_ shown: Discover?, _ standing: Discover.Standing?, isMine: Bool) -> some View {
        switch standing {
        case nil where isMine:
            // The core opens nothing when there is no list at all.
            notice(.puzzle, tr("Nothing to discover yet"), tr("None of your add-ons has lists of films or series.")) {
                Button("Add an add-on", action: openAddons).buttonStyle(.theme(.main, height: 50, fills: true))
            }
        case nil, .loading: DiscoverGrid(items: nil)
        case .showing:
            if let shown { DiscoverGrid(items: shown.items, more: isMine && shown.hasMore) }
        case .empty: notice(.film, tr("Nothing here"), tr("This list has nothing that fits. Try another genre or another list.")) {}
        case .failed:
            notice(core.isOffline ? .cloud : .refresh, core.isOffline ? tr("No connection") : tr("This list didn’t load"),
                   core.isOffline ? tr("It comes in as soon as you’re online again.")
                       : tr("The add-on may be busy, or your connection may be weak.")) {
                Button("Try again") { Task { await ask() } }.buttonStyle(.theme(.main, height: 50, fills: true))
            }
        }
    }

    private func notice(_ icon: Icon, _ title: String, _ text: String, @ViewBuilder buttons: () -> some View) -> some View {
        Notice(icon: icon, title: title, text: text, buttons: buttons).padding(.horizontal, 24).padding(.top, 60)
    }

    private func choose(_ next: String, in shown: Discover) {
        let trail = shown.trail(to: next, after: trail ?? [])
        self.trail = trail
        // Another page of it goes on from the same choice when the window changes.
        places.trails[next] = trail
        places.chosen[place] = .discover(choice: next)
        // Those posters don’t belong to the new choice.
        kept = nil
        Task { await ask() }
    }

    private func ask() async {
        let trail = trail ?? start.map { places.trails[$0] ?? [$0] } ?? []
        self.trail = trail
        places.chosen[place] = .discover(choice: trail.last)
        await places.openDiscover(trail, for: id, core)
    }
}

/// The kind, the list and what narrows it down, each with a menu.
private struct DiscoverChoices: View {
    let discover: Discover
    let choose: (String) -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                if discover.types.count > 1 {
                    Drop(what: tr("Kind"), options: discover.types, name: { TypeName.of($0?.name ?? "") }, choose: choose)
                }
                Drop(what: tr("List"), options: discover.catalogues, name: { $0.map(discover.name(of:)) ?? tr("List") }, choose: choose)
                ForEach(discover.filters) { filter in
                    Drop(what: tr(known: filter.name.capitalized), options: filter.options, name: filter.name(of:), choose: choose)
                }
            }
        }
        .scrollIndicators(.hidden)
        .contentMargins(.horizontal, measures.margin, for: .scrollContent)
        .scrollClipDisabled()
        .showsArrows(32)
    }
}

private struct Drop: View {
    let what: String
    let options: [Discover.Choice]
    let name: (Discover.Choice?) -> String
    let choose: (String) -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let selected = options.first(where: \.selected)
        Menu {
            Picker(what, selection: Binding { selected?.id } set: { if let id = $0, id != selected?.id { choose(id) } }) {
                ForEach(options) { Text(name($0)).tag(Optional($0.id)) }
            }
            .pickerStyle(.inline)
        } label: {
            HStack(spacing: 6) {
                Text(name(selected)).lettering(15, .semibold).lineLimit(1)
                IconView(.down, size: 16)
            }
            .foregroundStyle(theme.text)
            .padding(.horizontal, 17)
            .frame(minHeight: 44)
            .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 22)))
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel(what)
        .accessibilityValue(name(selected))
    }
}

private struct DiscoverGrid: View {
    /// `nil` while they are on their way.
    let items: [Poster]?
    var more = false
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        // The page is no wider than this.
        let grid = PosterGrid(width: measures.grid - 2 * measures.margin, gap: theme.gap, isPhone: measures.kind == .phone, scale: measures.posterScale)
        // The next ones are asked for two lines before the end.
        let mark = more ? items.flatMap { $0.dropLast(grid.columns * 2).last ?? $0.last }?.id : nil
        HandsOver(isHere: items != nil) {
            lines(grid) {
                ForEach(items ?? []) { poster in
                    TitleCard(poster, size: grid.poster)
                        .titleMenu(poster)
                        .onAppear { if poster.id == mark { core.send(.moreOfDiscover) } }
                }
                if more { Color.clear.frame(height: 1).onAppear { core.send(.moreOfDiscover) }.accessibilityHidden(true).id(items?.count ?? 0) }
            }
        } blank: {
            lines(grid) { ForEach(0..<grid.columns * 4, id: \.self) { PosterView(title: nil, size: grid.poster).breathes($0 % grid.columns) } }
        }
        .padding(.horizontal, measures.margin)
        .accessibilityElement(children: items == nil ? .ignore : .contain)
        .accessibilityLabel(items == nil ? tr("Loading") : "")
    }

    private func lines(_ grid: PosterGrid, @ViewBuilder _ content: () -> some View) -> some View {
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(grid.poster.width), spacing: theme.gap, alignment: .top), count: grid.columns),
                  alignment: .leading, spacing: theme.gap, content: content)
    }
}
