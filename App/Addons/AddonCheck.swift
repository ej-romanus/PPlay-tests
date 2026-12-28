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
    /// It does nothing until it is set up on its own page, which then gives another link.
    case needsSetup(Addon)
    /// It was there before.
    case here(Addon)
    case added(Addon)

    /// - Parameters:
    ///   - isNonsense: the core refused the address.
    ///   - wasAdded: with this sheet.
    init(_ found: AddonFound?, isNonsense: Bool, wasAdded: Bool) {
        if isNonsense {
            self = .nonsense
        } else if let found {
            switch (found.state, found.addon) {
            case (.failed, _): self = Self.hasAnswered(found.problem ?? "") ? .notAddon : .silent
            case (_, let addon?):
                self = found.installed ? (wasAdded ? .added(addon) : .here(addon)) : addon.mustConfigure ? .needsSetup(addon) : .found(addon)
            case (_, nil): self = .looking
            }
        } else {
            self = .typing
        }
    }

    /// These are the core's own words, from Libraries/Core/src/view.rs and env.rs. Everything else comes from the network.
    private static func hasAnswered(_ problem: String) -> Bool {
        ["The answer makes no sense", "The answer is too large", "The server answered 2", "The server answered 3", "The server answered 4"]
            .contains { problem.hasPrefix($0) }
    }
}
