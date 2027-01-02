import Foundation

/// Where the films that are kept lie, with the list of them.
///
/// Links often have the viewer's own key for a service in them, so the list is sealed. What it takes to play what is complete is there in
/// the open as well: if the key is ever lost, or an older version of PPlay reads the list, the films stay.
struct DownloadFolder: Sendable {
    let url: URL
    private let seal: @Sendable () throws -> Seal
    private let writer = DispatchQueue(label: "com.pplay.downloads", qos: .utility)

    init(_ url: URL, seal: @escaping @Sendable () throws -> Seal = Seal.current) { (self.url, self.seal) = (url, seal) }

    private var list: URL { url.appending(path: "List.json") }

    func file(_ name: String) -> URL { url.appending(path: name) }

    // MARK: The list

    /// `nil` while the list is there but can't be read. iOS can start the app while the device is still locked.
    func read() -> [Download]? {
        guard let seal = try? seal() else { return nil }
        let data: Data
        do { data = try Data(contentsOf: list) } catch { return (error as? CocoaError)?.code == .fileReadNoSuchFile ? [] : nil }
        let (whole, wasOpen) = Self.opened(data, seal)
        let found = Saved.list(whole, like: Download.example, needed: Download.needed)
        // The next save writes over the list. The films are still there, so whoever looks into it needs to know which is which.
        if found.lost != 0 { try? seal.close(data, as: Self.unread).write(to: file(Self.unread), options: .atomic) }
        if wasOpen, !seal.isOpen {
            closeUp(seal)
            save(found.values)
        }
        return found.values
    }

    func save(_ items: [Download]) {
        writer.async { [list, seal] in
            guard let seal = try? seal(), let data = try? JSONEncoder().encode(items.map { try Kept($0, seal) }) else { return }
            try? data.write(to: list, options: .atomic)
        }
    }

    /// Waits until the list is saved.
    func flush() { writer.sync {} }

    private static let unread = "List-unread.json"

    private static func name(_ id: String) -> String { "download \(id)" }

    /// How a download lies in the list.
    private struct Kept: Encodable {
        private enum Key: String, CodingKey { case sealed }

        let item: Download
        /// All of it. `nil` where nothing is sealed.
        let sealed: Data?

        init(_ item: Download, _ seal: Seal) throws {
            self.item = seal.isOpen ? item : item.withoutLinks
            sealed = seal.isOpen ? nil : try seal.close(JSONEncoder().encode(item), as: DownloadFolder.name(item.id.uuidString))
        }

        func encode(to encoder: Encoder) throws {
            try item.encode(to: encoder)
            guard let sealed else { return }
            var more = encoder.container(keyedBy: Key.self)
            try more.encode(sealed, forKey: .sealed)
        }
    }

    /// The list with all that is known of each. One whose seal doesn't open has only what is there in the open.
    private static func opened(_ data: Data, _ seal: Seal) -> (list: Data, wasOpen: Bool) {
        guard var all = (try? JSONSerialization.jsonObject(with: data)) as? [Any] else { return (data, true) }
        var wasOpen = false
        for index in all.indices {
            guard var one = all[index] as? [String: Any] else { continue }
            guard let sealed = one.removeValue(forKey: "sealed") else {
                wasOpen = true
                continue
            }
            let whole = (sealed as? String).flatMap { Data(base64Encoded: $0) }
                .flatMap { seal.open($0, as: name(one["id"] as? String ?? "")) }.flatMap { try? JSONSerialization.jsonObject(with: $0) }
            all[index] = whole ?? one
        }
        return ((try? JSONSerialization.data(withJSONObject: all)) ?? data, wasOpen)
    }

    /// Seals what an earlier version left open beside the list.
    private func closeUp(_ seal: Seal) {
        for file in (try? FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: nil)) ?? [] {
            let name = file.lastPathComponent, isResume = file.pathExtension == "resume"
            guard isResume || name == Self.unread, let data = try? Data(contentsOf: file), !Seal.isSealed(data) else { continue }
            // Only one of the two can be fetched again.
            if (try? seal.close(data, as: name).write(to: file, options: .atomic)) == nil, isResume { try? FileManager.default.removeItem(at: file) }
        }
    }

    // MARK: Going on later

    private func resumeFile(_ id: UUID) -> URL { file("\(id.uuidString).resume") }

    /// Keeps what is needed to go on with a link that was stopped. The link is in it.
    func keep(resume data: Data, for id: UUID) {
        let file = resumeFile(id)
        guard let closed = try? seal().close(data, as: file.lastPathComponent) else { return }
        try? closed.write(to: file, options: .atomic)
    }

    /// Good for one try only, so it is gone afterwards.
    func takeResume(_ id: UUID) -> Data? {
        let file = resumeFile(id)
        defer { dropResume(id) }
        return (try? Data(contentsOf: file)).flatMap { data in (try? seal())?.open(data, as: file.lastPathComponent) }
    }

    func dropResume(_ id: UUID) { try? FileManager.default.removeItem(at: resumeFile(id)) }

    // MARK: Films

    /// Films can be fetched again, so they stay out of backups.
    func prepare() throws {
        var folder = url
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
    }

    /// Moves a film that is complete to its place, and says how large it is.
    func take(_ film: URL, as name: String) throws -> Int64? {
        let place = file(name)
        try prepare()
        try? FileManager.default.removeItem(at: place)
        try FileManager.default.moveItem(at: film, to: place)
        return (try? place.resourceValues(forKeys: [.fileSizeKey]))?.fileSize.map(Int64.init)
    }

    /// What is left on the device.
    static func room(at folder: URL) -> Int64 {
        // The folder itself is only there after the first download.
        let values = try? URL.applicationSupportDirectory.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return values?.volumeAvailableCapacityForImportantUsage ?? 0
    }
}
