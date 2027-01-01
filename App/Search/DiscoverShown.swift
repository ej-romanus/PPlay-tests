import Foundation

// What Discover says, worked out from what the core has.

extension Discover {
    enum Standing { case loading, showing, empty, failed }

    var standing: Standing {
        if !items.isEmpty { return .showing }
        switch state {
        case .waiting, .loading: return .loading
        case .failed: return .failed
        case .ready, .empty: return .empty
        }
    }

    /// The list that is open, such as "Popular films".
    var name: String? {
        catalogues.first(where: \.selected).map { HomeWords.row($0.name, type: types.first(where: \.selected)?.name ?? "") }
    }

    /// With the add-on's name where two have the same.
    func name(of catalogue: Discover.Choice) -> String {
        let name = catalogue.name.isEmpty ? tr("All") : HomeWords.listed(catalogue.name) ?? tr(known: catalogue.name)
        let isAlone = catalogues.filter { $0.name == catalogue.name }.count < 2
        return isAlone ? name : [name, catalogue.addon].compactMap { $0 }.joined(separator: ", ")
    }

    var genres: [Discover.Choice] {
        filters.first { $0.name.lowercased().hasPrefix("genre") }?.options.filter { !$0.name.isEmpty } ?? []
    }
}

extension Discover.Filter {
    /// "Any genre" for the option that stands for all.
    func name(of option: Discover.Choice?) -> String {
        guard let option, !option.name.isEmpty else { return name.lowercased().hasPrefix("genre") ? tr("Any genre") : tr("Any \(tr(known: name.capitalized).inSentence)") }
        return tr(known: option.name)
    }
}

/// The picture behind a genre's name.
struct GenrePicture: Equatable {
    var address: URL
    var isWide: Bool

    /// Finds pictures for the genres that have none yet, out of titles that are known already. No picture is there twice,
    /// and none changes later.
    static func add(to found: [String: GenrePicture], for genres: [String], about: [About], posters: [Poster]) -> [String: GenrePicture] {
        var found = found
        var used = Set(found.values.map(\.address))
        for genre in genres where found[genre] == nil {
            func fits(_ genres: [String]) -> Bool { genres.contains { $0.caseInsensitiveCompare(genre) == .orderedSame } }
            let wide = about.lazy.filter { fits($0.genres) }.compactMap(\.background).first { !used.contains($0) }
            let picture = wide.map { GenrePicture(address: $0, isWide: true) }
                ?? posters.lazy.filter { fits($0.genres) }.compactMap(\.poster).first { !used.contains($0) }
                .map { GenrePicture(address: $0, isWide: false) }
            guard let picture else { continue }
            found[genre] = picture
            used.insert(picture.address)
        }
        return found
    }
}
