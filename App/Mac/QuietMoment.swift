#if os(macOS)
import AppKit
import os

/// Finds a moment in which PPlay can change to a new version without anyone noticing. Many leave it open for weeks, and a version that
/// waits until PPlay quits would never come there.
@MainActor
final class QuietMoment {
    static let shared = QuietMoment()

    struct Now {
        /// PPlay has the keyboard.
        var isInFront = false
        /// A film, also one that is paused, a sheet, a download, or frames for the HDR training.
        var isBusy = false
        /// Since anyone touched this Mac.
        var idle: TimeInterval = 0
    }

    private var timer: Timer?
    private static let key = "RestartedQuietly"
    /// The app that was in front then.
    private static let frontKey = "RestartedQuietlyBehind"
    /// So long nobody may have touched the Mac. scripts/test-mac-update.sh doesn't wait ten minutes for it.
    nonisolated private static let rest: TimeInterval = {
        let asked = UserDefaults.standard.double(forKey: "QuietAfter")
        return asked > 0 ? asked : 10 * 60
    }()
    private static let log = Logger(subsystem: "com.pplay.app", category: "Updates")

    /// Longer while PPlay is in front, because whoever comes back finds Home instead of the page that was open.
    nonisolated static func isQuiet(_ now: Now) -> Bool { !now.isBusy && now.idle > (now.isInFront ? 3 : 1) * rest }

    func wait(for done: @escaping @MainActor () -> Void) {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: Self.rest / 2, repeats: true) { _ in
            MainActor.assumeIsolated {
                let now = Self.now, isQuiet = Self.isQuiet(now)
                Self.log.notice("A new version waits. In front: \(now.isInFront), busy: \(now.isBusy), idle: \(Int(now.idle)) s, goes: \(isQuiet)")
                if isQuiet { done() }
            }
        }
        timer?.tolerance = Self.rest / 10
    }

    private static var now: Now {
        let any = CGEventType(rawValue: ~0) ?? .null
        return Now(isInFront: NSApp.isActive,
                   isBusy: MainWindow.shared.stage?.showing != nil || PlayingNow.shared.model != nil || MainWindow.shared.hasSheet || NSApp.modalWindow != nil
                       || Downloads.shared.items.contains { $0.state == .running } || HDRFrameCollector.shared.job != nil,
                   idle: CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: any))
    }

    // MARK: Coming back

    /// Before the restart: says to the new version that nobody asked for it.
    static func leave(_ defaults: UserDefaults = .standard, isInFront: Bool = NSApp.isActive, now: Date = Date()) {
        guard !isInFront else { return }
        defaults.set(now.timeIntervalSince1970, forKey: key)
        defaults.set(Int(NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0), forKey: frontKey)
    }

    /// Whether PPlay was opened by that, and shouldn't come in front of what is on the screen.
    static func cameQuietly(_ defaults: UserDefaults = .standard, now: Date = Date()) -> Bool {
        defer { defaults.removeObject(forKey: key) }
        let left = defaults.double(forKey: key), age = now.timeIntervalSince1970 - left
        return left > 0 && age > -1 && age < 5 * 60
    }

    /// Hiding alone would leave the menu bar and the keyboard with PPlay, so they go back to the app that had them.
    static func stayBehind(_ defaults: UserDefaults = .standard) {
        NSApp.hide(nil)
        guard NSApp.isActive, let front = NSRunningApplication(processIdentifier: pid_t(defaults.integer(forKey: frontKey))), front != .current else { return }
        NSApp.yieldActivation(to: front)
        front.activate(from: .current)
    }
}
#endif
