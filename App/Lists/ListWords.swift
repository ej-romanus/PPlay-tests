import Foundation

/// What someone types who looks for a list, and how well a list's name fits it.
enum ListWords {
    /// Sites that people have lists on, as they are typed.
    private static let sites = ["letterboxd", "letterbox", "imdb", "trakt", "metacritic", "mdblist", "tspdt", "rotten tomatoes", "sight and sound"]
    /// "List" in the languages that PPlay has. "Liste" is one in German and several in Italian, and counts as one.
    private static let one: Set<String> = ["list", "lista", "liste", "listesi", "список"]
    private static let many: Set<String> = ["lists", "listas", "listes", "listen", "listeleri", "списки"]
    /// Languages without gaps between their words.
    private static let inside = ["リスト", "一覧", "목록", "리스트", "片单", "榜单"]
    private static let ranks: Set<String> = ["top", "best", "greatest", "ranked", "must"]
    /// Say that a list is meant, or what is in it, and are seldom in its name.
    private static let fillers: Set<String> = ["the", "a", "an", "of", "about", "with", "for", "on", "from", "by", "in", "all", "show", "me", "find", "public", "list", "lists"]
    private static let kinds: Set<String> = ["film", "films", "movie", "movies", "series", "show", "shows", "tv"]

    /// Its words without capitals, accents and signs.
    static func plain(_ text: String) -> [String] {
        text.filter { $0 != "'" && $0 != "’" }.split { !$0.isLetter && !$0.isNumber }.map { FilmName.plain(String($0)) }
    }

    /// These words can hardly be a film's name: they have a site in them, "top 100", "lists", or "list" beside what one can describe.
    static func asks(_ text: String, year: Int = Calendar.current.component(.year, from: .now)) -> Bool {
        let words = plain(text), all = " " + words.joined(separator: " ") + " "
        if sites.contains(where: { all.contains(" \($0) ") }) { return true }
        if let top = words.firstIndex(where: { $0 == "top" || $0 == "топ" }), let number = words.dropFirst(top + 1).first.flatMap({ Int($0) }), 10...5000 ~= number { return true }
        guard words.count > 1 || words.contains(where: { word in inside.contains(where: word.contains) }) else { return false }
        if words.contains(where: many.contains) || inside.contains(where: all.contains) { return true }
        guard let place = words.firstIndex(where: one.contains) else { return false }
        if ["of", "about", "with"].contains(words.dropFirst(place + 1).first), words.count > place + 2 { return true }
        let rest = words.filter { !one.contains($0) && !fillers.contains($0) }
        guard !rest.isEmpty else { return false }
        return rest.contains { ranks.contains($0) || Int($0) != nil } || Wished(rest.joined(separator: " "), year: year) != nil
    }

    static func hasLetterboxd(_ text: String) -> Bool { plain(text).contains { $0 == "letterboxd" || $0 == "letterbox" } }

    /// What to ask for: the words as they are, and if nobody has a list called that, without those that only say that one is wanted.
    static func questions(_ text: String) -> [String] {
        let words = text.split(whereSeparator: \.isWhitespace).map(String.init), first = words.joined(separator: " ")
        func without(_ words: [String], _ others: Set<String>...) -> [String] { words.filter { word in !others.contains { $0.contains(FilmName.plain(word)) } } }
        var rest = without(words, fillers, one, many)
        // Whose top 250 it is matters. For everything else a list only seldom has the site in its name.
        let isRanked = rest.contains { ranks.contains(FilmName.plain($0)) }
        let bare = without(rest, Set(sites), kinds)
        if !isRanked, !bare.isEmpty { rest = bare }
        let second = rest.joined(separator: " ")
        return second.isEmpty || second.caseInsensitiveCompare(first) == .orderedSame ? [first] : [first, second]
    }

    /// Looks for lists by what they are about, on Letterboxd's own page.
    static func letterboxdSearch(_ text: String) -> URL? {
        let words = text.split(whereSeparator: \.isWhitespace).map(String.init)
            .filter { !one.contains(FilmName.plain($0)) && !many.contains(FilmName.plain($0)) && !hasLetterboxd($0) }
        let plain = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-_"))
        let written = words.compactMap { $0.addingPercentEncoding(withAllowedCharacters: plain) }.filter { !$0.isEmpty }.joined(separator: "+")
        return URL(string: written.isEmpty ? "https://letterboxd.com/lists/" : "https://letterboxd.com/search/lists/\(written)/")
    }

    // MARK: Names

    enum Fit: Int { case none, words, beginning, whole }

    /// "Movies" and "the" make no difference: "imdb top 250" is all of "IMDb Top 250 Movies". Nor does what only says that a list is wanted.
    static func fit(_ name: String, _ typed: String) -> Fit {
        let small: Set<String> = ["the", "a", "an", "list", "lists"]
        func without(_ words: [String], _ others: Set<String>) -> [String]? { let rest = words.filter { !others.contains($0) }; return rest.isEmpty ? nil : rest }
        func meant(_ words: [String]) -> [String] { without(words, small.union(kinds)) ?? without(words, small) ?? words }
        let name = meant(plain(name)), words = plain(typed)
        let fits = [meant(words), meant(without(words, fillers) ?? words)].map { typed -> Fit in
            guard !typed.isEmpty else { return .none }
            if name == typed { return .whole }
            if name.starts(with: typed.dropLast()), name.dropFirst(typed.count - 1).first?.hasPrefix(typed[typed.count - 1]) == true { return .beginning }
            return typed.allSatisfy { word in name.contains { $0.hasPrefix(word) } } ? .words : .none
        }
        return fits.max { $0.rawValue < $1.rawValue } ?? .none
    }

    // MARK: Addresses

    enum Linked: Equatable {
        case list(TitleList)
        /// One of a site that lets nobody read its lists.
        case closed(String)
    }

    /// The list that an address leads to, with or without "https://".
    static func linked(_ text: String) -> Linked? {
        let text = text.lowercased().hasPrefix("http") ? text : "https://" + text
        guard let address = URL(string: text), ["http", "https"].contains(address.scheme?.lowercased()), var host = address.host()?.lowercased() else { return nil }
        if let short = ["www.", "m."].first(where: host.hasPrefix) { host.removeFirst(short.count) }
        let parts = address.path().split(separator: "/").map { $0.lowercased() }
        switch host {
        case "mdblist.com":
            guard parts.count >= 3, parts[0] == "lists", parts[1...2].allSatisfy({ $0.wholeMatch(of: #/[a-z0-9_-][a-z0-9_.-]{0,254}/#) != nil }) else { return nil }
            return .list(TitleList(owner: parts[1], slug: parts[2]))
        case "letterboxd.com": return parts.count >= 3 && parts[1] == "list" ? .closed("Letterboxd") : nil
        case "imdb.com":
            // Also "imdb.com/de/list/ls012345678/".
            let parts = parts.first.map { $0.count == 2 || $0.contains("-") } == true ? Array(parts.dropFirst()) : parts
            return parts.count >= 2 && ["list", "chart"].contains(parts[0]) ? .closed("IMDb") : nil
        default: return nil
        }
    }
}
