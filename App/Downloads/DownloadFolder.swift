import Foundation

/// Where the films that are kept lie, with the list of them.
struct DownloadFolder: Sendable {
    let url: URL
    private let writer = DispatchQueue(label: "com.pplay.downloads", qos: .utility)

    init(_ url: URL) { self.url = url }

    private var list: URL { url.appending(path: "List.json") }

    func file(_ name: String) -> URL { url.appending(path: name) }

    /// What is needed to go on with a link that was stopped.
    func resumeFile(_ id: UUID) -> URL { file("\(id.uuidString).resume") }

    /// `nil` while the list is there but can't be read. iOS can start the app while the device is still locked.
    func read() -> [Download]? {
        let data: Data
        do { data = try Data(contentsOf: list) } catch { return (error as? CocoaError)?.code == .fileReadNoSuchFile ? [] : nil }
        let found = Saved.list(data, like: Download.example, needed: Download.needed)
        // The next save writes over the list. The films are still there, so whoever looks into it needs to know which is which.
        if found.lost != 0 { try? data.write(to: file("List-unread.json"), options: .atomic) }
        return found.values
    }

    func save(_ items: [Download]) {
        guard let data = try? JSONEncoder().encode(items) else { return }
        writer.async { [list] in try? data.write(to: list, options: .atomic) }
    }

    /// Waits until the list is saved.
    func flush() { writer.sync {} }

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
