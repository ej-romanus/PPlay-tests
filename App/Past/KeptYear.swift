import Foundation

/// What was watched in the year that can be looked back on, as it was last known.
///
/// The account only has the last time of each title, so in January every one that is gone on with would leave the year. What is kept
/// here stays in it. The file is sealed, because it says what the viewer watches.
struct KeptYear: Codable, Equatable {
    var number: Int
    /// Without those that only the diary from Letterboxd knows.
    var titles: [Year.Title]

    /// Adds what the account says of the year now, which counts more where it still dates a title in it. Nothing ever goes.
    func with(_ now: [Year.Title]) -> KeptYear {
        let there = Set(now.map(\.id))
        return KeptYear(number: number, titles: now + titles.filter { !there.contains($0.id) })
    }

    private static let example = KeptYear(number: 0, titles: [Year.Title(title: TitleRef(type: "", id: "", name: ""), day: "")])
    private static let needed = ["number", "titles.title", "titles.title.id", "titles.title.type", "titles.day"]

    // MARK: On the device

    private static func name(_ number: Int, _ owner: String) -> String { "Year-\(number)-\(owner).json" }

    /// What was kept of this year for this account. `nil` while the key can't be read, and then nothing may be written either.
    static func read(_ number: Int, of owner: String, in folder: URL, _ seal: () throws -> Seal) -> KeptYear? {
        guard let seal = try? seal() else { return nil }
        let name = name(number, owner), data = (try? Data(contentsOf: folder.appending(path: name))).flatMap { seal.open($0, as: name) }
        let found = Saved.read(data, like: example, needed: needed)
        return found?.number == number ? found : KeptYear(number: number, titles: [])
    }

    func write(for owner: String, in folder: URL, _ seal: () throws -> Seal) {
        let name = Self.name(number, owner)
        guard let data = try? JSONEncoder().encode(self), let closed = try? seal().close(data, as: name) else { return }
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try? closed.write(to: folder.appending(path: name), options: .atomic)
    }

    /// Nobody looks back any more.
    static func removeAll(in folder: URL) {
        for file in (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        where file.lastPathComponent.hasPrefix("Year-") && file.pathExtension == "json" { try? FileManager.default.removeItem(at: file) }
    }
}
