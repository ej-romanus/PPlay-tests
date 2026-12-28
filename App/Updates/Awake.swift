import Foundation

/// Notes the time every minute. iOS puts PPlay to sleep unless it is on screen or playing, so from an old note the Mac
/// that installs updates (scripts/update.py) knows that it interrupts nobody.
enum Awake {
    static func keepNoting() {
        Task.detached(priority: .utility) {
            let note = URL.applicationSupportDirectory.appending(path: "PPlay/awake")
            try? FileManager.default.createDirectory(at: note.deletingLastPathComponent(), withIntermediateDirectories: true)
            while true {
                do { try "\(Date.now.timeIntervalSince1970)".write(to: note, atomically: true, encoding: .utf8) }
                catch { try? FileManager.default.removeItem(at: note) }  // No note is safer than an old one.
                try? await Task.sleep(for: .seconds(60), tolerance: .seconds(15))
            }
        }
    }
}
