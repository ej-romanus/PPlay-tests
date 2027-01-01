#if os(macOS)
import AppKit

/// With a mouse, macOS gives every list a thick bar on a white track, also the dark and narrow panels over a film. PPlay's own show only while
/// something scrolls, as with a trackpad, unless whoever uses the Mac wants to see them always.
enum ScrollBars {
    private static let key = "AppleShowScrollBars"

    /// Before the first list is made.
    static func keepThin(in store: UserDefaults = .standard) {
        let wish = CFPreferencesCopyValue(key as CFString, kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost) as? String
        store.set(own(for: wish), forKey: key)
    }

    /// What PPlay sets for itself.
    /// - Parameter wish: what System Settings has for every app, or `nil` if nobody ever changed it.
    static func own(for wish: String?) -> String? { wish == "Always" ? nil : "WhenScrolling" }
}
#endif
