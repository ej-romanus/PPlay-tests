import SwiftUI

struct LibraryPage: View {
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @Environment(\.theme) private var theme
    @AppStorage(LibraryOrder.key) private var order = LibraryOrder.lastWatched
    /// The titles in an order that the core doesn't have. The old list stays until the new one is ready.
    @State private var sorted: [KeptTitle]?
    /// How often the order was changed.
    @State private var turns = 0
    /// There were placeholders before.
    @State private var wasBlank = false
    @State private var filter = LibraryFilter()
    @State private var finder = LibraryShown()
    /// `nil` while a tap opens a title.
    @State private var picking: LibraryPicking?
    /// What a title is picked from, while that is going on.
    @State private var reel: Reel?
    @FocusState private var isFocused: Bool
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private struct Wanted: Equatable {
        var all: Bool
        var type: String?
    }

    private struct Sorting: Equatable {
        var order: LibraryOrder
        /// Empty until all of them are here.
        var titles: [KeptTitle] = []
    }

    var body: some View {
        let library = core.library, titles = order == .lastWatched ? library.items : sorted ?? [], shown = finder.of(titles, filter)
        page(library, shown, isBlank: isBlank(library))
        .overlay(alignment: .bottom) {
            if let picking {
                LibraryPickingBar(titles: shown, isWhole: !library.more, isTyping: isFocused, picking: Binding { self.picking ?? picking } set: { self.picking = $0 }) { pick(false) }
                    .transition(reducesMotion ? .fade : .move(edge: .bottom).combined(with: .opacity))
            }
        }
        .overlay { if let reel { ReelPage(reel: reel) { self.reel = nil }.transition(.opacity) } }
        .animation(.easeOut(duration: 0.18), value: reel == nil)
        #if DEBUG
        .onAppear { Showcase.reel = { reel = Reel(core.library.items) } }
        #endif
        .onChange(of: shown.map(\.id)) { picking?.keep(only: shown) }
        .onChange(of: library.items.isEmpty) { if library.items.isEmpty { picking = nil } }
        .onAppear { if core.library.sort == nil { core.send(.openLibrary(type: nil, sort: nil)) } }
        .onChange(of: library.items.isEmpty) { _, isEmpty in
            // The last one of its type is gone.
            if isEmpty, core.library.type != nil { core.send(.openLibrary(type: nil, sort: nil)) }
        }
    }

    private func page(_ library: Library, _ shown: [KeptTitle], isBlank: Bool) -> some View {
        let open = Reel(shown), needsAll = filter.isOn || picking != nil || order != .lastWatched
        return NamedPage(name: tr("Library"), limit: measures.grid) {
            heading(library, open, isBlank: isBlank)
        } content: {
            if library.items.isEmpty, !isBlank {
                if library.sort != nil { if core.account.libraryFailed { LibraryLost() } else { empty } }
            } else {
                searchLine(open)
                chips(library).allowsHitTesting(!isBlank)
                if core.account.libraryFailed { Remark(tr("Your account’s library didn’t load, so this is what the device remembers.")) }
                countLine(isBlank ? nil : count(library, shown))
                if isBlank { BlankGrid().onAppear { wasBlank = true } }
                else if !shown.isEmpty { KeptGrid(items: shown, more: library.more && !needsAll, picking: $picking) { pick(true, $0) }.fadesIn(after: wasBlank) }
                else if !library.more { nothing(library) }
            }
        }
        .environment(\.topJumps, turns)
        .scrollDismissesKeyboard(.immediately)
        .task(id: Wanted(all: needsAll && library.more, type: library.type)) { if needsAll, library.more { core.send(.wholeLibrary) } }
        .task(id: Sorting(order: order, titles: order == .lastWatched || library.more ? [] : library.items)) {
            if order == .lastWatched { return sorted = nil }
            guard !core.library.more else { return }
            let next = await LibraryOrder.sorted(core.library.items, by: order)
            if !Task.isCancelled { sorted = next }
        }
        // Only for whoever looks for a name.
        .task(id: filter.words.isEmpty ? [] : library.items) { if !filter.words.isEmpty { await finder.prepare(library.items) } }
        .refreshesWithMark { await core.refreshAndWait() }
    }

    /// There is something, or there may be, but it isn't here yet.
    private func isBlank(_ library: Library) -> Bool {
        if library.items.isEmpty { return library.sort == nil ? !core.saved.isEmpty : core.account.state == .signingIn && !core.account.libraryFailed }
        return order != .lastWatched && sorted == nil
    }

    private func pick(_ isOn: Bool, _ first: String? = nil) {
        isFocused = false
        var next = LibraryPicking()
        if let first { next.tap(first) }
        withAnimation(Motion.page(reduced: reducesMotion)) { picking = isOn ? next : nil }
    }

    // MARK: Above the posters

    private func heading(_ library: Library, _ open: Reel, isBlank: Bool) -> some View {
        HStack(spacing: measures.kind == .phone ? 14 : 6) {
            if picking == nil {
                if measures.kind != .phone, offers(open) { ideas(open, hasWords: measures.page >= 1000) }
                if !library.items.isEmpty || isBlank { SortMenu(order: chosen).allowsHitTesting(!isBlank) }
                // On an iPhone there is no room beside the page's name. The menu of the account has it too.
                if measures.kind != .phone { IconButton(tr("What you’ve watched"), .stats, size: 22) { places.openPast() } }
            }
            if !library.items.isEmpty || isBlank {
                Button { pick(picking == nil) } label: { Text(picking == nil ? tr("Select") : tr("Done")).lettering(15, .semibold).lineLimit(1).fixedSize().frame(minWidth: 44, minHeight: 44) }
                    .buttonStyle(.press)
                    .allowsHitTesting(!isBlank)
                    .accessibilityHint(picking == nil ? tr("Picks several titles to mark or remove them") : "")
            }
        }
    }

    private var chosen: Binding<LibraryOrder> {
        Binding { order } set: { next in
            guard next != order else { return }
            if sorted == nil { sorted = core.library.items }
            order = next
            turns += 1
        }
    }

    private func searchLine(_ open: Reel) -> some View {
        HStack(spacing: 4) {
            SearchField(text: $filter.text, isFocused: $isFocused, prompt: tr("Search your library"), label: tr("Search your library")) { isFocused = false }
            if measures.kind == .phone, picking == nil, offers(open) { ideas(open, hasWords: false).padding(.trailing, -8) }
        }
        .padding(.horizontal, measures.margin)
    }

    /// With one or two there is nothing to choose.
    private func offers(_ open: Reel) -> Bool { open.titles.count >= 3 }

    /// They lead away from the library, or pick from what the chips and the search leave.
    @ViewBuilder private func ideas(_ open: Reel, hasWords: Bool) -> some View {
        idea(tr("What shall I watch?"), .cards, hasWords: hasWords) { places.openDeck() }
        idea(tr("Pick for me"), .turn, hasWords: hasWords) {
            isFocused = false
            reel = open
        }
        .accessibilityHint("Picks a title you haven’t watched yet")
    }

    @ViewBuilder private func idea(_ name: String, _ icon: Icon, hasWords: Bool, act: @escaping () -> Void) -> some View {
        if hasWords { Button(action: act) { Caption(name, icon, size: 18) }.buttonStyle(.theme(.quiet, height: 40, padding: 14)) }
        else { IconButton(name, icon, size: 22, action: act) }
    }

    /// How many titles there are, once that is certain.
    private func count(_ library: Library, _ shown: [KeptTitle]) -> String? {
        guard !library.more else { return library.type == nil && !filter.isOn ? tr("\(count: core.saved.count) titles") : nil }
        let all = library.items.count
        return filter.isOn ? tr("\(shown.count) of \(count: all) titles") : tr("\(count: all) titles")
    }

    /// It has its place before there is anything to say.
    private func countLine(_ words: String?) -> some View {
        Text(words ?? " ").lettering(14).foregroundStyle(theme.muted)
            .contentTransition(reducesMotion ? .identity : .numericText())
            .animation(Motion.quick(reduced: reducesMotion), value: words)
            .padding(.horizontal, measures.margin)
            .padding(.vertical, -6)
            .accessibilityHidden(words == nil)
    }

    private func chips(_ library: Library) -> some View {
        ScrollViewReader { row in
            ScrollView(.horizontal) { chipRow(library) }
                .scrollIndicators(.hidden)
                .contentMargins(.horizontal, measures.margin, for: .scrollContent)
                .scrollClipDisabled()
                .showsArrows(32)
                .padding(.vertical, -3)
                // On an iPhone the last ones begin past the edge.
                .onChange(of: filter.seen) { _, seen in if let seen { withAnimation(Motion.page(reduced: reducesMotion)) { row.scrollTo(seen) } } }
        }
    }

    private func chipRow(_ library: Library) -> some View {
        HStack(spacing: 6) {
            if library.types.count != 1 {
                ForEach(library.types.isEmpty ? [nil] : library.types, id: \.self) { type in
                    Chip(text: type.map(TypeName.of) ?? tr("All"), isOn: type == library.type) { core.send(.openLibrary(type: type, sort: nil)) }
                }
                Color.clear.frame(width: 8, height: 1)
            }
            ForEach(LibraryFilter.Seen.allCases, id: \.self) { seen in
                Chip(text: tr(known: seen.rawValue), isOn: filter.seen == seen) { filter.seen = filter.seen == seen ? nil : seen }.id(seen)
            }
        }
    }

    /// Nothing in the library fits.
    private func nothing(_ library: Library) -> some View {
        let words = filter.words
        let none = switch filter.seen {
        case .started: tr("You haven’t begun any of these.")
        case .watched: tr("You haven’t watched any of these yet.")
        case .notStarted, nil: tr("You’ve begun all of these.")
        }
        return Notice(icon: .search, title: words.isEmpty ? tr("Nothing here") : tr("Not in your library"),
                      text: words.isEmpty ? none : tr("Nothing you kept has “\(words)” in its name.")) {
            if !words.isEmpty {
                Button("Search everywhere") { places.search(for: words) }
                .buttonStyle(.theme(.main, height: 50, fills: true))
            }
            Button("Show everything") {
                filter = LibraryFilter()
                if library.type != nil { core.send(.openLibrary(type: nil, sort: nil)) }
            }
            .buttonStyle(.theme(words.isEmpty ? .main : .quiet, height: 50, fills: true))
        }
        .padding(.horizontal, 24)
        .padding(.top, 40)
    }

    private var empty: some View {
        Notice(icon: .library, title: tr("Nothing saved yet"),
               text: Device.isClicked ? tr("Click the plus on any film or series and it waits for you here, on every device you sign in on.")
                   : tr("Tap the plus on any film or series and it waits for you here, on every device you sign in on."),
               scene: EmptyScene(icon: .library, posters: HomeShelf.shared.posters)) {
            Button("Find something") { places.show(.home) }.buttonStyle(.theme(.main, height: 50, fills: true))
            if core.account.state == .guest { Button("Sign in") { places.open(.account) }.buttonStyle(.theme(.quiet, height: 50, fills: true)) }
        }
        .padding(.horizontal, 24)
        .padding(.top, measures.kind == .phone ? 110 : 90)
    }
}

/// Nothing came from the account, and the device remembers nothing either. That isn't an empty library.
private struct LibraryLost: View {
    @Environment(Core.self) private var core
    @Environment(\.isOffline) private var isOffline
    @Environment(\.measures) private var measures
    @State private var tries = false

    var body: some View {
        Notice(icon: .cloud, title: tr("Your library didn’t load"),
               text: isOffline ? tr("Connect to the internet, then try again.") : tr("Your account didn’t answer. Nothing is lost.")) {
            Button("Try again") {
                tries = true
                core.refresh()
            }
            .buttonStyle(.theme(.main, height: 50, fills: true))
            .disabled(tries)
        }
        .padding(.horizontal, 24)
        .padding(.top, measures.kind == .phone ? 110 : 90)
        .task(id: tries) {
            guard tries, (try? await Task.sleep(for: .seconds(8))) != nil else { return }
            tries = false
        }
    }
}

/// The library is ready before it is opened for the first time, with the pictures that are seen first.
struct WarmsLibrary: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.displayScale) private var scale

    func body(content: Content) -> some View {
        // Not while a film plays, which needs the connection for itself.
        content.task(id: core.phase == .ready && !stage.covers) {
            if core.phase == .ready, !stage.covers, !Device.isTesting { try? await warm() }
        }
    }

    private func warm() async throws {
        try await Task.sleep(for: .seconds(1))
        if core.library.sort == nil { try await core.run(.openLibrary(type: nil, sort: nil)) }
        try await Task.sleep(for: .seconds(3))
        let order = LibraryOrder.saved
        if order != .lastWatched, core.library.more { try await core.run(.wholeLibrary) }
        let cut = Artwork.cut(PosterGrid(measures, theme).poster, .poster, scale: scale, theme)
        for title in await LibraryOrder.sorted(core.library.items, by: order).prefix(24) {
            guard let address = TitlePictures.shared.search(for: .init(TitleRef(title), .poster)).address else { continue }
            _ = await Pictures.shared.picture(address, cut)
            try Task.checkCancellation()
        }
    }
}

/// The order, beside the page's name.
private struct SortMenu: View {
    @Binding var order: LibraryOrder
    @Environment(\.theme) private var theme

    var body: some View {
        Menu {
            Picker("Order", selection: $order) { ForEach(LibraryOrder.allCases, id: \.self) { Text($0.words).tag($0) } }
                .pickerStyle(.inline)
        } label: {
            // Long words have no room beside the page's name on an iPhone.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 6) {
                    Text(order.words).lettering(15, .semibold).lineLimit(1)
                    IconView(.down, size: 16)
                }
                IconView(.updown, size: 22).frame(minWidth: 44)
            }
            .foregroundStyle(theme.muted)
            .frame(minHeight: 44)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel("Order")
        .accessibilityValue(order.words)
    }
}

/// While the titles are on their way. They come into the same places.
private struct BlankGrid: View {
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let grid = PosterGrid(measures, theme)
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(grid.poster.width), spacing: grid.gap, alignment: .top), count: grid.columns),
                  alignment: .leading, spacing: theme.gap) {
            ForEach(0..<12, id: \.self) { _ in PosterView(title: nil, size: grid.poster, hasLine: true) }
        }
        .padding(.horizontal, measures.margin)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Loading")
    }
}

private struct KeptGrid: View {
    let items: [KeptTitle]
    let more: Bool
    @Binding var picking: LibraryPicking?
    /// Begins to pick, with this one.
    let select: (String) -> Void
    @State private var last = Last()
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    /// What was on the page before. Nothing is drawn again for it.
    private final class Last { var ids: [String] = [] }

    var body: some View {
        let grid = PosterGrid(measures, theme), ids = items.map(\.id)
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(grid.poster.width), spacing: grid.gap, alignment: .top), count: grid.columns),
                  alignment: .leading, spacing: theme.gap) {
            ForEach(items) { title in
                PickablePoster(title: title, size: grid.poster, isPicked: picking?.ids.contains(title.id), tap: { picking?.tap(title.id) }, select: { select(title.id) })
                    .transition(.opacity)
            }
            if more { Color.clear.frame(height: 1).onAppear { core.send(.moreOfLibrary) }.id(items.count).accessibilityHidden(true) }
        }
        // A title that goes or comes back is seen to do so. Another list is simply there.
        .animation(LibraryPicking.isSmall(from: last.ids, to: ids) ? Motion.page(reduced: reducesMotion) : nil, value: ids)
        .onChange(of: ids, initial: true) { last.ids = ids }
        .padding(.horizontal, measures.margin)
    }
}

/// A title of the viewer's with how far they are.
struct KeptPoster: View {
    let title: KeptTitle
    let size: CGSize
    /// Before it opens.
    var onOpen: () -> Void = {}
    /// Begins to pick several, with this one. Only the library's page can.
    var select: (() -> Void)?
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme

    var body: some View {
        let isForgotten = Keeping.shared.forgetting.contains(title.id)
        TitleCard(title: TitleRef(title), preview: Poster(title), onOpen: onOpen, art: { TitlePicture(title: TitleRef(title), size: size) }) {
            PosterView(title: TitleRef(title), size: size, hasLine: true, part: title.isBegun && !isForgotten ? title.progress : nil)
                .overlay(alignment: .top) { KeptMarks(title: title, isMarked: Keeping.shared.marking.contains(title.id)).frame(width: size.width, height: size.height) }
        }
            .titleMenu(Poster(title), forget: title.progress > 0 && !isForgotten ? { forget() } : nil, select: select, isKept: true)
            .accessibilityValue(title.spokenPlace)
            .accessibilityActions {
                if title.progress > 0 { Button("Start from the beginning next time", action: forget) }
                Button("Remove from library") { Keeping.shared.remove(listed, with: core) }
            }
    }

    private func forget() { Keeping.shared.forget(listed, with: core) }

    private var listed: Listed { Listed(TitleRef(title), shape: title.shape) }
}

/// A poster of the library's page. While titles are picked it stays as it is, and what picks it lies over it, so that a tap can't open it and
/// nothing blinks.
private struct PickablePoster: View {
    let title: KeptTitle
    let size: CGSize
    /// `nil` while a tap opens it.
    let isPicked: Bool?
    let tap: () -> Void
    let select: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let isPicking = isPicked != nil, isPicked = isPicked == true
        KeptPoster(title: title, size: size, select: select)
            .allowsHitTesting(!isPicking)
            .accessibilityHidden(isPicking)
            .overlay { if isPicking { PickMark(title: title, size: size, isPicked: isPicked, tap: tap).transition(.opacity) } }
            .scaleEffect(isPicked && !reducesMotion ? 0.95 : 1)
            .animation(Motion.quick(reduced: reducesMotion), value: isPicked)
    }
}

private struct PickMark: View {
    let title: KeptTitle
    let size: CGSize
    let isPicked: Bool
    let tap: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: tap) {
            ZStack(alignment: .bottomTrailing) {
                theme.posterShape.fill(.black.opacity(isPicked ? 0.45 : 0))
                // Half of the line falls outside, and is cut off.
                theme.posterShape.stroke(theme.accent, lineWidth: 6).clipShape(theme.posterShape).opacity(isPicked ? 1 : 0)
                ZStack {
                    Circle().fill(isPicked ? theme.accent : theme.veil(0.45))
                    Circle().strokeBorder(.white, lineWidth: 2).opacity(isPicked ? 0 : 0.9)
                    if isPicked { IconView(.check, size: 18).foregroundStyle(theme.onAccent) }
                }
                .frame(width: 28, height: 28)
                .padding(8)
            }
            .frame(width: size.width, height: size.height)
            // The name under the picture picks it too.
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .feels(.step, when: isPicked)
        .accessibilityLabel(title.name)
        .accessibilityValue(title.spokenPlace)
        .accessibilityAddTraits(isPicked ? .isSelected : [])
    }
}

/// On a poster in the library: that the viewer has seen it, or that there is something new.
private struct KeptMarks: View {
    let title: KeptTitle
    /// They just marked it as watched.
    let isMarked: Bool
    @Environment(\.theme) private var theme

    var body: some View {
        ZStack {
            if let words = title.news {
                PosterBadge(text: words)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
            DoneCheck(isDone: title.isSeen || isMarked) {
                IconView(.check, size: 17).foregroundStyle(.white)
                    .frame(minWidth: 28, minHeight: 28)
                    .background(theme.veil(0.7), in: .circle)
                    .padding(6)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
        }
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

extension KeptTitle {
    /// What the marks and the line on its poster show, in words: "Season 2, episode 5, 42% watched".
    @MainActor var spokenPlace: String {
        if newEpisodes > 0 { return tr("New episodes: \(newEpisodes)") }
        let part = isBegun ? tr("\(progress.formatted(.percent.precision(.fractionLength(0)))) watched") : isSeen ? tr("Watched", "single") : nil
        guard let episode else { return part ?? "" }
        guard let season else { return [tr("Episode \(episode)"), part].compactMap { $0 }.joined(separator: ", ") }
        let overall = AnimeCounts.shared.overall(title: id, season: season, episode: episode).map { " (\($0))" } ?? ""
        return [tr("Season \(season), episode \(episode)") + overall, part].compactMap { $0 }.joined(separator: ", ")
    }

    /// "New episode", or how many there are.
    var news: String? { newEpisodes > 0 ? tr("\(count: newEpisodes) new") : nil }

    /// Past this only the credits are left.
    var isBegun: Bool { progress > 0.01 && progress < 0.9 }

    /// A series counts as watched after its first episode, so only a film says it.
    var isSeen: Bool { watched && type == "movie" && !isBegun }
}
