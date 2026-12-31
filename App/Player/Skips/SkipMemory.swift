import CryptoKit
import Foundation

/// Keeps what the lists of skip times answered on this device. An episode opened again knows its opening at once, and one that was
/// downloaded knows it without a connection too.
actor SkipMemory {
    static let shared = SkipMemory(folder: .appCaches.appending(path: "Skips", directoryHint: .isDirectory))

    /// What the viewers fill in changes for some days after an episode came out, and hardly after that.
    private static let fresh: TimeInterval = 14 * 24 * 60 * 60

    private let folder: URL
    private let limit: Int
    private let now: @Sendable () -> Date
    private var written = 0

    init(folder: URL, limit: Int = 3000, now: @escaping @Sendable () -> Date = { Date() }) { (self.folder, self.limit, self.now) = (folder, limit, now) }

    /// What is on the device while it is fresh, or else what the list says now. If it says nothing, what it said before, also about
    /// another copy: whatever depends on this copy's length is looked at afresh each time.
    func ask(_ address: URL, with network: SkipFinder.Ask) async -> Data? {
        let file = folder.appending(path: Self.name(address))
        if let asked = Self.date(file), now().timeIntervalSince(asked) < Self.fresh, let answer = try? Data(contentsOf: file) { return answer }
        if let answer = await network(address) {
            keep(answer, in: file)
            return answer
        }
        if let answer = try? Data(contentsOf: file) { return answer }
        let start = Self.start(address)
        return files().filter { $0.lastPathComponent.hasPrefix(start) }.max { (Self.date($0) ?? .distantPast) < (Self.date($1) ?? .distantPast) }
            .flatMap { try? Data(contentsOf: $0) }
    }

    private func keep(_ answer: Data, in file: URL) {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        guard (try? answer.write(to: file, options: .atomic)) != nil else { return }
        try? FileManager.default.setAttributes([.modificationDate: now()], ofItemAtPath: file.path)
        written += 1
        // Looking through all of them for each one would be slower than the lists.
        guard written % 50 == 1 else { return }
        let all = files().map { ($0, Self.date($0) ?? .distantPast) }
        for (old, _) in all.sorted(by: { $0.1 < $1.1 }).prefix(max(0, all.count - limit)) { try? FileManager.default.removeItem(at: old) }
    }

    private func files() -> [URL] { (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.contentModificationDateKey])) ?? [] }

    private static func date(_ file: URL) -> Date? {
        // One that is held keeps what it knew before.
        var file = file
        file.removeAllCachedResourceValues()
        return (try? file.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
    }

    /// Begins alike for every copy of an episode. The names don't say what the viewer watches.
    private static func name(_ address: URL) -> String { start(address) + short(address.absoluteString) }

    private static func start(_ address: URL) -> String {
        var parts = URLComponents(url: address, resolvingAgainstBaseURL: false)
        parts?.queryItems?.removeAll { ["duration_ms", "duration", "episodeLength"].contains($0.name) }
        return short(parts?.string ?? address.absoluteString) + "-"
    }

    private static func short(_ text: String) -> String { SHA256.hash(data: Data(text.utf8)).prefix(10).map { String(format: "%02x", $0) }.joined() }
}
