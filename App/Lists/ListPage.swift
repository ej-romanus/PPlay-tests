import SwiftUI

/// Everything in a public list, in its own order or by what a site thinks of it.
struct ListPage: View {
    let isOnScreen: Bool
    @State private var list: TitleList
    @State private var reader: ListReader
    /// `nil` until the viewer chose one.
    @State private var chosen: TitleList.Kind?
    @State private var order = ListOrder.own
    @State private var hidesSeen = false
    @State private var tries = 0
    /// Of the first poster, for the top of the page.
    @State private var tint: Tone?
    @Environment(Look.self) private var look
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    init(list: TitleList, isOnScreen: Bool) {
        self.isOnScreen = isOnScreen
        _list = State(initialValue: list)
        _reader = State(initialValue: ListReader())
    }

    private struct Lit: Equatable {
        var isOnScreen: Bool
        var tint: Tone?
    }

    private struct Turn: Equatable {
        var isOnScreen: Bool
        var isOffline: Bool
        var wish: ListReader.Wish
        var tries: Int
    }

    /// A title with its place in the list, which it keeps when others are hidden.
    struct Line: Identifiable {
        var place: Int
        var title: ListedTitle
        var id: String { title.id }
    }

    private var kind: TitleList.Kind { chosen ?? list.kinds.first ?? .films }
    private var wish: ListReader.Wish { ListReader.Wish(path: list.path, kind: kind, order: order) }
    /// MDBList has lists of one kind and of both, and hasn't always counted them.
    private var kinds: [TitleList.Kind] { TitleList.Kind.allCases.filter(list.kinds.contains) }
    private var isNumbered: Bool { if case .rated = order { true } else { order == .own && list.isRanked } }

    var body: some View {
        let first = reader.titles.first?.poster.poster ?? list.posters?.first, tint = tint ?? Pictures.shared.knownTint(of: first)
        NamedPage(name: list.name, goBack: { places.goBack() }, limit: measures.grid, glows: true) {
            head
            choices
            content
        }
        .themed(tint: tint)
        .onChange(of: Lit(isOnScreen: isOnScreen, tint: tint), initial: true) { _, lit in if lit.isOnScreen { look.tint = lit.tint } }
        .task(id: first) {
            // Another order has another first poster, but the page keeps its colour.
            guard self.tint == nil, let first else { return }
            let found = await Pictures.shared.tint(of: first)
            if !Task.isCancelled { withAnimation(Motion.page(reduced: reducesMotion)) { self.tint = found } }
        }
        .task(id: Turn(isOnScreen: isOnScreen, isOffline: core.isOffline, wish: wish, tries: tries)) { await read() }
    }

    private func read() async {
        guard isOnScreen else { return }
        if list.size == nil, let known = try? await ListFinder().about(list), !Task.isCancelled {
            // This goes on from the start when it changes the address.
            let isOther = known.path != list.path
            list = known
            if isOther { return }
        }
        await reader.open(wish)
        // It only has the other kind, and nobody had counted.
        if !Task.isCancelled, reader.state == .empty, chosen == nil, let other = list.kinds.first(where: { $0 != kind }) { chosen = other }
    }

    // MARK: Above the titles

    /// Once all of them are here, they are counted. Some can't be opened.
    private var facts: String {
        var known = list
        if reader.state == .showing, !reader.hasMore, kinds.count == 1 { (known.films, known.series, known.count) = (nil, nil, reader.titles.count) }
        return known.facts.joined(separator: " · ")
    }

    private var head: some View {
        VStack(alignment: .leading, spacing: 8) {
            if !facts.isEmpty { Text(facts).lettering(15, .semibold).foregroundStyle(theme.muted) }
            if let about = list.about { Synopsis(text: about, size: 16, lines: 3, opensAside: false).frame(maxWidth: 720) }
        }
        .padding(.horizontal, measures.margin)
        .padding(.top, -8)
    }

    private var choices: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                keep
                if kinds.count > 1 { ListMenu(what: tr("Kind"), options: kinds, name: { TypeName.of($0.type) }, choice: Binding { kind } set: { chosen = $0 }) }
                ListMenu(what: tr("Order"), options: ListOrder.all(isAnime: list.isAnime), name: \.label, choice: $order)
                Chip(text: tr("Hide what I’ve seen"), isOn: hidesSeen) { hidesSeen.toggle() }
            }
        }
        .scrollIndicators(.hidden)
        .contentMargins(.horizontal, measures.margin, for: .scrollContent)
        .scrollClipDisabled()
        .showsArrows(32)
    }

    private var keep: some View {
        let isKept = KeptLists.shared.holds(list)
        return Button {
            var kept = list
            // Its card on Search's first page has pictures too.
            if kept.posters == nil { kept.posters = reader.titles.prefix(3).compactMap(\.poster.poster) }
            KeptLists.shared.toggle(kept)
        } label: {
            ChipFace(text: isKept ? tr("Kept", "list") : tr("Keep this list"), icon: isKept ? .check : .library, tone: theme.ink)
        }
        .buttonStyle(.press)
        .feels(.done, when: isKept) { !$0 && $1 }
        .accessibilityLabel("Keep this list")
        .accessibilityHint("It then stands on the first page of Search")
        .accessibilityAddTraits(isKept ? .isSelected : [])
    }

    // MARK: The titles

    @ViewBuilder private var content: some View {
        switch reader.state {
        case .loading: grid(nil)
        case .showing:
            let lines = lines
            if lines.isEmpty, !reader.hasMore {
                notice(.check, tr("You’ve seen all of them"), tr("Nothing is left in this list that you haven’t watched.")) {
                    Button("Show everything") { hidesSeen = false }.buttonStyle(.theme(.main, height: 50, fills: true))
                }
            } else {
                grid(lines)
                if reader.isStuck {
                    Button("Try again") { Task { await reader.more() } }.buttonStyle(.theme(.quiet, height: 48)).frame(maxWidth: .infinity)
                }
            }
        case .empty: notice(.film, tr("Nothing here"), tr("This list has nothing that PPlay can open.")) {}
        case .failed(let why): lack(why)
        }
    }

    private var lines: [Line] {
        let all = reader.titles.enumerated().map { Line(place: $0 + 1, title: $1) }
        guard hidesSeen else { return all }
        let seen = core.seenTitles
        return all.filter { !seen.contains($0.title.poster) }
    }

    private func grid(_ lines: [Line]?) -> some View {
        ListGrid(lines: lines, order: order, isNumbered: isNumbered, count: reader.titles.count, hasMore: reader.hasMore && !reader.isStuck) { Task { await reader.more() } }
    }

    @ViewBuilder private func lack(_ why: MDBList.Failure) -> some View {
        switch why {
        case .noKey:
            notice(.list, tr("This list needs a key"), tr("Lists from Letterboxd, IMDb and others come with a free key from MDBList.")) { toKey(tr("Add a key")) }
        case .refused:
            notice(.info, tr("MDBList doesn’t accept your key"), tr("Copy it again from your page there.")) { toKey(tr("Open Ratings")) }
        case .usedUp:
            notice(.clock, tr("MDBList has no more answers for today"), tr("Your key has only so many questions a day. This list opens again tomorrow.")) { again }
        case .unreachable:
            notice(core.isOffline ? .cloud : .refresh, core.isOffline ? tr("You’re offline") : tr("This list didn’t load"),
                   core.isOffline ? tr("It comes in as soon as you’re online again.") : tr("MDBList may be busy, or your connection may be weak.")) { again }
        }
    }

    private func toKey(_ name: String) -> some View { Button(name) { places.open(.ratings) }.buttonStyle(.theme(.main, height: 50, fills: true)) }
    private var again: some View { Button("Try again") { tries += 1 }.buttonStyle(.theme(.main, height: 50, fills: true)) }

    private func notice(_ icon: Icon, _ title: String, _ text: String, @ViewBuilder buttons: () -> some View) -> some View {
        Notice(icon: icon, title: title, text: text, buttons: buttons).padding(.horizontal, 24).padding(.top, 40)
    }
}

/// One of a few, in a menu.
struct ListMenu<Value: Hashable>: View {
    let what: String
    let options: [Value]
    let name: (Value) -> String
    @Binding var choice: Value

    var body: some View {
        Menu {
            Picker(what, selection: $choice) { ForEach(options, id: \.self) { Text(name($0)).tag($0) } }.pickerStyle(.inline)
        } label: {
            ChipFace(text: name(choice), opens: true)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel(what)
        .accessibilityValue(name(choice))
    }
}

private struct ListGrid: View {
    /// `nil` while they are on their way.
    let lines: [ListPage.Line]?
    let order: ListOrder
    let isNumbered: Bool
    /// So many have come, also those that are hidden.
    let count: Int
    let hasMore: Bool
    let more: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    /// Something stands under every poster.
    private var hasNotes: Bool { isNumbered || order == .newest }

    var body: some View {
        let grid = PosterGrid(measures, theme)
        // The next ones are asked for two lines before the end.
        let mark = hasMore ? lines.flatMap { $0.dropLast(grid.columns * 2).last ?? $0.last }?.id : nil
        HandsOver(isHere: lines != nil) {
            rows(grid) {
                ForEach(lines ?? []) { line in
                    card(line, grid.poster).onAppear { if line.id == mark { more() } }
                }
                if hasMore { Color.clear.frame(height: 1).onAppear(perform: more).accessibilityHidden(true).id(count) }
            }
        } blank: {
            rows(grid) {
                ForEach(0..<grid.columns * 4, id: \.self) { place in
                    VStack(alignment: .leading, spacing: 6) {
                        PosterView(title: nil, size: grid.poster).breathes(place % grid.columns)
                        if hasNotes { Text(verbatim: " ").lettering(14, .semibold) }
                    }
                }
            }
        }
        .padding(.horizontal, measures.margin)
        .accessibilityElement(children: lines == nil ? .ignore : .contain)
        .accessibilityLabel(lines == nil ? tr("Loading") : "")
    }

    private func card(_ line: ListPage.Line, _ size: CGSize) -> some View {
        let poster = line.title.poster, title = TitleRef(poster), note = order.note(line.title)
        return TitleCard(title: title, preview: poster, art: { TitlePicture(title: title, size: size) }) {
            VStack(alignment: .leading, spacing: 6) {
                PosterView(title: title, size: size)
                if hasNotes {
                    HStack(spacing: 7) {
                        if isNumbered { Text(verbatim: "\(line.place)").foregroundStyle(theme.text) }
                        Text(verbatim: note ?? " ").foregroundStyle(theme.muted)
                    }
                    .lettering(14, .semibold).lineLimit(1)
                }
            }
        }
        .accessibilityLabel(spoken(line, note))
        .titleMenu(poster)
    }

    private func spoken(_ line: ListPage.Line, _ note: String?) -> String {
        let name = isNumbered ? tr("Number \(line.place), \(line.title.name)") : line.title.name
        guard let note else { return name }
        if case .rated(let rater) = order { return [name, "\(rater.name) \(note)"].joined(separator: ", ") }
        return [name, note].joined(separator: ", ")
    }

    private func rows(_ grid: PosterGrid, @ViewBuilder _ content: () -> some View) -> some View {
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(grid.poster.width), spacing: grid.gap, alignment: .top), count: grid.columns),
                  alignment: .leading, spacing: theme.gap, content: content)
    }
}
