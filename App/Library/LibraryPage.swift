import SwiftUI

struct LibraryPage: View {
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @State private var filter = LibraryFilter()
    /// `nil` while a tap opens a title.
    @State private var picking: LibraryPicking?
    /// What a title is picked from, while that is going on.
    @State private var reel: Reel?
    @FocusState private var isFocused: Bool
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private struct Wanted: Equatable {
        var all: Bool
        var have: Int
    }

    var body: some View {
        let library = core.library, shown = filter.of(library.items)
        NamedPage(name: tr("Library"), limit: measures.grid) {
            HStack(spacing: measures.kind == .phone ? 14 : 6) {
                if picking == nil {
                    if !library.items.isEmpty { SortMenu() }
                    // On an iPhone there is no room beside the page's name. The menu of the account has it too.
                    if measures.kind != .phone { IconButton(tr("What you’ve watched"), .stats, size: 22) { places.openPast() } }
                }
                if !library.items.isEmpty {
                    Button { pick(picking == nil) } label: { Text(picking == nil ? tr("Select") : tr("Done")).lettering(15, .semibold).frame(minWidth: 44, minHeight: 44) }
                        .buttonStyle(.press)
                        .accessibilityHint(picking == nil ? tr("Picks several titles to mark or remove them") : "")
                }
            }
        } content: {
            if library.items.isEmpty {
                if library.sort != nil { empty }
            } else {
                SearchField(text: $filter.text, isFocused: $isFocused, prompt: tr("Search your library"), label: tr("Search your library")) { isFocused = false }
                    .padding(.horizontal, measures.margin)
                chips(library)
                if core.account.libraryFailed { Remark(tr("Your account’s library didn’t load, so this is what the device remembers.")) }
                if !shown.isEmpty { KeptGrid(items: shown, more: library.more && !filter.isOn, picking: $picking) }
                else if !library.more { nothing(library) }
            }
        }
        .scrollDismissesKeyboard(.immediately)
        // One page after the other, until all of it can be looked through.
        .task(id: Wanted(all: filter.isOn && library.more, have: library.items.count)) {
            if filter.isOn, library.more { core.send(.moreOfLibrary) }
        }
        .refreshable { core.refresh() }
        .overlay(alignment: .bottom) {
            if let picking {
                LibraryPickingBar(titles: shown, picking: Binding { self.picking ?? picking } set: { self.picking = $0 }) { pick(false) }
                    .transition(reducesMotion ? .fade : .move(edge: .bottom).combined(with: .opacity))
            }
        }
        .overlay { if let reel { ReelPage(reel: reel) { self.reel = nil }.transition(.opacity) } }
        .animation(.easeOut(duration: 0.18), value: reel == nil)
        #if DEBUG
        .onAppear { Showcase.reel = { reel = Reel(filter.of(core.library.items)) } }
        #endif
        .onChange(of: shown.map(\.id)) { picking?.keep(only: shown) }
        .onChange(of: library.items.isEmpty) { if library.items.isEmpty { picking = nil } }
        .onAppear { if core.library.sort == nil { core.send(.openLibrary(type: nil, sort: nil)) } }
        .onChange(of: library.items.isEmpty) { _, isEmpty in
            // The last one of its type is gone.
            if isEmpty, core.library.type != nil { core.send(.openLibrary(type: nil, sort: core.library.sort)) }
        }
    }

    private func pick(_ isOn: Bool) {
        isFocused = false
        withAnimation(Motion.page(reduced: reducesMotion)) { picking = isOn ? LibraryPicking() : nil }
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
            if library.types.count > 1 {
                ForEach(library.types, id: \.self) { type in
                    Chip(text: type.map(TypeName.of) ?? tr("All"), isOn: type == library.type) {
                        core.send(.openLibrary(type: type, sort: library.sort))
                    }
                }
                Color.clear.frame(width: 8, height: 1)
            }
            ForEach(LibraryFilter.Seen.allCases, id: \.self) { seen in
                Chip(text: tr(known: seen.rawValue), isOn: filter.seen == seen) { filter.seen = filter.seen == seen ? nil : seen }.id(seen)
            }
            // From what the chips and the search leave.
            let open = Reel(filter.of(library.items))
            if picking == nil, open.titles.count >= 3 {
                Color.clear.frame(width: 8, height: 1)
                Chip(text: tr("What shall I watch?"), isOn: false) { places.openDeck() }
                Chip(text: tr("Pick for me"), isOn: false) {
                    isFocused = false
                    reel = open
                }
                    .accessibilityHint("Picks a title you haven’t watched yet")
            }
        }
    }

    /// Nothing in the library fits.
    private func nothing(_ library: Library) -> some View {
        let words = filter.words
        return Notice(icon: .search, title: words.isEmpty ? tr("Nothing here") : tr("Not in your library"),
                      text: words.isEmpty ? filter.seen == .watched ? tr("You haven’t watched any of these yet.") : tr("You have watched all of these.") : tr("Nothing you kept has “\(words)” in its name.")) {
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
        Notice(icon: .library, title: tr("Nothing saved yet"),
               text: Device.isClicked ? tr("Click the plus on any film or series and it waits for you here, on every device you sign in on.")
                   : tr("Tap the plus on any film or series and it waits for you here, on every device you sign in on."),
               scene: EmptyScene(icon: .library, posters: HomeShelf.shared.posters)) {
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
            // Long words have no room beside the page's name on an iPhone.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 6) {
                    Text(library.sort?.name ?? tr("Order")).lettering(15, .semibold).lineLimit(1)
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
        .accessibilityValue(library.sort?.name ?? "")
    }
}

private struct KeptGrid: View {
    let items: [KeptTitle]
    let more: Bool
    @Binding var picking: LibraryPicking?
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let grid = PosterGrid(measures, theme)
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(grid.poster.width), spacing: grid.gap, alignment: .top), count: grid.columns),
                  alignment: .leading, spacing: theme.gap) {
            ForEach(items) { title in
                if let picking {
                    PickedPoster(title: title, size: grid.poster, isPicked: picking.ids.contains(title.id)) { self.picking?.tap(title.id) }
                } else {
                    KeptPoster(title: title, size: grid.poster)
                }
            }
            if more { Color.clear.frame(height: 1).onAppear { core.send(.moreOfLibrary) }.id(items.count).accessibilityHidden(true) }
        }
        .padding(.horizontal, measures.margin)
    }
}

/// A title of the viewer's with how far they are.
struct KeptPoster: View {
    let title: KeptTitle
    let size: CGSize
    /// Before it opens.
    var onOpen: () -> Void = {}
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme

    var body: some View {
        let isForgotten = Keeping.shared.forgetting == title.id
        TitleCard(title: TitleRef(title), preview: Poster(title), onOpen: onOpen, art: { TitlePicture(title: TitleRef(title), size: size) }) {
            PosterView(title: TitleRef(title), size: size, hasLine: true, part: title.isBegun && !isForgotten ? title.progress : nil)
                .overlay(alignment: .top) { KeptMarks(title: title).frame(width: size.width, height: size.height) }
        }
            .titleMenu(Poster(title), forget: title.progress > 0 && !isForgotten ? { forget() } : nil, isKept: true)
            .accessibilityValue(title.spokenPlace)
            .accessibilityActions {
                if title.progress > 0 { Button("Start from the beginning next time", action: forget) }
                Button("Remove from library") { Keeping.shared.remove(listed, with: core) }
            }
    }

    private func forget() { Keeping.shared.forget(listed, with: core) }

    private var listed: Listed { Listed(TitleRef(title), shape: title.shape) }
}

/// The same while titles are picked.
private struct PickedPoster: View {
    let title: KeptTitle
    let size: CGSize
    let isPicked: Bool
    let tap: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        Button(action: tap) {
            PosterView(title: TitleRef(title), size: size, hasLine: true, part: title.isBegun ? title.progress : nil)
                .overlay(alignment: .top) {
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
                }
                .scaleEffect(isPicked && !reducesMotion ? 0.95 : 1)
                .animation(Motion.quick(reduced: reducesMotion), value: isPicked)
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
    @Environment(\.theme) private var theme

    var body: some View {
        ZStack {
            if let words = title.news {
                PosterBadge(text: words)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
            DoneCheck(isDone: title.isSeen) {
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
