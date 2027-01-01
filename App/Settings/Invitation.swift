import Foundation

/// The message that a friend gets, with where PPlay is and which add-ons to start with.
struct Invitation: Equatable {
    /// Everybody can open it. It holds the app and nothing of anyone's.
    static let macPage = URL(string: "https://github.com/ej-romanus/PPlay-mac")!

    /// Add-ons by their addresses, in the viewer's order.
    var addons: [String]
    /// The page with the file for iPhone and iPad.
    var touchPage = NewVersion.page(NewVersion.first)

    /// The viewer's own add-ons: those a friend can have, and those that can hold a key. Everyone begins with the others.
    static func own(_ addons: [Addon]) -> (can: [Addon], cannot: [Addon]) {
        let own = addons.filter { !$0.fixed && !$0.official }
        return (own.filter(\.isShareable), own.filter { !$0.isShareable })
    }

    var text: String {
        var parts = [tr("PPlay plays films and series on a Mac, iPad or iPhone."),
                     tr("On a Mac with an M1 chip or newer, get it from \(Self.macPage.absoluteString), move it to Applications and open it there."),
                     tr("For an iPad or iPhone, the file and how to install it are at \(touchPage.absoluteString). It needs a signing app, such as AltStore, SideStore or Signulous."),
                     tr("Then sign in with a Stremio account, or make one in PPlay. It’s free.")]
        if !addons.isEmpty {
            parts.append(([tr("For the add-ons I use, copy this whole message. In PPlay, open Add-ons, choose “Add an add-on” and tap Paste.")] + addons).joined(separator: "\n"))
        }
        return parts.joined(separator: "\n\n")
    }
}

extension Addon {
    /// Whether its address can go to someone else. Add-ons keep what their owner filled in there, such as the key of a paid account,
    /// so it can't unless every part of it is known to be harmless.
    var isShareable: Bool { !fixed && Self.isShareable(url) }

    static func isShareable(_ address: String) -> Bool {
        guard let parts = URLComponents(string: address), let scheme = parts.scheme?.lowercased(), ["https", "http"].contains(scheme),
              let host = parts.host?.lowercased(), !isAtHome(host), parts.user == nil, parts.password == nil, parts.query == nil, parts.fragment == nil
        else { return false }
        var path = parts.path.split(separator: "/")
        guard path.popLast() == "manifest.json" else { return false }
        return path.isEmpty || path.count == 1 && path[0].split(separator: "|").allSatisfy(isHarmless)
    }

    /// How torrentio and those made like it write what was chosen, such as "sort=size". Whatever has another name can be a key.
    private static func isHarmless(_ setting: Substring) -> Bool {
        let sides = setting.split(separator: "=", omittingEmptySubsequences: false)
        return sides.count == 2 && ["providers", "sort", "language", "qualityfilter", "limit", "sizefilter"].contains(sides[0].lowercased())
    }

    /// Nobody else gets there.
    static func isAtHome(_ host: String) -> Bool {
        // A name without a dot, and any address in numbers.
        !host.contains(".") || host.hasSuffix(".local") || host.hasSuffix(".ts.net") || host.contains(":") || host.allSatisfy { $0.isNumber || $0 == "." }
    }
}

/// The add-ons' addresses in a text that was pasted, such as an invitation.
enum AddonLinks {
    /// What the "Install" button on an add-on's own page opens.
    static let scheme = "stremio"

    /// The address of one add-on.
    static func isAddon(_ text: String) -> Bool {
        guard let address = URL(address: text), let scheme = address.scheme?.lowercased(), ["https", "http", Self.scheme].contains(scheme) else { return false }
        return address.host()?.isEmpty == false && address.path().lowercased().hasSuffix("/manifest.json")
    }

    /// One address, or a message with some in it.
    static func areIn(_ text: String) -> Bool { !all(in: text).isEmpty || isAddon(text.trimmingCharacters(in: .whitespacesAndNewlines)) }

    /// Empty when it is just one address, or something else that was typed in.
    static func all(in text: String) -> [String] {
        let words = text.split(whereSeparator: \.isWhitespace)
        guard words.count > 1 else { return [] }
        var seen: Set<String> = []
        return words.map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "<>()[]\"“”',;.")) }.filter {
            let low = $0.lowercased()
            return (low.hasPrefix("https://") || low.hasPrefix("http://") || low.hasPrefix("stremio://")) && low.hasSuffix("/manifest.json") && seen.insert($0).inserted
        }
    }
}
