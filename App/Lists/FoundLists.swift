import SwiftUI

/// The public lists and those of the viewer's add-ons that have these words in their name, below the titles that were found. Above them when the
/// words ask for a list and no title is called that.
struct FoundLists<Titles: View>: View {
    let words: String
    /// One of them was opened.
    let onOpen: () -> Void
    @ViewBuilder let titles: Titles

    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    /// `nil` until it was looked for.
    @State private var hasKey: Bool?
    @State private var found: Found?

    private struct Found {
        var words: String
        var addons: [AddonList] = []
        var lists: [TitleList] = []
        /// MDBList has answered, or there is no key to ask it with.
        var isSure = false
        var isEmpty: Bool { addons.isEmpty && lists.isEmpty }
    }

    private struct Wish: Equatable {
        var words: String
        /// Whoever comes back from Settings may have a key by now.
        var isHere: Bool
    }

    var body: some View {
        // A question has its answer among the titles, and says itself what needs a key.
        let now = found.flatMap { $0.words == words ? $0 : nil }, asks = ListWords.asks(words) && !isQuestion, isFirst = asks ? !isNamed : hasNothing && now?.isEmpty == false
        // As far apart as everything on the page.
        VStack(alignment: .leading, spacing: 20) {
            if isFirst { row(now, asks: asks) }
            titles.environment(\.hasListsAbove, isFirst && now?.isEmpty == false)
            if !isFirst { row(now, asks: asks) }
        }
        .task(id: Wish(words: words, isHere: places.isAtStart(of: .search))) { await look(asks: asks) }
    }

    @ViewBuilder private func row(_ now: Found?, asks: Bool) -> some View {
        let isWaiting = now == nil && asks && hasKey == true
        if isWaiting || now?.isEmpty == false {
            HomeSection(name: tr("Lists")) {
                HandsOver(isHere: now != nil) { ListStrip(addons: now?.addons ?? [], lists: now?.lists ?? [], onOpen: onOpen) } blank: { BlankLists() }
            }
        }
        if let now {
            if asks, hasKey == false { KeyLine() }
            if ListWords.hasLetterboxd(words) || asks && now.isEmpty && now.isSure { LetterboxdLists(words: words) }
        }
    }

    private var isQuestion: Bool { Question(words, year: Calendar.viewers.component(.year, from: .now)) != nil }

    /// The add-ons have a title that is called exactly this.
    private var isNamed: Bool {
        guard let search = core.search, search.text == words else { return false }
        let typed = ListWords.plain(words)
        return search.rows.contains { $0.items.contains { ListWords.plain($0.name) == typed } }
    }

    private var hasNothing: Bool { core.search?.text == words && core.search?.state == .empty }

    /// Waits until nobody types any more, because an account has only so many questions a day.
    private func look(asks: Bool) async {
        guard places.isAtStart(of: .search), words.count >= 3 else { return }
        let key = await Task.detached { MDBList.shared.hasKey }.value
        guard !Task.isCancelled else { return }
        let isNew = key && hasKey == false
        hasKey = key
        if let found, found.words == words, found.isSure, !isNew { return }
        do { try await Task.sleep(for: .milliseconds(700)) } catch { return }
        var now = Found(words: words, addons: AddonList.fitting(words, in: core.board), isSure: !key)
        if key, let lists = try? await ListFinder().lists(words) { (now.lists, now.isSure) = (lists, true) }
        if !Task.isCancelled { found = now }
    }
}

extension EnvironmentValues {
    /// Lists stand above the titles that a search found.
    @Entry var hasListsAbove = false
}

/// Where the lists of other sites come from.
struct KeyLine: View {
    var text = tr("Lists from Letterboxd, IMDb and others come with a free key from MDBList.")
    var button = tr("Add a key")
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(spacing: 14))
        layout {
            Text(text).lettering(15).foregroundStyle(theme.muted)
                .fixedSize(horizontal: false, vertical: true)
            WordButton(button) { places.open(.ratings) }
        }
        .frame(maxWidth: 640, alignment: .leading)
        .padding(.horizontal, measures.margin)
    }
}

/// Letterboxd lets no app search in its lists, so its own page does.
private struct LetterboxdLists: View {
    let words: String
    @State private var visit: LetterboxdVisit.Purpose?
    @Environment(\.measures) private var measures

    var body: some View {
        Button { visit = .lists(words) } label: {
            HStack(spacing: 10) {
                Image("mark-letterboxd").resizable().scaledToFit().frame(height: 13).accessibilityHidden(true)
                Text("Search Letterboxd’s lists")
            }
        }
        .buttonStyle(.theme(.quiet, height: 44))
        .padding(.horizontal, measures.margin)
        .sheet(item: $visit) { LetterboxdSheet(purpose: $0) }
    }
}

/// The address of a list stands in the field.
struct LinkedList: View {
    let list: TitleList
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Message(icon: .list, title: tr("This is a list"), text: ([list.name] + list.facts).joined(separator: ", "))
            Button { places.push(.list(list)) } label: { Caption(tr("Open the list"), .list) }.buttonStyle(.theme(.main, fills: true))
        }
        .padding(.horizontal, measures.margin)
    }
}

/// On the first page of Search: the lists that the viewer has kept, and what most people like on MDBList.
struct ListIdeas: View {
    let isOnScreen: Bool
    @State private var popular: [TitleList] = []
    @Environment(\.measures) private var measures

    var body: some View {
        let kept = KeptLists.shared.lists
        VStack(alignment: .leading, spacing: measures.rowGap) {
            if !kept.isEmpty { HomeSection(name: tr("Your lists")) { ListStrip(lists: kept) } }
            if !popular.isEmpty { HomeSection(name: tr("Popular lists")) { ListStrip(lists: popular) } }
        }
        .padding(.top, 10)
        .task(id: isOnScreen) {
            guard isOnScreen, popular.isEmpty else { return }
            // Without a key it has none.
            let found = await ListFinder().popular()
            if !Task.isCancelled { popular = found }
        }
    }
}
