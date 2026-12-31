import SwiftUI

/// Finds films, series and people: at once among those that PPlay knows by itself, and then in the add-ons. Before anything is typed it
/// offers something to look around in.
struct SearchPage: View {
    let isOnScreen: Bool

    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage
    @Environment(RecentLinks.self) private var links
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var text = ""
    @State private var recents = RecentSearches()
    @State private var ideas: SearchIdeas.Found?
    /// Made anew each time the page comes on screen, because the viewer's own titles are in it.
    @State private var finders: Finders?
    /// For the words in the field, or for those before while these are looked for.
    @State private var found: SearchFound?
    /// Words that nobody is typing any more: a recent search, an example, or Return was pressed. Nothing waits for more of them.
    @State private var settled: String?
    /// Nobody had the first, so the add-ons were asked for the second.
    @State private var corrected: (words: String, name: String)?
    /// Meant as they are.
    @State private var literal: String?
    /// The last time this page was called for that was answered with the keyboard.
    @State private var answered = -1
    @FocusState private var isFocused: Bool

    private struct Finders: Sendable {
        let id = UUID()
        var titles: TitleFinder
        var people: PeopleFinder

        func find(_ words: String) -> SearchFound {
            var found = titles.find(words)
            let (people, isSure) = people.find(words)
            (found.people, found.arePeopleFirst) = (people, isSure && !found.isNamed)
            return found
        }
    }

    private struct Wish: Equatable {
        var isOnScreen: Bool
        var words: String?
        /// What the core has searched for.
        var asked: String?
        var isSettled: Bool
        var corrected: String?
        var finders: UUID?
    }

    var body: some View {
        let typed = Typed(text)
        NamedPage(name: tr("Search"), limit: measures.grid, hasWideAside: isInHead) {
            if isInHead { field.frame(maxWidth: 620) }
        } content: {
            if !isInHead { field.padding(.horizontal, measures.margin) }
            switch typed {
            case .words(let words) where isEnough(words): FoundLists(words: words, onOpen: { recents.add(words) }) { results(words) }
            case .nothing, .words:
                SearchIdeas(isOnScreen: isOnScreen, recents: recents, found: $ideas, search: search)
            case .list(let list): LinkedList(list: list)
            case .addon(let link): AddonLinkFound { look(at: link) }
            case .link(let isMagnet): LinkFound(isMagnet: isMagnet, play: play)
            case .badLink(let why):
                Message(icon: .link, title: tr("This link can’t be opened"), text: why).padding(.horizontal, measures.margin)
            }
        }
        .scrollDismissesKeyboard(.immediately)
        .task(id: Wish(isOnScreen: isOnScreen, words: typed.words, asked: core.search?.text, isSettled: settled != nil && settled == typed.words, corrected: corrected?.name, finders: finders?.id)) {
            await look(for: typed.words)
        }
        .task(id: isOnScreen) { if isOnScreen { await prepare() } }
        .task(id: places.searchCalls) {
            // The page has to be there before its field can have the focus.
            try? await Task.sleep(for: .milliseconds(60))
            guard !Task.isCancelled, answered != places.searchCalls, places.isAtStart(of: .search) else { return }
            answered = places.searchCalls
            guard text.isEmpty || places.searchAgain else { return }
            isFocused = true
            guard !text.isEmpty else { return }
            // All of it is chosen, so that other words take its place.
            try? await Task.sleep(for: .milliseconds(50))
            if !Task.isCancelled, isFocused { Self.chooseAll() }
        }
        .onChange(of: places.searchText, initial: true) {
            guard let wanted = places.searchText else { return }
            places.searchText = nil
            search(wanted)
        }
    }

    /// Beside the page's name where there is room, so that the results begin higher up. It goes by the window alone: a field that moves
    /// while someone types loses the keyboard.
    private var isInHead: Bool { measures.hasTopBar && !textSize.isAccessibilitySize }

    private var field: some View { SearchField(text: $text, isFocused: $isFocused, height: isInHead ? 48 : 52, submit: submit) }

    private func results(_ words: String) -> some View {
        SearchResults(words: words, found: found, finder: finders?.titles, asks: asks(words), isTyped: settled != words, instead: ideas?.discover.items ?? [],
                      corrected: corrected.flatMap { $0.words == words ? $0.name : nil }, search: search,
                      correct: { name in if literal != words { corrected = (words, name) } },
                      keepWords: { (literal, corrected) = (words, nil) }) { name in opened(name, words) }
    }

    /// One letter fits half of everything. It counts when a title is called that, or when the viewer insists.
    private func isEnough(_ words: String) -> Bool {
        SearchName(words).isEnough || settled == words || found.map { $0.words == words && !$0.isEmpty } == true
    }

    private func asks(_ words: String) -> String {
        if let corrected, corrected.words == words { return corrected.name }
        return found.flatMap { $0.words == words ? $0.asks : nil } ?? words
    }

    /// Reads what the device has. That is much, so it happens away from the page.
    private func prepare() async {
        // An add-on's rows are popular too, but some are about anything else.
        var popular: [(poster: Poster, place: Int)] = []
        for items in core.board.map(\.items) + [ideas?.discover.items ?? []] {
            for (place, poster) in items.enumerated() { popular.append((poster, place + 20)) }
        }
        let kept = await core.known() ?? [], people = await Faces.shared.everyone()
        for (title, place) in await PopularLists.shared.known(HomePlan.usual(nil)) { popular.append((title.asPoster, place)) }
        let all = popular
        let made = await Task.detached(priority: .userInitiated) { Finders(titles: TitleFinder(popular: all, kept: kept), people: PeopleFinder(known: people)) }.value
        guard !Task.isCancelled else { return }
        finders = made
        // Back from a title's page: what the viewer sees stays where it is, and their own are up to date.
        guard let words = found?.words else { return }
        let now = await Task.detached(priority: .userInitiated) { made.find(words) }.value
        guard !Task.isCancelled, found?.words == words, let top = found?.top.map(\.id) else { return }
        found?.yours = now.yours.filter { !top.contains($0.id) }
    }

    /// What the device has comes at once, and the add-ons are asked after a pause in the typing.
    private func look(for words: String?) async {
        guard isOnScreen else { return }
        guard let words else {
            (found, settled, corrected, literal) = (nil, nil, nil, nil)
            if core.search != nil { core.send(.closeSearch) }
            return
        }
        guard let finders else { return }
        if found?.words != words {
            let now = await Task.detached(priority: .userInitiated) { finders.find(words) }.value
            guard !Task.isCancelled else { return }
            found = now
        }
        let asks = asks(words)
        guard isEnough(words), core.search?.text != asks else { return }
        if settled != words { do { try await Task.sleep(for: .milliseconds(300)) } catch { return } }
        core.send(.search(text: asks))
    }

    /// For something that nobody typed.
    private func search(_ words: String) {
        text = words
        settled = Typed(words).words
        isFocused = false
    }

    private func submit() {
        switch Typed(text) {
        case .link: play()
        case .words(let words):
            settled = words
            recents.add(words)
        case .list(let list): places.push(.list(list))
        case .addon(let link): look(at: link)
        case .nothing, .badLink: break
        }
    }

    private func opened(_ name: String, _ words: String) {
        let isFound = found.map { found in found.words == words && (found.top.contains { $0.name == name } || found.yours.contains { $0.name == name }) } == true
        recents.opened(name, after: words, fits: isFound || SearchName(name).match(SearchName(words), corrects: true) != nil)
    }

    private func look(at link: String) {
        text = ""
        isFocused = false
        places.addAddon(link)
    }

    private func play() {
        guard let item = links.item(for: text) else { return }
        text = ""
        isFocused = false
        stage.play(item, from: links)
    }

    private static func chooseAll() {
        #if os(iOS)
        UIApplication.shared.sendAction(#selector(UIResponder.selectAll(_:)), to: nil, from: nil, for: nil)
        #else
        NSApp.sendAction(#selector(NSText.selectAll(_:)), to: nil, from: nil)
        #endif
    }
}

/// The link of an add-on stands in the field.
private struct AddonLinkFound: View {
    let look: () -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Message(icon: .puzzle, title: tr("This is an add-on"), text: tr("PPlay looks at it first, and adds it when you say so."))
            Button("Look at it", action: look).buttonStyle(.theme(.main, fills: true))
        }
        .padding(.horizontal, measures.margin)
    }
}

/// A link stands in the field.
private struct LinkFound: View {
    let isMagnet: Bool
    let play: () -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Message(icon: .link, title: isMagnet ? tr("This is a magnet link") : tr("This is a link"),
                    text: isMagnet ? tr("The film comes from other people who have it. They can see your internet address while you watch.")
                        : tr("PPlay can play the video it leads to."))
            Button(action: play) { Caption(tr("Play"), .play) }.buttonStyle(.theme(.main, fills: true))
        }
        .padding(.horizontal, measures.margin)
    }
}
