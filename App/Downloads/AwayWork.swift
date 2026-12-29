import Foundation
#if os(iOS)
import BackgroundTasks
import UIKit
#endif

/// How far the torrents are that came in since the first of them began, for what the system shows about them.
struct AwayProgress: Equatable {
    var title: String
    var detail: String
    var bytes: Int64 = 0
    /// `nil` until every one of them has a known size.
    var size: Int64?

    /// - Parameter batch: those that were on their way at some time since the first one began.
    /// - Returns: `nil` when none of them is on its way any more.
    init?(_ items: [Download], batch: Set<UUID>) {
        let all = items.filter { batch.contains($0.id) }, moving = all.filter(\.isMoving)
        guard let first = moving.first(where: { $0.state == .running }) ?? moving.first else { return nil }
        title = moving.count == 1 ? first.fullName : tr("\(count: moving.count) downloads")
        bytes = all.reduce(0) { $0 + ($1.isMoving || $1.state == .done ? $1.bytes : 0) }
        let sizes = moving.map(\.size)
        if !sizes.contains(nil) { size = max(bytes, sizes.reduce(0) { $0 + ($1 ?? 0) } + all.reduce(0) { $0 + ($1.state == .done ? $1.bytes : 0) }) }
        let had = DownloadWords.size(bytes)
        detail = [size.map { tr("\(had) of \(DownloadWords.size($0))") }, moving.compactMap(\.speed).reduce(0, +).speedWords]
            .compactMap { $0 }.joined(separator: ", ")
        if detail.isEmpty { detail = TorrentStats.looking }
    }
}

private extension Double {
    var speedWords: String? { self > 0 ? "\(Int64(self).formatted(.byteCount(style: .file, spellsOutZero: false)))/s" : nil }
}

/// Has torrents go on after the viewer left PPlay. Main thread only.
///
/// The system fetches links by itself, but torrents need PPlay's own engine, and iOS suspends an app soon after it is left. Since
/// iOS 26 it can finish what the viewer began, for as long as it gets on, and the system shows how far it is and lets them end it.
@MainActor
final class AwayWork {
    static let shared = AwayWork()

    private var batch: Set<UUID> = []
    private var following: Task<Void, Never>?
    /// It is asked for once for each batch.
    private var hasAsked = false

    /// A few seconds between two tries aren't the end.
    private static let patience = 15

    /// Call this when one may have begun.
    func follow(_ downloads: Downloads) {
        guard following == nil, downloads.items.contains(where: \.isRunningTorrent) else { return }
        following = Task { [weak downloads] in
            Self.staysAwake(true)
            var idle = 0
            while let downloads, idle < Self.patience {
                batch.formUnion(downloads.items.filter(\.isRunningTorrent).map(\.id))
                guard let progress = AwayProgress(downloads.items, batch: batch) else { break }
                show(progress, for: downloads)
                try? await Task.sleep(for: .seconds(1))
                idle = downloads.items.contains(where: \.isRunningTorrent) ? 0 : idle + 1
            }
            end()
            Self.staysAwake(false)
            (batch, hasAsked, following) = ([], false, nil)
        }
    }

    #if os(iOS)
    /// PPlay's own id with this after it. Whoever signs the app under another one has to change it in Info.plist too, as
    /// `scripts/install.py` does. Where nobody did, torrents wait until PPlay is open again.
    private static let id: String? = {
        guard let own = Bundle.main.bundleIdentifier, let allowed = Bundle.main.object(forInfoDictionaryKey: "BGTaskSchedulerPermittedIdentifiers") as? [String]
        else { return nil }
        return allowed.contains("\(own).downloads") ? "\(own).downloads" : nil
    }()

    static var isPossible: Bool { if #available(iOS 26.0, *) { id != nil } else { false } }

    private var task: BGTask?
    private var isRegistered = false

    private func show(_ progress: AwayProgress, for downloads: Downloads) {
        guard #available(iOS 26.0, *), let id = Self.id else { return }
        if !hasAsked, Device.isInFront {
            hasAsked = true
            ask(id, progress, downloads)
        }
        guard let task = task as? BGContinuedProcessingTask else { return }
        // The other way round the bar would have no end for a moment. In thousandths, because the system counts what changes.
        task.progress.totalUnitCount = 1000
        if let size = progress.size, size > 0 { task.progress.completedUnitCount = max(1, progress.bytes * 1000 / size) }
        if task.title != progress.title || task.subtitle != progress.detail { task.updateTitle(progress.title, subtitle: progress.detail) }
    }

    @available(iOS 26.0, *)
    private func ask(_ id: String, _ progress: AwayProgress, _ downloads: Downloads) {
        let scheduler = BGTaskScheduler.shared
        if !isRegistered {
            // Twice would end the app.
            isRegistered = true
            guard scheduler.register(forTaskWithIdentifier: id, using: .main, launchHandler: { [weak downloads] task in
                MainActor.assumeIsolated { self.begin(task, downloads) }
            }) else { return }
        }
        let request = BGContinuedProcessingTaskRequest(identifier: id, title: progress.title, subtitle: progress.detail)
        request.strategy = .fail
        // Without it they still go on while PPlay is open.
        do { try scheduler.submit(request) } catch { print("Torrents stop when PPlay is left: \(error.localizedDescription)") }
    }

    private func begin(_ task: BGTask, _ downloads: Downloads?) {
        guard following != nil else { return task.setTaskCompleted(success: true) }
        self.task = task
        task.expirationHandler = { [weak downloads] in
            Task { @MainActor [weak downloads] in
                // In front only the viewer can have ended it. Otherwise it may have been the system, and they go on the next time.
                downloads?.leaveTorrents(paused: Device.isInFront)
                await downloads?.settled()
                self.task?.setTaskCompleted(success: false)
                self.task = nil
            }
        }
    }

    private func end() {
        task?.setTaskCompleted(success: true)
        task = nil
    }

    private static func staysAwake(_ on: Bool) {}
    #else
    static let isPossible = false
    private static var activity: NSObjectProtocol?

    private func show(_ progress: AwayProgress, for downloads: Downloads) {}
    private func end() {}

    /// Out of sight, macOS gives a quiet app so little time that the people who have the film give up on it.
    private static func staysAwake(_ on: Bool) {
        if let activity { ProcessInfo.processInfo.endActivity(activity) }
        activity = on ? ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep, reason: "A torrent comes in") : nil
    }
    #endif
}

private extension Download {
    var isRunningTorrent: Bool { state == .running && origin.magnet != nil }
}
