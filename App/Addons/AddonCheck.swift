import Foundation

/// How far adding an add-on is, from the link that was typed in to the add-on that is there.
enum AddonCheck: Equatable {
    /// No link was looked at yet.
    case typing
    case looking
    /// The text isn't an address.
    case nonsense
    /// Nobody is at the address, or not now.
    case silent
    /// There is something at the address, but no add-on.
    case notAddon
    case found(Addon)
    /// The viewer has the same one with other settings, from another address.
    case replaces(Addon, old: Addon)
    /// It does nothing until it is set up on its own page, which then gives another link.
    case needsSetup(Addon)
    /// It was there before.
    case here(Addon)
    case added(Addon)

    /// - Parameters:
    ///   - isNonsense: the core refused the address.
    ///   - wasAdded: with this sheet.
    ///   - own: the viewer's add-ons.
    ///   - settingUp: the address of the one whose settings they opened last.
    init(_ found: AddonFound?, isNonsense: Bool, wasAdded: Bool, own: [Addon] = [], settingUp: String? = nil) {
        if isNonsense {
            self = .nonsense
        } else if let found {
            switch (found.state, found.addon) {
            case (.failed, _): self = Self.hasAnswered(found.problem ?? "") ? .notAddon : .silent
            case (_, let addon?):
                if found.installed { self = wasAdded ? .added(addon) : .here(addon) }
                else if addon.mustConfigure { self = .needsSetup(addon) }
                else if let old = Self.old(for: addon, in: own, settingUp) { self = .replaces(addon, old: old) }
                else { self = .found(addon) }
            case (_, nil): self = .looking
            }
        } else {
            self = .typing
        }
    }

    private static func old(for addon: Addon, in own: [Addon], _ settingUp: String?) -> Addon? {
        guard let id = addon.manifestId else { return nil }
        let same = own.filter { $0.manifestId == id && $0.url != addon.url && !$0.fixed }
        return same.first { $0.url == settingUp } ?? same.first
    }

    /// These are the core's own words, from Libraries/Core/src/view.rs and env.rs. Everything else comes from the network.
    private static func hasAnswered(_ problem: String) -> Bool {
        ["The answer makes no sense", "The answer is too large", "The server answered 2", "The server answered 3", "The server answered 4"]
            .contains { problem.hasPrefix($0) }
    }
}
