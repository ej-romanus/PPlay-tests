import Foundation

// What the core knows, in the words of the screens.

extension CoreNotice {
    /// What didn't work, and why.
    var text: String {
        let what = switch kind {
        case .signInFailed: "You couldn’t be signed in."
        case .addonsNotLoaded: "Your account’s add-ons didn’t load."
        case .addonNotChanged: "The add-on wasn’t changed."
        case .addonsNotSent: "Your add-ons changed on this device, but your account wasn’t reached. PPlay tries again later."
        case .libraryNotLoaded: "Your account’s library didn’t load."
        case .progressNotSent: "Your place didn’t reach your account."
        case .notStored: "PPlay couldn’t save this on the device."
        case .other: "Something didn’t work."
        }
        return message.isEmpty ? what : "\(what)\n\(message)"
    }
}

extension Library.Sort {
    var name: String {
        switch self {
        case .lastWatched: "Last watched"
        case .name: "A to Z"
        case .nameReversed: "Z to A"
        case .timesWatched: "Most watched"
        case .watched: "Watched"
        case .notWatched: "Not watched"
        }
    }
}

/// The types that add-ons sort titles into, as a viewer would call them.
enum TypeName {
    static func of(_ type: String) -> String {
        switch type.lowercased() {
        case "movie": "Films"
        case "series": "Series"
        case "channel": "Channels"
        case "tv": "TV"
        default: type.prefix(1).uppercased() + type.dropFirst()
        }
    }

    /// "Films and series".
    static func list(_ types: [String]) -> String {
        Words.list(types.enumerated().map { place, type in
            let name = of(type)
            return place > 0 && ["movie", "series", "channel"].contains(type.lowercased()) ? name.lowercased() : name
        })
    }
}

extension Shop {
    static func name(of list: Discover.Choice) -> String { list.name.prefix(1).uppercased() + list.name.dropFirst() }

    /// What the add-ons in this list can be sorted by.
    var gifts: [Addon.Gift] { Addon.Gift.allCases.filter { gift in items.contains { $0.addon.gives.contains(gift) } } }

    /// Every word has to be in the name or in what it says about itself. Those with a word in their name come first.
    func items(matching text: String, giving gift: Addon.Gift?) -> [Item] {
        let words = text.split(whereSeparator: \.isWhitespace)
        let kept = items.filter { item in
            guard gift.map(item.addon.gives.contains) ?? true else { return false }
            return words.allSatisfy { item.addon.name.localizedStandardContains($0) || item.addon.description?.localizedStandardContains($0) == true }
        }
        guard !words.isEmpty else { return kept }
        let isNamed = { (item: Item) in words.contains { item.addon.name.localizedStandardContains($0) } }
        return kept.filter(isNamed) + kept.filter { !isNamed($0) }
    }
}

enum Words {
    /// "Rows, sources and subtitles".
    static func list(_ words: [String]) -> String {
        guard let last = words.last, words.count > 1 else { return words.first ?? "" }
        return words.dropLast().joined(separator: ", ") + " and " + last
    }
}

extension Addon {
    /// The page with its settings, which is next to its manifest.
    var settings: URL? { URL(address: url)?.deletingLastPathComponent().appending(path: "configure") }

    /// "Rows and sources". Empty for one that doesn't say.
    var givesText: String {
        if gives == [.details] { return "Titles, artwork and episodes" }
        let text = Words.list(gives.map(\.rawValue))
        return text.prefix(1).uppercased() + text.dropFirst()
    }
}
