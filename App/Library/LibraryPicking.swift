import SwiftUI

/// Several titles of the library that are picked to do one thing with all of them.
struct LibraryPicking: Equatable {
    private(set) var ids: Set<String> = []

    mutating func tap(_ id: String) { if ids.remove(id) == nil { ids.insert(id) } }

    /// What is no longer in the library, or not on the page any more, isn't picked either.
    mutating func keep(only titles: [KeptTitle]) { ids.formIntersection(titles.map(\.id)) }

    func hasAll(of titles: [KeptTitle]) -> Bool { !titles.isEmpty && titles.allSatisfy { ids.contains($0.id) } }

    mutating func tapAll(of titles: [KeptTitle]) { ids = hasAll(of: titles) ? [] : Set(titles.map(\.id)) }

    func picked(of titles: [KeptTitle]) -> [KeptTitle] { titles.filter { ids.contains($0.id) } }

    /// A series is marked on its page, by its episodes.
    static func films(_ titles: [KeptTitle]) -> [KeptTitle] { titles.filter { $0.type == "movie" } }

    /// "Kestrel Station", "2 titles"
    static func names(_ titles: [KeptTitle]) -> String { titles.count == 1 ? titles[0].name : tr("\(count: titles.count) titles") }
}

/// What can be done with them, over the lower edge of the page.
struct LibraryPickingBar: View {
    /// Everything on the page.
    let titles: [KeptTitle]
    @Binding var picking: LibraryPicking
    let isDone: () -> Void

    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var asks = false

    var body: some View {
        let picked = picking.picked(of: titles), films = LibraryPicking.films(picked), shape = RoundedRectangle(cornerRadius: min(theme.corner, 20))
        let areSeen = !films.isEmpty && films.allSatisfy(\.watched)
        HStack(spacing: 4) {
            Button(picking.hasAll(of: titles) ? tr("None") : tr("All")) { picking.tapAll(of: titles) }.buttonStyle(style)
            Spacer(minLength: 0)
            Text(picked.isEmpty ? tr("Pick titles") : tr("\(count: picked.count) picked")).lettering(15, .semibold).foregroundStyle(theme.muted).lineLimit(1)
                .contentTransition(reducesMotion ? .identity : .numericText())
            Spacer(minLength: 0)
            IconButton(areSeen ? tr("Mark not watched") : tr("Mark watched"), areSeen ? .eyeoff : .eye) { mark(films, areSeen) }.disabled(films.isEmpty)
                .opacity(films.isEmpty ? 0.35 : 1)
            Button("Remove") { asks = true }.buttonStyle(style).disabled(picked.isEmpty).accessibilityLabel("Remove from library")
        }
        .foregroundStyle(theme.text)
        .padding(.horizontal, 10).padding(.vertical, 6)
        .background(theme.sheet, in: shape)
        .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
        .frame(maxWidth: 460)
        .padding(.horizontal, measures.margin)
        .padding(.bottom, measures.hasTopBar ? 24 : Measures.bar + measures.barBelow + 12)
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .confirmationDialog(tr("Remove \(LibraryPicking.names(picked)) from your library?"), isPresented: $asks, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                picked.forEach { core.send(.removeFromLibrary(id: $0.id)) }
                isDone()
            }
            Button("Cancel", role: .cancel) {}
        }
    }

    private var style: ThemeButtonStyle { ThemeButtonStyle(look: .quiet, height: 40, padding: 16) }

    private func mark(_ films: [KeptTitle], _ areSeen: Bool) {
        for film in films { core.send(.markFilm(title: Listed(TitleRef(film), shape: film.shape), watched: !areSeen)) }
        isDone()
    }
}
