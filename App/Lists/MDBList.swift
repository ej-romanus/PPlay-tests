import Foundation

/// Asks MDBList for lists and for everything it knows in an order, with the viewer's own key. It gets the words that were searched for,
/// a list's number, or a genre, a country and years, and nothing else about the viewer.
///
/// Neither the key nor an address with it is ever logged or kept. What it said is kept for a day, because an account without a
/// subscription has 1,000 questions a day for all of its apps together.
actor MDBList {
    enum Failure: Error, Equatable { case noKey, refused, usedUp, unreachable }

    struct Page: Codable, Sendable {
        var answer: Data
        var hasMore: Bool
        /// Of all pages together, where it says so.
        var total: Int?
    }

    typealias Fetch = @Sendable (URL) async throws -> (status: Int, answer: Data, header: @Sendable (String) -> String?)

    static let lasts: TimeInterval = 24 * 60 * 60
    private static let mostKept = 60

    private struct Kept: Codable {
        var page: Page
        var asked: Date
    }

    private let folder: URL
    private let key: @Sendable () -> String?
    private let fetch: Fetch
    private let now: @Sendable () -> Date
    private var kept: [String: Kept] = [:]
    private var asking: [String: Task<Page, Error>] = [:]
    private var rests: (key: String, why: Failure, until: Date)?
    /// Counts how often everything was forgotten, so that a late answer isn't kept after all.
    private var round = 0

    init(folder: URL, key: @escaping @Sendable () -> String?, fetch: @escaping Fetch, now: @escaping @Sendable () -> Date = { Date() }) {
        (self.folder, self.key, self.fetch, self.now) = (folder, key, fetch, now)
    }

    nonisolated var hasKey: Bool { key() != nil }

    /// - Parameters:
    ///   - path: such as "lists/search".
    ///   - questions: such as ("query", "horror"), always in the same order for the same question.
    func page(_ path: String, _ questions: [(name: String, value: String)] = []) async throws -> Page {
        guard let key = key() else { throw Failure.noKey }
        guard let asked = Self.address(path, questions, key: nil), let address = Self.address(path, questions, key: key) else { throw Failure.unreachable }
        let name = asked.absoluteString
        if let known = saved(name), now().timeIntervalSince(known.asked) < Self.lasts { return known.page }
        if let asking = asking[name] { return try await asking.value }
        if let rests, rests.key == key, now() < rests.until { throw rests.why }
        let round = round, task = Task { try await ask(address, key: key) }
        asking[name] = task
        defer { if round == self.round { asking[name] = nil } }
        do {
            let page = try await task.value
            if round == self.round { keep(page, as: name) }
            return page
        } catch {
            // What it said yesterday is better than nothing, but not with a key that it doesn't take any more.
            if let known = saved(name), error as? Failure != .refused { return known.page }
            throw error
        }
    }

    /// For when the key is taken away or changed.
    func forget() {
        round += 1
        (kept, asking, rests) = ([:], [:], nil)
        try? FileManager.default.removeItem(at: folder)
    }

    private func ask(_ address: URL, key: String) async throws -> Page {
        guard let (status, answer, header) = try? await fetch(address) else { throw Failure.unreachable }
        switch status {
        case 200..<300:
            return Page(answer: answer, hasMore: header("X-Has-More")?.lowercased() == "true", total: header("X-Total-Items").flatMap { Int($0) })
        case 401, 403:
            rests = (key, .refused, now().addingTimeInterval(15 * 60))
            throw Failure.refused
        case 429:
            let seconds = header("Retry-After").flatMap { Double($0) } ?? 15 * 60
            rests = (key, .usedUp, now().addingTimeInterval(min(max(seconds, 5), 60 * 60)))
            throw Failure.usedUp
        default: throw Failure.unreachable
        }
    }

    private static func address(_ path: String, _ questions: [(name: String, value: String)], key: String?) -> URL? {
        let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")
        func written(_ text: String) -> String? { text.addingPercentEncoding(withAllowedCharacters: plain) }
        let all = questions + (key.map { [(name: "apikey", value: $0)] } ?? [])
        let parts = all.compactMap { question in written(question.value).map { "\(question.name)=\($0)" } }
        guard parts.count == all.count else { return nil }
        return URL(string: "https://api.mdblist.com/\(path)" + (parts.isEmpty ? "" : "?" + parts.joined(separator: "&")))
    }

    // MARK: Keeping

    private func file(_ name: String) -> URL {
        // A name that is the same at every launch, which `Hasher` doesn't give.
        let number = name.utf8.reduce(UInt64(14_695_981_039_346_656_037)) { ($0 ^ UInt64($1)) &* 1_099_511_628_211 }
        return folder.appending(path: String(number, radix: 36) + ".json")
    }

    private func saved(_ name: String) -> Kept? {
        if let known = kept[name] { return known }
        guard let data = try? Data(contentsOf: file(name)), let known = try? JSONDecoder().decode(Kept.self, from: data) else { return nil }
        kept[name] = known
        return known
    }

    private func keep(_ page: Page, as name: String) {
        let new = Kept(page: page, asked: now()), files = FileManager.default
        if kept.count >= Self.mostKept { kept = [:] }
        kept[name] = new
        try? files.createDirectory(at: folder, withIntermediateDirectories: true)
        try? JSONEncoder().encode(new).write(to: file(name), options: .atomic)
        guard let all = try? files.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.contentModificationDateKey]), all.count > Self.mostKept else { return }
        func day(_ file: URL) -> Date { (try? file.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast }
        for old in all.map({ (file: $0, day: day($0)) }).sorted(by: { $0.day < $1.day }).prefix(all.count - Self.mostKept) { try? files.removeItem(at: old.file) }
    }
}
