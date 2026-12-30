#if os(macOS)
import AppKit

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
    private static let look: TimeInterval = 5 * 60

    /// Longer while PPlay is in front, because whoever comes back finds Home instead of the page that was open.
    nonisolated static func isQuiet(_ now: Now) -> Bool { !now.isBusy && now.idle > (now.isInFront ? 30 : 10) * 60 }

    func wait(for done: @escaping @MainActor () -> Void) {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: Self.look, repeats: true) { _ in
            MainActor.assumeIsolated { if Self.isQuiet(Self.now) { done() } }
        }
        timer?.tolerance = 60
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
    }

    /// Whether PPlay was opened by that, and shouldn't come in front of what is on the screen.
    static func cameQuietly(_ defaults: UserDefaults = .standard, now: Date = Date()) -> Bool {
        defer { defaults.removeObject(forKey: key) }
        let left = defaults.double(forKey: key), age = now.timeIntervalSince1970 - left
        return left > 0 && age > -1 && age < 5 * 60
    }
}
#endif
