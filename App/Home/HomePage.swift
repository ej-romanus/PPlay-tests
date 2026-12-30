import SwiftUI

/// The first page: what the viewer was watching, and the rows of their add-ons.
struct HomePage: View {
    /// Films or series alone.
    var only: HomeKind?
    let isOnScreen: Bool
    let openAddons: () -> Void
    let openAccount: () -> Void
    var openDownloads: () -> Void = {}

    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures
    @State private var shelf = HomeShelf.shared
    /// How high the words over the picture are, with the room around them.
    @State private var words = 0.0
    @State private var found: Tone?
    /// What the large card was turned to, once it is at rest. `nil` for the first one.
    @State private var turned: TitleRef?

    private struct Lit: Equatable {
        var isOnScreen: Bool
        var tint: Tone?
    }

    var body: some View {
        let part = shelf.part(only), poster = (turned ?? part.featured?.title)?.poster
        let tint = Pictures.shared.knownTint(of: poster) ?? found
        HeroPage(hero: hero + (measures.hasTopBar ? 0 : 100), isCard: true, isOnScreen: isOnScreen,
                 returning: measures.hasTopBar ? nil : { AnyView(HomeHead(isShort: true)) }) {
            if !measures.hasTopBar { HomeHead() }
            top(part)
            LazyVStack(alignment: .leading, spacing: measures.rowGap) {
                HomeCards(state: shelf.state, canPlay: shelf.canPlay, openAddons: openAddons, openAccount: openAccount,
                          openDownloads: openDownloads)
                if core.isOffline, shelf.state != .loading { ReadyRow(only: only) }
                HomeRows(part: part, coming: coming, endless: shelf.state == .showing && shelf.order.showsMade ? EndlessRows.of(only) : nil,
                         isLoading: shelf.state == .loading, canPlay: shelf.canPlay, showsQueue: only != .series)
                HomeLack(state: shelf.state, canPlay: shelf.canPlay, missing: part.isEmpty ? only : nil, tryAgain: { shelf.refresh() },
                         openAddons: openAddons, openDownloads: openDownloads)
            }
            .padding(.top, measures.kind == .phone ? 22 : 26)
        }
        // On an iPhone on its side, the page also goes beside the camera. The margins keep the words away from it.
        .ignoresSafeArea(edges: measures.hasTopBar ? [] : .horizontal)
        .refreshesWithMark {
            EndlessRows.of(only).tryAgain(seen: core.seenTitles)
            await shelf.refreshAndWait()
        }
        .themed(tint: tint)
        // Mostly it goes on with the last one.
        .opensAhead(shelf.canPlay ? part.kept.first?.next : nil, isOnScreen: isOnScreen)
        .onAppear {
            shelf.follow(core)
            if let only { shelf.look(into: only) }
        }
        .onChange(of: viewer, initial: true) { if let viewer { EndlessRows.of(only).open(for: viewer, seen: core.seenTitles) } }
        .onChange(of: core.isOffline) { if !core.isOffline { EndlessRows.of(only).tryAgain(seen: core.seenTitles) } }
        .task(id: poster) {
            guard let poster else { return found = nil }
            let tone = await Pictures.shared.tint(of: poster)
            if !Task.isCancelled { found = tone }
        }
        .onChange(of: Lit(isOnScreen: isOnScreen, tint: tint), initial: true) { _, lit in
            if lit.isOnScreen { look.tint = lit.tint }
        }
    }

    private var coming: [ComingUp] {
        guard only != .films, shelf.order.showsComing else { return [] }
        return ComingUp.week(ComingSoon.shared.episodes, library: core.saved, now: Date(), .viewers)
    }

    private var viewer: EndlessRows.Viewer? {
        shelf.state == .showing && core.phase == .ready && shelf.order.showsMade ? EndlessRows.Viewer(core, watching: shelf.part(nil).kept) : nil
    }

    /// Higher than usual when large text needs it.
    private var hero: Double { max(measures.homeHero, words + (measures.hasTopBar ? 72 : 24)) }

    @ViewBuilder private func top(_ part: HomePart) -> some View {
        if let featured = part.featured {
            HomeTurns(featured: featured, others: part.others, canPlay: shelf.canPlay, height: hero, isOnScreen: isOnScreen, words: $words, turned: $turned)
        } else if shelf.state == .loading || !part.rows.isEmpty {
            BlankHero(height: hero)
        }
    }
}

/// What the viewer was watching, the add-ons' rows, and between and below them those that Home makes by itself.
private struct HomeRows: View {
    private enum Slot: Identifiable {
        case addon(HomeShown.Row), made(RowMaker.Row), coming, library

        var id: String {
            switch self {
            case .addon(let row): row.id
            case .made(let row): "made/" + row.id
            case .coming: "coming"
            case .library: "library"
            }
        }
    }

    let part: HomePart
    let coming: [ComingUp]
    /// `nil` while Home has nothing else to show either.
    let endless: EndlessRows?
    let isLoading: Bool
    let canPlay: Bool
    /// It only has films.
    let showsQueue: Bool
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        if !part.kept.isEmpty {
            HomeSection(name: tr("Continue watching")) {
                Strip { ForEach(part.kept) { KeptCard(kept: $0, canPlay: canPlay) } }
            }
            .leadsToDeck(true)
        }
        if showsQueue, canPlay { QueueRow() }
        let ranked = HomeShown.ranked(part.rows), first = part.kept.isEmpty ? part.rows.first?.id : nil
        ForEach(slots) { slot in
            switch slot {
            case .addon(let row): HomeRow(row: row, isRanked: ranked.contains(row.id)).leadsToDeck(row.id == first)
            case .coming: ComingUpRow(coming: coming)
            case .library: MadeRow(row: RowMaker.Row(id: "library", name: "Waiting in your library", items: part.toWatch))
            case .made(let row): MadeRow(row: row).onAppear { endless?.reached(row, seen: core.seenTitles) }
            }
        }
        if let endless { EndlessFoot(endless: endless) }
        if isLoading, part.rows.isEmpty {
            HomeSection(name: tr("Continue watching")) { BlankStrip(size: measures.still, isStill: true) }
            HomeSection(name: tr("Popular films")) { BlankStrip(size: measures.poster) }
        }
    }

    /// The add-ons' first two rows, what is coming, what waits in the library, and then one of each in turn.
    private var slots: [Slot] {
        let made = endless?.rows ?? []
        var slots = part.rows.prefix(2).map(Slot.addon), next = made.startIndex
        if !coming.isEmpty { slots.append(.coming) }
        if !part.toWatch.isEmpty { slots.append(.library) }
        for row in part.rows.dropFirst(2) {
            if next < made.endIndex {
                slots.append(.made(made[next]))
                next += 1
            }
            slots.append(.addon(row))
        }
        return slots + made[next...].map(Slot.made)
    }
}

/// Below everything. While it is in sight, more rows come.
private struct EndlessFoot: View {
    let endless: EndlessRows
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    private struct Reached: Equatable {
        var count: Int
        var hasMore: Bool
    }

    var body: some View {
        Group {
            if endless.hasMore { BlankStrip(size: measures.poster) } else { Color.clear.frame(height: 1) }
        }
        .task(id: Reached(count: endless.rows.count, hasMore: endless.hasMore)) { endless.more(seen: core.seenTitles) }
    }
}
