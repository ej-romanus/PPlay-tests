import Foundation

/// What the viewer looks for in their library. The core knows only types and orders, so this is done here.
struct LibraryFilter: Equatable {
    enum Seen: String, CaseIterable { case notWatched = "Not watched", watched = "Watched" }

    var text = ""
    /// `nil` for both.
    var seen: Seen?

    var words: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
    /// The whole library has to be here for it, and not only the first pages.
    var isOn: Bool { !words.isEmpty || seen != nil }

    /// Every word has to be in the name, in any order and with or without its accents.
    func of(_ titles: [KeptTitle]) -> [KeptTitle] {
        guard isOn else { return titles }
        let words = words.split(whereSeparator: \.isWhitespace)
        return titles.filter { title in
            (seen == nil || title.watched == (seen == .watched)) && words.allSatisfy { title.name.localizedStandardContains($0) }
        }
    }
}
