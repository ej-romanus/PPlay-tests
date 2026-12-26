import SwiftUI

/// The first page: what the viewer was watching, and the rows of their add-ons.
struct HomePage: View {
    let isOnScreen: Bool
    let openAddons: () -> Void
    let openAccount: () -> Void
    var openDownloads: () -> Void = {}

    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures
    @State private var shelf = HomeShelf.shared
    /// Films or series alone.
    @State private var only: HomeKind?
    /// How high the words over the picture are, with the room around them.
    @State private var words = 0.0
    @State private var found: Tone?

    private struct Lit: Equatable {
        var isOnScreen: Bool
        var tint: Tone?
    }

    var body: some View {
        let poster = shelf.featured?.title.poster
        let tint = Pictures.shared.knownTint(of: poster) ?? found
        // A choice that is no longer offered couldn't be undone.
        let only = only.flatMap { shelf.kinds.contains($0) ? $0 : nil }
        HeroPage(hero: hasArtwork ? hero : measures.top + 60, isOnScreen: isOnScreen) {
            top(only)
            LazyVStack(alignment: .leading, spacing: measures.rowGap) {
                HomeCards(state: shelf.state, canPlay: shelf.canPlay, openAddons: openAddons, openAccount: openAccount,
                          openDownloads: openDownloads)
                HomeRows(shelf: shelf, only: only)
                HomeLack(state: shelf.state, canPlay: shelf.canPlay, tryAgain: { shelf.refresh() }, openAddons: openAddons,
                         openDownloads: openDownloads)
            }
            .padding(.top, measures.kind == .phone ? 26 : 28)
        }
        // On an iPhone on its side, the picture also goes beside the camera. The margins keep the words away from it.
        .ignoresSafeArea(edges: measures.hasTopBar ? [] : .horizontal)
        .refreshable { await shelf.refreshAndWait() }
        .themed(tint: tint)
        .onAppear { shelf.follow(core) }
        .task(id: poster) {
            guard let poster else { return found = nil }
            let tone = await Pictures.shared.tint(of: poster)
            if !Task.isCancelled { found = tone }
        }
        .onChange(of: Lit(isOnScreen: isOnScreen, tint: tint), initial: true) { _, lit in
            if lit.isOnScreen { look.tint = lit.tint }
        }
    }

    private var hasArtwork: Bool { shelf.featured != nil }

    /// Higher than usual when large text needs it.
    private var hero: Double { max(measures.homeHero, words + measures.top + 60) }

    @ViewBuilder private func top(_ only: HomeKind?) -> some View {
        if let featured = shelf.featured {
            HomeHero(featured: featured, canPlay: shelf.canPlay, height: hero, words: $words)
                .overlay(alignment: .top) { HomeHead(kinds: shelf.kinds, only: only) { self.only = $0 }.accessibilitySortPriority(1) }
        } else if shelf.state == .loading {
            BlankHero(height: hero)
        } else if !measures.hasTopBar {
            HomeHead(isOverPicture: false).padding(.bottom, 12)
        }
    }
}

/// What the viewer was watching, and then the add-ons' rows.
private struct HomeRows: View {
    let shelf: HomeShelf
    let only: HomeKind?
    @Environment(\.measures) private var measures

    var body: some View {
        let kept = shelf.kept.filter { shows($0.title.type) }
        if !kept.isEmpty {
            HomeSection(name: "Continue watching") {
                Strip { ForEach(kept) { KeptCard(kept: $0, canPlay: shelf.canPlay) } }
            }
        }
        ForEach(shelf.rows.filter { shows($0.type) }) { HomeRow(row: $0) }
        if shelf.state == .loading, shelf.rows.isEmpty {
            HomeSection(name: "Continue watching") { BlankStrip(size: measures.still, isStill: true) }
            HomeSection(name: "Popular films") { BlankStrip(size: measures.poster) }
        }
    }

    private func shows(_ type: String) -> Bool { only.map { $0.rawValue == type } ?? true }
}
