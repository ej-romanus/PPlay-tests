import Foundation

// What the core knows, in the words of the screens.

extension CoreNotice {
    /// What didn't work, and why.
    var text: String {
        let what = switch kind {
        case .signInFailed: tr("You couldn’t be signed in.")
        case .addonsNotLoaded: tr("Your account’s add-ons didn’t load.")
        case .addonNotChanged: tr("The add-on wasn’t changed.")
        case .addonsNotSent: tr("Your add-ons changed on this device, but your account wasn’t reached. PPlay tries again later.")
        case .libraryNotLoaded: tr("Your account’s library didn’t load.")
        case .progressNotSent: tr("Your place didn’t reach your account.")
        case .notStored: tr("PPlay couldn’t save this on the device. There may be no room left on it.")
        case .signedOut: tr("You were signed out")
        case .other: tr("Something didn’t work.")
        }
        return message.isEmpty ? what : "\(what)\n\(why)"
    }

    /// The reason alone, for where the rest stands already.
    var why: String { message.isEmpty ? tr("Try again in a moment.") : tr(known: message) }

    /// Why the viewer couldn't be signed in. What the account service says is in English only, so PPlay says what it knows itself.
    func whyNotSignedIn(isOffline: Bool) -> String {
        switch reason {
        case .noAccount: tr("There is no account with this email.")
        case .wrongPassword: tr("That password isn’t right.")
        case .emailTaken: tr("There is already an account with this email.")
        case .unreached: isOffline ? tr("You’re offline. Connect to the internet, then try again.") : tr("The account service isn’t answering. Try again in a few minutes.")
        case nil: why
        }
    }
}

/// The types that add-ons sort titles into, as a viewer would call them.
enum TypeName {
    static func of(_ type: String) -> String {
        switch type.lowercased() {
        case "movie": tr("Films")
        case "series": tr("Series")
        case "channel": tr("Channels")
        case "tv": tr("TV")
        default: type.prefix(1).uppercased() + type.dropFirst()
        }
    }

    /// "Films and series".
    static func list(_ types: [String]) -> String {
        Words.list(types.enumerated().map { place, type in
            let name = of(type)
            return place > 0 && ["movie", "series", "channel"].contains(type.lowercased()) ? name.inSentence : name
        })
    }
}

extension Shop {
    static func name(of list: Discover.Choice) -> String { tr(known: list.name.prefix(1).uppercased() + list.name.dropFirst()) }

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
        return tr("\(words.dropLast().joined(separator: tr(", "))) and \(last)")
    }
}

extension Addon.Gift {
    var name: String {
        switch self {
        case .rows: tr("Rows")
        case .details: tr("Details")
        case .sources: tr("Sources")
        case .subtitles: tr("Subtitles")
        }
    }
}

extension Addon {
    /// The page with its settings, which is next to its manifest.
    var settings: URL? { URL(address: url)?.deletingLastPathComponent().appending(path: "configure") }

    /// "Rows and sources". Empty for one that doesn't say.
    var givesText: String {
        if gives == [.details] { return tr("Titles, artwork and episodes") }
        let text = Words.list(gives.map(\.name.inSentence))
        return text.prefix(1).uppercased() + text.dropFirst()
    }
}
