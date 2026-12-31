import Foundation

/// What the viewer looks for in their library. The core knows only types and orders, so this is done here.
struct LibraryFilter: Equatable {
    /// Every title is in one of them.
    enum Seen: String, CaseIterable { case notStarted = "Not started", started = "Started", watched = "Watched" }

    var text = ""
    /// `nil` for all.
    var seen: Seen?

    var words: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
    /// The whole library has to be here for it, and not only the first pages.
    var isOn: Bool { !words.isEmpty || seen != nil }

    /// - Parameter names: the names of the titles, ready to be compared. While one is missing its words are looked for as they are.
    func of(_ titles: [KeptTitle], names: [String: SearchName] = [:]) -> [KeptTitle] {
        Self.fitting(seen == nil ? titles : titles.filter { $0.seen == seen }, words, names, \.name)
    }

    /// Whole names first, then those that begin like this, then those with the words, and at last those that only have the letters somewhere.
    /// Those that fit as well stay in their order.
    static func fitting<Title>(_ titles: [Title], _ text: String, _ names: [String: SearchName], _ name: (Title) -> String) -> [Title] {
        let typed = SearchName(text), words = text.split(whereSeparator: \.isWhitespace)
        guard !words.isEmpty else { return titles }
        var found: [[Title]] = Array(repeating: [], count: 4)
        for title in titles {
            let name = name(title)
            if !typed.isEmpty, let known = names[name] {
                // One or two letters are in the middle of nearly everything.
                if let fit = known.fit(typed) { found[2 - fit.rawValue].append(title) } else if typed.plain.count > 2, known.plain.contains(typed.plain) { found[3].append(title) }
            } else if words.allSatisfy({ name.localizedStandardContains($0) }) { found[2].append(title) }
        }
        return Array(found.joined())
    }

    /// Takes a moment for thousands, so it doesn't happen on the page.
    /// - Parameter known: those that needn't be read again.
    static func names(_ all: [String], known: [String: SearchName] = [:]) async -> [String: SearchName] {
        await Task.detached(priority: .userInitiated) {
            all.reduce(into: [:]) { names, name in if names[name] == nil { names[name] = known[name] ?? SearchName(name) } }
        }.value
    }
}

extension KeptTitle {
    /// The core counts a series as watched after its first episode, but keeps the viewer's place in it until nothing is left. Of a film that
    /// was watched, only the credits may be left.
    var seen: LibraryFilter.Seen {
        let isOver = type == "movie" && watched && progress >= 0.9
        if newEpisodes > 0 || begun == true, !isOver { return .started }
        return watched ? .watched : .notStarted
    }
}
