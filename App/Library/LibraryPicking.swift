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

    /// From so many on it is asked first. Fewer come back with a tap on Undo.
    static let asked = 11

    /// The page shows it when a few titles go or come. A new list isn't such a change.
    static func isSmall(from old: [String], to new: [String]) -> Bool {
        guard abs(old.count - new.count) <= 12 else { return false }
        return (1...12).contains(Set(old).symmetricDifference(new).count)
    }
}

/// What can be done with them, over the lower edge of the page.
struct LibraryPickingBar: View {
    /// Everything on the page.
    let titles: [KeptTitle]
    /// All of the library is there, and not only its first pages.
    let isWhole: Bool
    /// The keys belong to the search field.
    let isTyping: Bool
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
            Button(picking.hasAll(of: titles) ? tr("None") : tr("All")) { picking.tapAll(of: titles) }.buttonStyle(style).disabled(!isWhole)
                .keyboardShortcut(isTyping ? nil : KeyboardShortcut("a", modifiers: .command))
            Spacer(minLength: 0)
            Text(picked.isEmpty ? tr("Pick titles") : tr("\(count: picked.count) picked")).lettering(15, .semibold).foregroundStyle(theme.muted)
                .lineLimit(1).minimumScaleFactor(0.7)
                .contentTransition(reducesMotion ? .identity : .numericText())
            Spacer(minLength: 0)
            if core.givesSources {
                IconButton(tr("Add to queue"), .rows) { queue(films) }.disabled(films.isEmpty).opacity(films.isEmpty ? 0.35 : 1)
            }
            IconButton(areSeen ? tr("Mark as not watched") : tr("Mark as watched"), areSeen ? .eyeoff : .eye) { mark(films, areSeen) }.disabled(films.isEmpty)
                .opacity(films.isEmpty ? 0.35 : 1)
            Button("Remove") { leave(picked) }
                .buttonStyle(style).disabled(picked.isEmpty).accessibilityLabel("Remove from library")
                .hears(isTyping || picked.isEmpty ? nil : KeyboardShortcut(.delete, modifiers: [])) { leave(picked) }
        }
        .background {
            // The heading has the button for it.
            HiddenKey(isTyping ? nil : .cancelAction, act: isDone)
        }
        .foregroundStyle(theme.text)
        .padding(.horizontal, 10).padding(.vertical, 6)
        .background(theme.sheet, in: shape)
        .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
        .frame(maxWidth: 460)
        .padding(.horizontal, measures.margin)
        .padding(.bottom, measures.hasTopBar ? 24 : Measures.bar + measures.barBelow + 12)
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .confirmationDialog(tr("Remove \(tr("\(count: picked.count) titles")) from your library?"), isPresented: $asks, titleVisibility: .visible) {
            Button("Remove", role: .destructive) { remove(picked) }
            Button("Cancel", role: .cancel) {}
        }
    }

    private var style: ThemeButtonStyle { ThemeButtonStyle(look: .quiet, height: 40, padding: 16) }

    private func leave(_ picked: [KeptTitle]) { if picked.count >= LibraryPicking.asked { asks = true } else { remove(picked) } }

    // The note comes into the place of this bar.

    private func remove(_ titles: [KeptTitle]) {
        isDone()
        Keeping.shared.remove(titles.map { listed($0) }, with: core)
    }

    private func mark(_ films: [KeptTitle], _ areSeen: Bool) {
        isDone()
        Keeping.shared.mark(films.map { listed($0) }, watched: !areSeen, with: core)
    }

    private func queue(_ films: [KeptTitle]) {
        isDone()
        Keeping.shared.queue(films.map { TitleRef($0) }, with: core)
    }

    private func listed(_ title: KeptTitle) -> Listed { Listed(TitleRef(title), shape: title.shape) }
}
