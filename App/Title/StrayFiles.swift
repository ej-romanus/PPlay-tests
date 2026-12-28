import Foundation

/// What a source should be: which series it is from, and which episode.
struct WantedFile: Equatable {
    var name: String
    var season: Int?
    var episode: Int?

    init(_ name: String, season: Int? = nil, episode: Int? = nil) { (self.name, self.season, self.episode) = (name, season, episode) }

    init(_ title: TitleRef, video: String?) {
        let number = VideoNumber(title: title, video: video)
        if let episode = number?.episode {
            self.init(title.name, season: number?.season, episode: episode)
            return
        }
        // Other catalogs mostly write them alike: "tvdb:264450:2:1", and "kitsu:7442:5" without a season.
        let parts = title.isSeries ? video?.split(separator: ":").map(String.init) ?? [] : []
        self.init(title.name, season: parts.count > 3 ? Int(parts[parts.count - 2]) : nil, episode: parts.count > 2 ? Int(parts[parts.count - 1]) : nil)
    }
}

/// Finds the sources that are an episode of another series.
///
/// One torrent can hold every series with a similar name, such as all five of Terrace House. Add-ons go by the number of the
/// episode, so for each episode they send a file from every one of those. Only the names of the files tell them apart.
/// Series have many names, in other languages too, so a name alone proves nothing: a file is only a stray beside another one that fits better.
enum StrayFiles {
    /// - Returns: the ids of the strays. What fits best is never one of them.
    static func ids(in sources: Sources, for film: WantedFile) -> Set<String> {
        let wanted = Set(words(film.name))
        guard film.episode != nil, !wanted.isEmpty else { return [] }
        let files = sources.groups.flatMap { group in
            group.items.filter { $0.kind == .link || $0.kind == .torrent }.compactMap { File($0, from: group.id, wanted, film) }
        }
        var strays: Set<String> = [], others: Set<Set<String>> = []
        for beside in Dictionary(grouping: files, by: \.origin).values where beside.count > 1 {
            guard let best = beside.map(\.distance).min(by: { $0.lexicographicallyPrecedes($1) }) else { continue }
            for file in beside where best.lexicographicallyPrecedes(file.distance) {
                strays.insert(file.id)
                if best[0] == 0, file.missing > 0 { others.insert(file.words) }
            }
        }
        // The same series can be there from elsewhere too.
        let isThere = files.contains { $0.missing == 0 && !$0.hasOtherNumber && !strays.contains($0.id) }
        for file in files where file.missing > 0 && (others.contains(file.words) || isThere && file.hasOtherEpisode) { strays.insert(file.id) }
        return strays
    }

    /// The source to stay with. The core goes by the torrent alone, so for the next episode it can come up with a stray.
    static func kept(_ last: String?, in sources: Sources, without strays: Set<String>, for film: WantedFile?) -> String? {
        guard let last, let film, strays.contains(last) else { return last }
        let wanted = Set(words(film.name))
        for group in sources.groups {
            guard let stray = group.items.first(where: { $0.id == last }).flatMap({ File($0, from: group.id, wanted, film) }) else { continue }
            return group.items.first { !strays.contains($0.id) && File($0, from: group.id, wanted, film)?.origin == stray.origin }?.id
        }
        return nil
    }

    /// A source whose file says which episode of what it is.
    private struct File {
        var id: String
        /// Files of one origin were named by the same people.
        var origin: String
        /// Of the series' name.
        var words: Set<String>
        /// So many words of the name that is wanted aren't in it.
        var missing: Int
        var hasOtherNumber: Bool
        /// In the season that is wanted.
        var hasOtherEpisode: Bool
        /// How far it is from what is wanted, compared from left to right.
        var distance: [Int]

        /// `nil` for a file that doesn't say it, and for a name that has nothing of the one that is wanted: it can be the same in another language.
        init?(_ source: Source, from addon: String, _ wanted: Set<String>, _ film: WantedFile) {
            let lines = [source.file, source.description, source.name].compactMap { $0 }.flatMap { $0.prefix(1000).split(whereSeparator: \.isNewline).prefix(3) }
            guard let read = lines.lazy.compactMap({ NumberedName(String($0)) }).first else { return nil }
            words = Set(read.series).subtracting(read.series.filter(StrayFiles.isYear))
            missing = wanted.subtracting(read.series).count
            guard missing < wanted.count, let first = read.series.first else { return nil }
            id = source.id
            // Links don't always say which torrent they are from. Names made alike tell it too.
            origin = source.hashes.isEmpty ? [addon, first, read.rest].joined(separator: "\n") : source.hashes.joined(separator: " ")
            let isSeason = film.season == nil || read.season == film.season, isEpisode = film.episode.map(read.episodes.contains) ?? true
            // Without a season, episodes are often counted from the first one on.
            hasOtherNumber = film.season != nil && !(isSeason && isEpisode)
            hasOtherEpisode = film.season != nil && isSeason && !isEpisode
            distance = [missing, hasOtherNumber ? 1 : 0, words.subtracting(wanted).count]
        }
    }

    /// Without what is written in one name and left out in the next.
    fileprivate static func words(_ text: String) -> [String] {
        text.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: nil).lowercased()
            .filter { !"'’`".contains($0) }.split { !$0.isLetter && !$0.isNumber }.map(String.init).filter { !["x", "and", "the"].contains($0) }
    }

    fileprivate static func isYear(_ word: String) -> Bool { word.count == 4 && Int(word).map { (1900...2099).contains($0) } ?? false }
}

/// "Terrace House - Aloha State - S01E02.mkv", read as a series, a season and its episodes.
private struct NumberedName {
    var series: [String]
    var season: Int
    var episodes: ClosedRange<Int>
    /// What comes after the number.
    var rest: String

    init?(_ line: String) {
        // Folders come before it.
        let name = line.split(separator: "/").last.map(String.init) ?? line
        guard let match = name.firstMatch(of: Self.number), let season = Int(match.1 ?? match.4 ?? ""), let episode = Int(match.2 ?? match.5 ?? "") else { return nil }
        // "[Group] Name (Dual Audio)"
        series = StrayFiles.words(String(name[..<match.range.lowerBound]).replacing(Self.aside, with: " "))
        self.season = season
        let last = match.3.flatMap { Int($0) } ?? episode
        episodes = episode...max(episode, last)
        rest = name[match.range.upperBound...].lowercased()
    }

    /// "S01E02", "S01E02-E03", "s01 e02" and "1x02".
    nonisolated(unsafe) private static let number =
        #/(?i)(?:^|[^a-z0-9])(?:s(\d{1,4})[ ._-]?e(\d{1,4})(?:[ ._-]?e(\d{1,4}))?|(\d{1,2})x(\d{2,3}))(?:v\d)?(?![a-z0-9])/#
    nonisolated(unsafe) private static let aside = #/\[[^\]]*\]|\([^)]*\)/#
}
