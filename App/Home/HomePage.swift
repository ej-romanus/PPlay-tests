import SwiftUI

/// The first page: what the viewer was watching, and the rows of their add-ons.
struct HomePage: View {
    /// Films or series alone.
    var only: HomeKind?
    let isOnScreen: Bool
    let openAddons: () -> Void
    var openDownloads: () -> Void = {}

    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var shelf = HomeShelf.shared
    @State private var seen = SeenRows()
    /// A newer version is offered. That is only decided when the viewer comes, as its card would push everything down under their finger later.
    @State private var offersVersion: Bool?
    /// How high the words over the picture are, with the room around them.
    @State private var words = 0.0
    @State private var found: Tone?
    /// What the large card was turned to, once it is at rest. `nil` for the first one.
    @State private var turned: TitleRef?
    /// Nothing can play yet, so the card for that is there. Its button is seen without scrolling.
    @State private var starts = false
    @State private var startHeight = 0.0
    /// The page's name and what is beside it, above the large picture.
    @State private var headHeight = 0.0

    private struct Lit: Equatable {
        var isOnScreen: Bool
        var tint: Tone?
    }

    /// What the cards above the rows depend on. The rows move aside for them.
    private struct Cards: Equatable {
        var state: HomeShelf.State
        var isOffline, offersVersion: Bool
        var elsewhere: String?
    }

    var body: some View {
        let part = shelf.part(only), poster = (turned ?? part.featured?.title)?.poster
        let tint = Pictures.shared.knownTint(of: poster) ?? found, endless = makesRows ? EndlessRows.of(only) : nil, onDevice = onDevice(part)
        let cards = Cards(state: shelf.state, isOffline: core.isOffline, offersVersion: offersVersion == true && NewVersion.shared.isNews, elsewhere: Elsewhere.shared.found?.id)
        HeroPage(hero: hero + (measures.hasTopBar ? 0 : 100), isCard: true, isOnScreen: isOnScreen,
                 returning: measures.hasTopBar ? nil : { AnyView(HomeHead(isShort: true)) }) {
            if !measures.hasTopBar { HomeHead().onGeometryChange(for: Double.self) { $0.size.height } action: { headHeight = $0 } }
            // On a small phone, or with very large text, the picture has no room left above it.
            if starts, startRoom < needed { start.padding(.top, 12).padding(.bottom, 20) }
            top(part, onDevice)
            LazyVStack(alignment: .leading, spacing: measures.rowGap) {
                if starts, startRoom >= needed { start }
                HomeCards(state: shelf.state, canPlay: shelf.canPlay, offersVersion: cards.offersVersion, openDownloads: openDownloads)
                if core.isOffline, shelf.state != .loading { ReadyRow(only: only) }
                HomeRows(part: part, coming: coming, endless: endless, isLoading: shelf.state == .loading, canPlay: shelf.canPlay, showsQueue: only != .series,
                         onDevice: onDevice, arranged: shelf.order, seen: seen)
                HomeLack(state: shelf.state, canPlay: shelf.canPlay, missing: part.isEmpty ? only : nil, endless: endless, tryAgain: { shelf.refresh() },
                         openAddons: openAddons, openDownloads: openDownloads)
            }
            .animation(Motion.page(reduced: reducesMotion), value: cards)
            .padding(.top, measures.kind == .phone ? 22 : 26)
        }
        // On an iPhone on its side, the page also goes beside the camera. The margins keep the words away from it.
        .ignoresSafeArea(edges: measures.hasTopBar ? [] : .horizontal)
        .refreshesWithMark {
            seen.startAgain()
            EndlessRows.of(only).tryAgain(seen: core.seenTitles)
            await shelf.refreshAndWait()
        }
        .themed(tint: tint)
        // Mostly it goes on with the last one.
        .opensAhead(shelf.canPlay ? part.kept.first?.next : nil, isOnScreen: isOnScreen)
        .onAppear {
            shelf.follow(core)
            if let only { shelf.look(into: only) }
            if offersVersion == nil { offersVersion = NewVersion.shared.isNews }
        }
        .onChange(of: scene) { if scene == .active { offersVersion = NewVersion.shared.isNews } }
        .onChange(of: needsStart, initial: true) { withAnimation(Motion.page(reduced: reducesMotion)) { starts = needsStart } }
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
        return ComingUp.week(ComingSoon.shared.episodes, library: core.saved, now: Today.shared.start, .viewers)
    }

    /// Home can fill itself, also where no add-on has rows for it.
    private var makesRows: Bool { shelf.order.showsMade && (shelf.state == .showing || shelf.state == .empty) }

    private var viewer: EndlessRows.Viewer? {
        // A page that was open all night asks again on another day.
        _ = Today.shared.start
        return makesRows && core.phase == .ready ? EndlessRows.Viewer(core, watching: shelf.part(nil).kept) : nil
    }

    /// What plays without a connection. `nil` while there is one, so that the progress of a download never draws Home again then.
    private func onDevice(_ part: HomePart) -> Set<String>? {
        guard core.isOffline else { return nil }
        return Downloads.shared.items.finished(among: part.kept.map(\.next) + ([part.featured].compactMap { $0 } + part.others).map(\.title))
    }

    /// Higher than usual when large text needs it, and lower where the card for the first day has to be seen below it.
    private var hero: Double {
        let usual = measures.homeHero(aboveRow: !shelf.part(only).kept.isEmpty)
        return max(starts && startRoom >= needed ? min(usual, startRoom) : usual, needed)
    }

    /// What the words over the picture take.
    private var needed: Double { words + (measures.hasTopBar ? 72 : 24) }

    /// The account can still have what is missing, or have it already and not answer.
    private var needsStart: Bool {
        !shelf.canPlay && shelf.state != .loading && core.phase == .ready && !core.account.addonsFailed && core.account.state != .signingIn
    }

    private var start: some View {
        StartCard(hasAccount: core.account.state != .guest)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { height in
                withAnimation(Motion.page(reduced: reducesMotion)) { startHeight = height }
            }
            .transition(.fade)
    }

    /// How high the picture can be with all of that card between it and the bottom of the window.
    private var startRoom: Double { startHeight > 0 ? measures.homeRoom(above: startHeight, below: headHeight) : .infinity }

    @ViewBuilder private func top(_ part: HomePart, _ onDevice: Set<String>?) -> some View {
        if part.featured != nil || shelf.state == .loading || !part.rows.isEmpty {
            HandsOver(isHere: part.featured != nil) {
                if let featured = part.featured {
                    HomeTurns(featured: featured, others: part.others, canPlay: shelf.canPlay, onDevice: onDevice, height: hero, isOnScreen: isOnScreen,
                              openDownloads: openDownloads, words: $words, turned: $turned)
                }
            } blank: {
                BlankHero(height: hero)
            }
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
    /// The ids of what plays without a connection. `nil` while there is one.
    let onDevice: Set<String>?
    /// The viewer's own order.
    let arranged: HomeOrder
    let seen: SeenRows
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    var body: some View {
        if !part.kept.isEmpty {
            HomeSection(name: tr("Continue watching")) {
                Strip { ForEach(part.kept) { KeptCard(kept: $0, canPlay: canPlay, isHere: onDevice?.contains($0.id) ?? true) } }
            }
            .leadsToDeck(true)
            .animation(HandingOver.motion, value: onDevice)
        }
        if showsQueue, canPlay { QueueRow() }
        let ranked = HomeShown.ranked(part.rows), first = part.kept.isEmpty ? part.rows.first?.id : nil
        let usual = slots, known = Dictionary(usual.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first }), ids = seen.order(usual.map(\.id), arranged: arranged)
        PosterRows(rows: ids.compactMap { known[$0] }, posters: { posters(of: $0, ranked) }) { slot in
            Group {
                switch slot {
                case .addon(let row): HomeRow(row: row, ahead: HomeShown.ahead(of: row.id, in: part.rows), isRanked: ranked.contains(row.id)).leadsToDeck(row.id == first)
                case .coming: ComingUpRow(coming: coming)
                case .library: MadeRow(row: RowMaker.Row(id: "library", name: tr("Waiting in your library"), items: part.toWatch), open: { places.choose(.library) })
                case .made(let row): MadeRow(row: row).onAppear { endless?.reached(row, seen: core.seenTitles) }
                }
            }
            .onAppear { seen.came(slot.id, in: ids, arranged: arranged) }
            .onDisappear { seen.left(slot.id) }
        }
        if let endless { EndlessFoot(endless: endless) }
        if isLoading, part.rows.isEmpty {
            // Only an account can have something that was begun.
            let hasAccount = core.account.state == .signedIn
            if hasAccount { BlankSection(size: measures.still, isStill: true) }
            ForEach(0..<(hasAccount ? 1 : 2), id: \.self) { _ in BlankSection(size: measures.poster) }
        }
    }

    /// Those in the usual size. The Top 10 has another one, and wide cards show other pictures.
    private func posters(of slot: Slot, _ ranked: Set<String>) -> [Poster] {
        switch slot {
        case .addon(let row): ranked.contains(row.id) ? [] : row.items
        case .made(let row): row.isWide ? [] : row.items
        case .coming: []
        case .library: part.toWatch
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
            if endless.hasMore { BlankSection(size: measures.poster) } else { Color.clear.frame(height: 1) }
        }
        .task(id: Reached(count: endless.rows.count, hasMore: endless.hasMore)) { endless.more(seen: core.seenTitles) }
    }
}
