import SwiftUI

/// Films to line up while another one plays: what waits in the library and what is like this one, or whatever the viewer looks for.
struct AddFilmsPanel: View {
    let showing: Showing
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    @Binding var isWriting: Bool
    let touch: () -> Void
    let close: () -> Void
    @State private var text = ""
    @State private var alike: [Poster] = []
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme

    private struct Part: Identifiable {
        var name: String?
        var films: [Poster]
        var id: String { name ?? "" }
    }

    private var words: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
    /// What the core has is what was asked for.
    private var search: Search? { core.search.flatMap { $0.text == words ? $0 : nil } }

    var body: some View {
        let parts = parts, tall = max(180, layout.size.height * 0.5)
        PanelShell(name: tr("Add films to the queue"), layout: layout, isWhole: true, tallest: 600, close: close) {
            PanelBack(tr("Add films"), to: tr("Queue")) { open = .upNext; touch() }.besideClose().asPanelTop()
            // Anything that makes the panel over while the viewer writes takes the field away from them, so it is always here.
            PanelField(text: $text, prompt: tr("Search films"), label: tr("Search films"), isWriting: $isWriting)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(parts) { part in
                        if let name = part.name { PanelHead(name).padding(.top, 10) }
                        ForEach(part.films, id: \.key) { film in
                            QueueLine(film: film, isIn: showing.waiting.holds(film.id)) { showing.waiting.toggle(TitleRef(film)); touch() }
                        }
                    }
                    if parts.isEmpty { Text(lack).lettering(16).foregroundStyle(theme.muted).frame(maxWidth: .infinity, minHeight: 60, alignment: .leading) }
                }
                .besideScrollBar()
            }
            .barAtTheEdge()
            .scrollBounceBehavior(.basedOnSize)
            .scrollDismissesKeyboard(.interactively)
            .frame(height: layout.panel == .sheet ? tall : nil)
        }
        .task(id: words) {
            guard !words.isEmpty, core.search?.text != words else { return }
            // Waits for a pause in the typing.
            do { try await Task.sleep(for: .milliseconds(300)) } catch { return }
            core.send(.search(text: words))
        }
        .task(id: showing.details == nil) {
            guard let title = showing.title, let details = showing.details else { return }
            let found = await AlikeLibrary.shared.titles(like: AlikeTitle(title, details), orAmong: core.board.flatMap(\.items))
            if !Task.isCancelled { alike = MoreLikeThis.shown(found, seen: core.seenTitles) }
        }
        // The page of Search asks again for its own words once it is on screen.
        .onDisappear { if core.search != nil { core.send(.closeSearch) } }
    }

    private var parts: [Part] {
        if !words.isEmpty {
            let found = Self.films(search?.rows.flatMap(\.items) ?? [], without: showing.title?.id)
            return found.isEmpty ? [] : [Part(films: found)]
        }
        let library = Self.films(core.toWatch.map(Poster.init), without: showing.title?.id), kept = Set(library.map(\.id))
        return [Part(name: tr("Waiting in your library"), films: library),
                Part(name: tr("More like this"), films: Self.films(alike, without: showing.title?.id).filter { !kept.contains($0.id) })].filter { !$0.films.isEmpty }
    }

    private var lack: String {
        if words.isEmpty { return tr("Search for a film to add it.") }
        guard let search, search.state != .loading, search.state != .waiting else { return tr("Searching") }
        return tr("Nothing found")
    }

    /// Each only once, and not what plays.
    static func films(_ all: [Poster], without playing: String?) -> [Poster] {
        Array(all.filter { FilmQueue.takes(type: $0.type) && $0.id != playing }.unique.prefix(40))
    }
}

/// A film that a tap puts into the queue, or takes out of it.
private struct QueueLine: View {
    let film: Poster
    let isIn: Bool
    let tap: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: tap) {
            HStack(spacing: 13) {
                TitlePicture(title: TitleRef(film), size: CGSize(width: 38, height: 57), shape: .smallStill, writesName: false)
                VStack(alignment: .leading, spacing: 2) {
                    Text(film.name).lettering(16, .medium).lineLimit(2)
                    if let year = film.release, !year.isEmpty { Text(year).lettering(14).foregroundStyle(theme.muted) }
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                IconView(isIn ? .check : .plus, size: 22).foregroundStyle(isIn ? theme.ink : theme.text)
            }
            .padding(.vertical, 5)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityElement(children: .combine)
        .accessibilityHint(isIn ? tr("Removes it from your queue") : tr("Add to queue"))
        .accessibilityAddTraits(isIn ? [.isButton, .isSelected] : .isButton)
    }
}
