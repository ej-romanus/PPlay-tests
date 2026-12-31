import SwiftUI

/// Finds films, series and people in the add-ons. Before anything is typed it offers something to look around in.
struct SearchPage: View {
    let isOnScreen: Bool

    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(Stage.self) private var stage
    @Environment(RecentLinks.self) private var links
    @Environment(\.measures) private var measures
    @State private var text = ""
    @State private var recents = RecentSearches()
    @State private var ideas: SearchIdeas.Found?
    /// The viewer's own titles, read when they begin to type.
    @State private var known: KnownTitles?
    /// The last time this page was called for that was answered with the keyboard.
    @State private var answered = -1
    @FocusState private var isFocused: Bool

    private struct Wish: Equatable {
        var isOnScreen: Bool
        var words: String?
        /// What the core has searched for.
        var found: String?
    }

    var body: some View {
        let typed = Typed(text)
        NamedPage(name: tr("Search"), limit: measures.grid) {
            SearchField(text: $text, isFocused: $isFocused, submit: submit).padding(.horizontal, measures.margin)
            switch typed {
            case .nothing:
                SearchIdeas(isOnScreen: isOnScreen, recents: recents, found: $ideas) {
                    text = $0
                    isFocused = false
                }
            case .words(let words):
                SearchResults(words: words, yours: known?.fitting(words) ?? [], instead: ideas?.discover.items ?? [], knownNames: known?.names ?? [],
                              search: { text = $0 }) { recents.add(words) }
            case .link(let isMagnet): LinkFound(isMagnet: isMagnet, play: play)
            case .badLink(let why):
                Message(icon: .link, title: tr("This link can’t be opened"), text: why).padding(.horizontal, measures.margin)
            }
        }
        .scrollDismissesKeyboard(.immediately)
        .task(id: Wish(isOnScreen: isOnScreen, words: typed.words, found: core.search?.text)) { await ask(typed.words) }
        .task(id: isOnScreen && typed.words != nil && core.phase == .ready) {
            guard isOnScreen, typed.words != nil, let titles = await core.known() else { return }
            known = await KnownTitles.of(titles)
        }
        .task(id: places.searchCalls) {
            // The page has to be there before its field can have the focus.
            try? await Task.sleep(for: .milliseconds(60))
            guard !Task.isCancelled, answered != places.searchCalls, places.isAtStart(of: .search) else { return }
            answered = places.searchCalls
            if text.isEmpty { isFocused = true }
        }
        .onChange(of: places.searchText, initial: true) {
            guard let wanted = places.searchText else { return }
            places.searchText = nil
            text = wanted
        }
    }

    /// Waits for a pause in the typing.
    private func ask(_ words: String?) async {
        guard isOnScreen else { return }
        guard let words else {
            if core.search != nil { core.send(.closeSearch) }
            return
        }
        guard core.search?.text != words else { return }
        do { try await Task.sleep(for: .milliseconds(300)) } catch { return }
        core.send(.search(text: words))
    }

    private func submit() {
        switch Typed(text) {
        case .link: play()
        case .words(let words): recents.add(words)
        case .nothing, .badLink: break
        }
    }

    private func play() {
        guard let item = links.item(for: text) else { return }
        text = ""
        isFocused = false
        stage.play(item, from: links)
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
