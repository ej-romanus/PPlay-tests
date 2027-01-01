import Observation
import SwiftUI

/// The day it is, for whatever says "Today" or "Tomorrow". A page that reads it is drawn again when the day changes, also one that nobody has
/// touched since the evening before.
@MainActor @Observable
final class Today {
    static let shared: Today = {
        let today = Today()
        today.listen()
        return today
    }()

    /// When it began, where the viewer is.
    private(set) var start: Date
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private let calendar: () -> Calendar

    init(now: @escaping () -> Date = { Date() }, calendar: @escaping () -> Calendar = { .viewers }) {
        (self.now, self.calendar) = (now, calendar)
        start = calendar().startOfDay(for: now())
    }

    func look() {
        let start = calendar().startOfDay(for: now())
        if start != self.start { self.start = start }
    }

    /// The system says so at midnight, but not to an app that sleeps then. That one looks again once it is in front.
    private func listen() {
        func hear(_ name: Notification.Name, on center: NotificationCenter = .default) {
            center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.look() } }
        }
        hear(.NSCalendarDayChanged)
        hear(.NSSystemTimeZoneDidChange)
        #if os(iOS)
        hear(UIApplication.significantTimeChangeNotification)
        #else
        hear(NSWorkspace.didWakeNotification, on: NSWorkspace.shared.notificationCenter)
        #endif
    }
}
