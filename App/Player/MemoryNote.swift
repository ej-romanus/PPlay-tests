import Foundation
import Metal
#if os(iOS)
import UIKit
#endif

/// Writes into the log what the app's memory is made of: when a film closes, when the system wants memory back, and once when a film
/// makes it much. Only numbers, and in English, as all of the log.
@MainActor final class MemoryNote {
    private let previews: @MainActor () -> Int
    private let film: @MainActor () -> String?
    private var most: UInt64 = 0
    private var saidMuch = false
    /// `nil` before the film moves for the first time, and once it is closed.
    private var looked: ContinuousClock.Instant?
    private var observer: NSObjectProtocol?

    /// - Parameters:
    ///   - previews: how many pictures there are for the timeline.
    ///   - film: what the player holds of the film.
    init(previews: @escaping @MainActor () -> Int, film: @escaping @MainActor () -> String? = { nil }) { (self.previews, self.film) = (previews, film) }

    /// Call it as often as you like while the film is open.
    func look() {
        if let looked, looked.duration(to: .now) < .seconds(10) { return }
        if looked == nil { watch() }
        looked = .now
        guard let now = PlaybackInfo.memory() else { return }
        most = max(most, now)
        if now > 700 << 20, !saidMuch {
            saidMuch = true
            say("it became much")
        }
    }

    func close() {
        guard looked != nil else { return }
        say("the film closes")
        looked = nil
        if let observer { NotificationCenter.default.removeObserver(observer) }
        observer = nil
    }

    private func watch() {
        #if os(iOS)
        observer = NotificationCenter.default.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.say("the system wants some back") }
        }
        #endif
    }

    private func say(_ why: String) {
        guard let now = PlaybackInfo.memory() else { return }
        most = max(most, now)
        let metal = MTLCreateSystemDefaultDevice()?.currentAllocatedSize ?? 0
        PlayerLog.note("Memory \(now >> 20) MB, as \(why): Metal \(metal >> 20), posters up to \(Pictures.shared.bytesInMemory >> 20), \(previews()) previews, \(film().map { $0 + ", " } ?? "")at most \(most >> 20) in this film")
    }
}
