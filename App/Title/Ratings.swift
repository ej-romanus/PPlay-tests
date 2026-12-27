import Foundation

/// What a site thinks of a film or series, written as people know it from there.
struct Rating: Codable, Equatable, Identifiable, Sendable {
    /// In the order they are shown.
    enum Site: String, Codable, CaseIterable, Sendable {
        case imdb, metacritic, rottenTomatoes, letterboxd

        var name: String {
            switch self {
            case .imdb: "IMDb"
            case .metacritic: "Metacritic"
            case .rottenTomatoes: "Rotten Tomatoes"
            case .letterboxd: "Letterboxd"
            }
        }
    }

    var site: Site
    var value: String

    var id: Site { site }

    /// The site's own mark among the pictures. IMDb's is drawn, because it is lettering.
    var mark: String? {
        switch site {
        case .imdb: nil
        case .metacritic: "mark-metacritic"
        // Below 60% the site's tomato is a green splash.
        case .rottenTomatoes: (Int(value.prefix { $0.isNumber }) ?? 0) < 60 ? "mark-tomato-rotten" : "mark-tomato-fresh"
        case .letterboxd: "mark-letterboxd"
        }
    }
}

extension [Rating] {
    /// "82"
    var metacritic: String? { first { $0.site == .metacritic }?.value }
    /// Those without a place beside the year.
    var below: [Rating] { filter { $0.site != .imdb && $0.site != .metacritic } }
}

extension Rating {
    /// The one that comes with a title's details. Add-ons write "8.4", "8.4/10" or nothing.
    static func imdb(_ text: String?) -> Rating? {
        guard let first = text?.split(separator: "/").first, let value = number(String(first)), value > 0, value <= 10 else { return nil }
        return Rating(site: .imdb, value: short(value))
    }

    /// The other sites' ratings out of an answer from MDBList, or `nil` when it isn't an answer about a title.
    static func read(_ answer: Data) -> [Rating]? {
        guard let title = try? JSONSerialization.jsonObject(with: answer) as? [String: Any], let list = title["ratings"] as? [Any] else { return nil }
        let entries = list.compactMap { $0 as? [String: Any] }
        return [Site.metacritic, .rottenTomatoes, .letterboxd].compactMap { site in
            guard let entry = entries.first(where: { ($0["source"] as? String)?.lowercased() == source(of: site) }) else { return nil }
            return text(site, value: number(entry["value"]), score: number(entry["score"]), votes: number(entry["votes"]))
                .map { Rating(site: site, value: $0) }
        }
    }

    /// What MDBList calls them. The audiences' ratings have names of their own.
    private static func source(of site: Site) -> String {
        switch site {
        case .imdb: "imdb"
        case .metacritic: "metacritic"
        case .rottenTomatoes: "tomatoes"
        case .letterboxd: "letterboxd"
        }
    }

    /// `value` counts as the site does, `score` always to 100. Without votes, 0 means that there is no rating.
    private static func text(_ site: Site, value: Double?, score: Double?, votes: Double?) -> String? {
        let isRated = (votes ?? 0) > 0
        func usable(_ number: Double?, to top: Double) -> Double? { number.flatMap { ($0 > 0 || isRated) && 0...top ~= $0 ? $0 : nil } }
        switch site {
        case .imdb: return usable(value, to: 10).map(short)
        case .metacritic: return (usable(value, to: 100) ?? usable(score, to: 100)).map { "\(Int($0.rounded()))" }
        case .rottenTomatoes: return (usable(value, to: 100) ?? usable(score, to: 100)).map { "\(Int($0.rounded()))%" }
        case .letterboxd: return (usable(value, to: 5) ?? usable(score, to: 100).map { $0 / 20 }).map(short)
        }
    }

    /// Numbers sometimes come as text, or as "N/A".
    private static func number(_ value: Any?) -> Double? {
        let number = (value as? Double) ?? (value as? String).flatMap { Double($0.trimmingCharacters(in: .whitespaces)) }
        return number.flatMap { $0.isFinite ? $0 : nil }
    }

    private static func short(_ value: Double) -> String { String(format: "%.1f", value) }
}

/// Asks MDBList for the ratings that don't come with a title, with the viewer's own key. Without one it asks MDBList nothing, and
/// an open list only for Metacritic's.
///
/// Whatever goes wrong only leaves ratings out. Neither the key nor an address with it is ever logged or kept.
actor RatingsLibrary {
    typealias Fetch = @Sendable (URL) async throws -> (status: Int, answer: Data)

    private struct Kept: Codable {
        var ratings: [Rating]
        var asked: Date
    }

    static let lasts: TimeInterval = 7 * 24 * 60 * 60
    /// For a title that has none yet.
    static let emptyLasts: TimeInterval = 24 * 60 * 60
    /// After the key was refused or has no requests left.
    static let rest: TimeInterval = 15 * 60

    private let file: URL
    private let key: @Sendable () -> String?
    private let fetch: Fetch
    /// Metacritic's score of a title by its IMDb id, from somewhere that needs no key.
    private let openScore: @Sendable (String) async -> Rating?
    private let now: @Sendable () -> Date
    private var kept: [String: Kept]?
    private var asking: [String: Task<[Rating]?, Never>] = [:]
    private var refused: (key: String, until: Date)?
    /// Counts how often everything was forgotten, so that a late answer isn't kept after all.
    private var round = 0

    init(file: URL, key: @escaping @Sendable () -> String?, fetch: @escaping Fetch,
         openScore: @escaping @Sendable (String) async -> Rating? = { _ in nil }, now: @escaping @Sendable () -> Date = { Date() }) {
        (self.file, self.key, self.fetch, self.openScore, self.now) = (file, key, fetch, openScore, now)
    }

    /// Everything but IMDb's, which comes with the title.
    func ratings(for title: TitleRef) async -> [Rating] {
        let ratings = await listed(title)
        guard ratings.metacritic == nil, Self.kind(title) != nil, let score = await openScore(title.id) else { return ratings }
        return [score] + ratings
    }

    /// What MDBList has.
    private func listed(_ title: TitleRef) async -> [Rating] {
        guard let kind = Self.kind(title), let key = key() else { return [] }
        let id = title.id
        if let known = saved()[id], now().timeIntervalSince(known.asked) < (known.ratings.isEmpty ? Self.emptyLasts : Self.lasts) {
            return known.ratings
        }
        if let asking = asking[id] { return await asking.value ?? [] }
        if let refused, refused.key == key, now() < refused.until { return [] }
        guard let address = Self.address("imdb/\(kind)/\(id)", key: key) else { return [] }
        let task = Task { await ask(address, key: key) }
        asking[id] = task
        let round = round, ratings = await task.value
        guard round == self.round else { return [] }
        asking[id] = nil
        if let ratings { keep(ratings, for: id) }
        return ratings ?? []
    }

    /// For when the key is taken away.
    func forget() {
        round += 1
        (kept, asking, refused) = ([:], [:], nil)
        try? FileManager.default.removeItem(at: file)
    }

    enum Answer: Equatable, Sendable { case works, refused, unreachable }

    /// Asks once whether a key is good, without naming a title.
    func check(_ key: String) async -> Answer {
        guard let address = Self.address("user", key: key), let status = try? await fetch(address).status else { return .unreachable }
        return switch status {
        // Good, but used up for today.
        case 200..<300, 429: .works
        case 401, 403: .refused
        default: .unreachable
        }
    }

    // MARK: Asking

    private func ask(_ address: URL, key: String) async -> [Rating]? {
        guard let (status, answer) = try? await fetch(address) else { return nil }
        switch status {
        case 200..<300: return Rating.read(answer)
        case 401, 403, 429: refused = (key, now().addingTimeInterval(Self.rest))
        default: break
        }
        return nil
    }

    /// Only IMDb's own ids are sent. An add-on's can say more about the viewer.
    private static func kind(_ title: TitleRef) -> String? {
        guard title.id.wholeMatch(of: #/tt[0-9]{1,12}/#) != nil else { return nil }
        return switch title.type {
        case "movie": "movie"
        case "series": "show"
        default: nil
        }
    }

    private static func address(_ path: String, key: String) -> URL? {
        let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")
        guard let key = key.addingPercentEncoding(withAllowedCharacters: plain), !key.isEmpty else { return nil }
        return URL(string: "https://api.mdblist.com/\(path)?apikey=\(key)")
    }

    // MARK: Keeping

    private func saved() -> [String: Kept] {
        if let kept { return kept }
        let stored = (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode([String: Kept].self, from: $0) } ?? [:]
        let fresh = stored.filter { now().timeIntervalSince($0.value.asked) < Self.lasts }
        kept = fresh
        return fresh
    }

    private func keep(_ ratings: [Rating], for id: String) {
        var all = saved()
        all[id] = Kept(ratings: ratings, asked: now())
        kept = all
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(all).write(to: file, options: .atomic)
    }
}
