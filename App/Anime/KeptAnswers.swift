import Foundation

/// Asks a public list about a title once and keeps what it says on this device. Whatever goes wrong only means that nothing is
/// known, or what was known before.
actor KeptAnswers<Value: Codable & Sendable> {
    private struct Kept: Codable {
        var value: Value
        var asked: Date
    }

    private let file: URL
    /// How many titles are kept.
    private let limit: Int
    private let read: @Sendable (Data) -> Value?
    /// What it means when the list doesn't have the title. `nil` if that isn't an answer.
    private let absent: Value?
    /// How long what it said is good for.
    private let lasts: @Sendable (Value) -> TimeInterval
    private let fetch: PublicList.Fetch
    private let now: @Sendable () -> Date
    private var kept: [String: Kept]?
    private var asking: [String: Task<Value?, Never>] = [:]
    private var restsUntil: Date?

    init(file: URL, limit: Int, fetch: @escaping PublicList.Fetch, now: @escaping @Sendable () -> Date = { Date() },
         read: @escaping @Sendable (Data) -> Value?, absent: Value? = nil, lasts: @escaping @Sendable (Value) -> TimeInterval) {
        (self.file, self.limit, self.fetch, self.now, self.read, self.absent, self.lasts) = (file, limit, fetch, now, read, absent, lasts)
    }

    /// What is on the device, however old.
    func known(_ key: String) -> Value? { saved()[key]?.value }

    /// Everything on the device, what was asked for last first.
    func all() -> [Value] { saved().values.sorted { $0.asked.timeIntervalSince1970 > $1.asked.timeIntervalSince1970 }.map(\.value) }

    /// What is on the device while it is fresh, or else what is at the address.
    func value(_ key: String, at address: URL) async -> Value? {
        let old = saved()[key]
        if let old, now().timeIntervalSince(old.asked) < lasts(old.value) { return old.value }
        if let asking = asking[key] { return await asking.value ?? old?.value }
        if let restsUntil, restsUntil.timeIntervalSince(now()) > 0 { return old?.value }
        let task = Task { await ask(address) }
        asking[key] = task
        let value = await task.value
        asking[key] = nil
        guard let value else { return old?.value }
        keep(value, for: key)
        return value
    }

    private func ask(_ address: URL) async -> Value? {
        guard let (status, answer) = try? await fetch(address) else { return nil }
        if 200..<300 ~= status { return read(answer) }
        if status == 404 { return absent }
        // It is refused, too much, or the site has trouble. None of that is better a second later.
        if status == 403 || status == 429 || status >= 500 { restsUntil = now().addingTimeInterval(15 * 60) }
        return nil
    }

    private func saved() -> [String: Kept] {
        if let kept { return kept }
        let stored = (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode([String: Kept].self, from: $0) } ?? [:]
        kept = stored
        return stored
    }

    private func keep(_ value: Value, for key: String) {
        var all = saved()
        all[key] = Kept(value: value, asked: now())
        if all.count > limit {
            let oldest = all.sorted { $0.value.asked.timeIntervalSince1970 < $1.value.asked.timeIntervalSince1970 }
            for (key, _) in oldest.prefix(all.count - limit) { all[key] = nil }
        }
        kept = all
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(all).write(to: file, options: .atomic)
    }
}

/// Lists on the internet that anyone may ask. They only ever get a title's number or name, a genre or a country, and
/// nothing else about the viewer.
enum PublicList {
    typealias Fetch = @Sendable (URL) async throws -> (status: Int, answer: Data)

    private static let session: URLSession = {
        let settings = URLSessionConfiguration.ephemeral
        settings.urlCache = nil
        settings.httpCookieStorage = nil
        settings.timeoutIntervalForRequest = 10
        settings.timeoutIntervalForResource = 30
        return URLSession(configuration: settings)
    }()

    static let live: Fetch = { address in
        let (answer, response) = try await session.data(from: place(of: address))
        guard let response = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
        // TVmaze sometimes says where a series is in a way of its own, which nothing follows by itself.
        if 300..<400 ~= response.statusCode, let place = response.value(forHTTPHeaderField: "x-redirect").flatMap({ URL(string: $0, relativeTo: address) }),
           place.host() == address.host(), place.path() != address.path(), var parts = URLComponents(url: place, resolvingAgainstBaseURL: true) {
            parts.scheme = address.scheme
            if let next = parts.url { return try await live(next) }
        }
        return (response.statusCode, answer)
    }

    /// For the one that wants its question in the body.
    static let post: Charts.Post = { address, question in
        var request = URLRequest(url: place(of: address))
        request.httpMethod = "POST"
        request.httpBody = question
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let (answer, response) = try await session.data(for: request)
        guard let response = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
        return (response.statusCode, answer)
    }

    private static func place(of address: URL) -> URL {
        #if DEBUG
        if let base = CoreNetwork.demoServer, let moved = CoreNetwork.moved(address, to: base) { return moved }
        #endif
        return address
    }
}
