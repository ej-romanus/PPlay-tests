import Foundation

/// A copy of an anime that SeaDex lists. People there compare every copy there is, and name the best.
struct AnimeRelease: Codable, Equatable, Sendable {
    struct File: Codable, Equatable, Sendable {
        var name: String
        var size: Int64
    }

    /// The season or film on AniList.
    var entry: Int
    /// Who made it.
    var group: String
    /// The others are good too, and mostly smaller.
    var isBest: Bool
    /// `nil` for one that isn't shared in public.
    var hash: String?
    var files: [File]

    private static let films: Set = ["mkv", "mp4", "m4v", "avi", "ts", "m2ts"]

    /// `nil` when it isn't an answer from SeaDex.
    static func read(_ answer: Data) -> [AnimeRelease]? {
        guard let json = try? JSONSerialization.jsonObject(with: answer) as? [String: Any], let items = json["items"] as? [Any] else { return nil }
        return items.compactMap { $0 as? [String: Any] }.flatMap { item -> [AnimeRelease] in
            guard let entry = item["alID"] as? Int, let found = (item["expand"] as? [String: Any])?["trs"] as? [Any] else { return [] }
            return found.compactMap { $0 as? [String: Any] }.compactMap { one -> AnimeRelease? in
                // Something is wrong with it, as they found out later.
                if (one["tags"] as? [Any] ?? []).contains(where: { ($0 as? String)?.lowercased() == "broken" }) { return nil }
                let hash = (one["infoHash"] as? String)?.lowercased()
                let files = (one["files"] as? [Any] ?? []).compactMap { $0 as? [String: Any] }.compactMap { file -> File? in
                    guard let path = file["name"] as? String, films.contains((path as NSString).pathExtension.lowercased()) else { return nil }
                    return File(name: (path as NSString).lastPathComponent, size: (file["length"] as? NSNumber)?.int64Value ?? 0)
                }
                return AnimeRelease(entry: entry, group: one["releaseGroup"] as? String ?? "", isBest: one["isBest"] as? Bool ?? false,
                                    hash: hash.flatMap { $0.count == 40 && $0.allSatisfy(\.isHexDigit) ? $0 : nil }, files: files)
            }
        }
    }
}

/// What SeaDex says about one film or episode, ready to compare many sources with.
final class ReleaseAdvice: Sendable, Equatable {
    /// How a source stands there. Less is better.
    enum Rank: Int, Sendable, Comparable {
        case best, good

        static func < (a: Rank, b: Rank) -> Bool { a.rawValue < b.rawValue }

        /// For the list of sources.
        var name: String { self == .best ? tr("Best on SeaDex") : tr("Listed on SeaDex") }
    }

    /// Copies by one group that look the same from the outside.
    private struct Make: Sendable {
        var group: String
        var lines: Int?
        var origin: Origin?
        var rank: Rank
    }

    private enum Origin: Sendable { case disc, web }

    private let hashes: [String: Rank]
    private let names: [String: Rank]
    private let sizes: [Int64: Rank]
    private let makes: [Make]
    /// What the files are called, for add-ons that shorten their names.
    private let calls: (byHash: [String: String], bySize: [Int64: String])

    /// - Parameter near: the seasons or films that the video can be from. A group that made the best copy of one season needn't
    ///   have made the best of the next, so only these count when there is no more to go on than the group's name.
    init?(_ releases: [AnimeRelease], near: Set<Int>) {
        guard !releases.isEmpty else { return nil }
        var (hashes, names, sizes) = ([String: Rank](), [String: Rank](), [Int64: Rank]())
        var makes: [Make] = [], calls = (byHash: [String: String](), bySize: [Int64: String]())
        for release in releases {
            let rank = release.isBest ? Rank.best : .good
            if let hash = release.hash, let name = release.files.first?.name { calls.byHash[hash] = name }
            if let hash = release.hash { hashes[hash] = min(hashes[hash] ?? rank, rank) }
            for file in release.files {
                let name = Self.plain(file.name)
                if name.count >= 12 { names[name] = min(names[name] ?? rank, rank) }
                if file.size > 50 << 20 { calls.bySize[file.size] = file.name }
                if file.size > 50 << 20 { sizes[file.size] = min(sizes[file.size] ?? rank, rank) }
            }
            if near.contains(release.entry), release.group.count > 1 {
                let name = release.files.first?.name ?? ""
                makes.append(Make(group: release.group.lowercased(), lines: Self.lines(name), origin: Self.origin(name), rank: rank))
            }
        }
        (self.hashes, self.names, self.sizes, self.makes) = (hashes, names, sizes, makes.sorted { $0.rank < $1.rank })
        self.calls = calls
    }

    static func == (a: ReleaseAdvice, b: ReleaseAdvice) -> Bool { a === b }

    /// The name of the same file on SeaDex, or of another one of its release. `nil` unless its hash or its size is there.
    func name(of source: Source) -> String? {
        source.size.flatMap { calls.bySize[$0] } ?? source.hashes.lazy.compactMap { self.calls.byHash[$0] }.first
    }

    /// `nil` for a source that SeaDex doesn't list.
    func rank(of source: Source) -> Rank? {
        if let known = source.hashes.compactMap({ hashes[$0] }).min() { return known }
        if let size = source.size, let known = sizes[size] { return known }
        let texts = [source.file, source.description, source.name].compactMap { $0 }.flatMap { $0.prefix(2000).split(whereSeparator: \.isNewline) }
        if let known = texts.lazy.compactMap({ self.names[Self.plain($0)] }).first { return known }
        guard !makes.isEmpty else { return nil }
        for text in texts.map({ $0.lowercased() }) {
            let lines = Self.lines(text), origin = Self.origin(text)
            let make = makes.first { Self.isBy($0.group, text) && Self.agree($0.lines, lines) && Self.agree($0.origin, origin) }
            if let make { return make.rank }
        }
        return nil
    }

    // MARK: Reading names

    /// The words and numbers of a file's name, without its ending. Add-ons put icons before it, and dots for spaces.
    private static func plain(_ name: some StringProtocol) -> String {
        var name = name.lowercased()
        let ending = (name as NSString).pathExtension
        if ["mkv", "mp4", "m4v", "avi", "ts", "m2ts"].contains(ending) { name = (name as NSString).deletingPathExtension }
        return name.split { !$0.isLetter && !$0.isNumber }.joined(separator: " ")
    }

    /// Groups sign as "[Group] Title - 01" or as "Title.S01E01-Group". Both in small letters.
    static func isBy(_ group: String, _ text: String) -> Bool {
        if text.contains("[\(group)]") || text.contains("(\(group))") { return true }
        guard let sign = text.range(of: "-\(group)", options: .backwards) else { return false }
        return sign.upperBound == text.endIndex || !(text[sign.upperBound].isLetter || text[sign.upperBound].isNumber)
    }

    /// Nothing speaks against it.
    private static func agree<One: Equatable>(_ a: One?, _ b: One?) -> Bool { a == nil || b == nil || a == b }

    private static func lines(_ name: String) -> Int? {
        let name = name.lowercased()
        return [2160, 1080, 720, 576, 480].first { name.contains("\($0)p") || name.contains("x\($0)") || name.contains("\($0)i") }
    }

    private static func origin(_ name: String) -> Origin? {
        let words = Set(name.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init))
        if !words.isDisjoint(with: ["bd", "bluray", "blu", "bdrip", "bdremux", "remux", "dvd", "dvdrip"]) { return .disc }
        return words.isDisjoint(with: ["web", "webrip", "webdl", "cr", "amzn", "nf", "dsnp"]) ? nil : .web
    }
}
