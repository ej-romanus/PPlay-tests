import Foundation

/// The episode that a download's detail tells about, such as "S1 E4, Line of Sight" or "S2 E1 (25), Reply".
struct EpisodeName: Equatable {
    var season: Int
    var episode: Int
    /// From the first episode of the series on, for anime.
    var overall: Int?
    var name: String?

    init?(_ detail: String?) {
        guard let match = detail?.wholeMatch(of: #/S(\d{1,6}) E(\d{1,6})(?: \((\d{1,6})\))?(?:, (.+))?/#),
              let season = Int(match.1), let episode = Int(match.2) else { return nil }
        (self.season, self.episode, overall, name) = (season, episode, match.3.flatMap { Int($0) }, match.4.map(String.init))
    }

    /// "4. Line of Sight"
    var line: String { name.map { "\(episode). \($0)" } ?? tr("Episode \(episode)") }
}

extension Download {
    var episode: EpisodeName? { EpisodeName(about.detail) }
    var isEpisode: Bool { title.isSeries || episode != nil }

    /// A series, or "Kestrel Station, S1 E4" for one of its episodes.
    var fullName: String { [title.name, episode.map { "S\($0.season) E\($0.episode)" }].compactMap { $0 }.joined(separator: ", ") }
}

extension Download.State {
    var isFailed: Bool { if case .failed = self { true } else { false } }
}

extension [Download] {
    /// Those that could go: played from here to the end, or films that the account counts as watched.
    func watched(films: Set<String>) -> [Download] { filter { $0.isPlayable && ($0.isSeen == true || !$0.isEpisode && films.contains($0.title.id)) } }

    /// The film or episode, if all of it is here.
    func finished(_ title: TitleRef) -> Download? {
        // Which episode comes next isn't known without a video, but there is only one film.
        if title.video == nil, title.isSeries { return nil }
        return first {
            $0.isPlayable && $0.title.id == title.id && $0.title.type == title.type
                && (title.video == nil ? !$0.isEpisode : $0.title.video == title.video)
        }
    }

    /// The ids of those of which all is here.
    func finished(among titles: [TitleRef]) -> Set<String> { Set(titles.filter { finished($0) != nil }.map(\.id)) }
}

/// A film, or the episodes of one series.
struct DownloadGroup: Identifiable, Equatable {
    var id: String
    var items: [Download]

    var bytes: Int64 { items.reduce(0) { $0 + $1.bytes } }

    /// In the order of the downloads. Episodes are in their own order.
    static func all(of items: [Download]) -> [DownloadGroup] {
        var groups: [DownloadGroup] = []
        for item in items {
            let id = "\(item.title.type)/\(item.title.id)"
            if item.isEpisode, let place = groups.firstIndex(where: { $0.id == id }) { groups[place].items.append(item) }
            else { groups.append(DownloadGroup(id: item.isEpisode ? id : item.id.uuidString, items: [item])) }
        }
        return groups.map { group in
            func place(_ item: Download) -> Int { item.episode.map { $0.season * 1_000_000 + $0.episode } ?? .max }
            let inOrder = group.items.enumerated().sorted { (place($0.element), $0.offset) < (place($1.element), $1.offset) }
            return DownloadGroup(id: group.id, items: inOrder.map(\.element))
        }
    }

    /// The one the viewer was last at, or else the first.
    func next(after last: String?) -> Download? { items.first { last != nil && $0.title.video == last } ?? items.first }

    /// "Episodes 2 and 3, 4.6 GB", or "2026, 3.1 GB" for a film.
    var note: String {
        guard items.first?.isEpisode == true else {
            return [items.first?.about.detail, DownloadWords.size(bytes)].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")
        }
        return tr("\(DownloadWords.episodes(items.map(\.episode))), \(DownloadWords.size(bytes))")
    }
}

/// The room on the device, in parts of all of it.
struct DownloadRoom: Equatable {
    var others: Double
    var own: Double

    init(used: Int64, free: Int64, total: Int64?) {
        let all = Double(Swift.max(total ?? 0, used + free))
        (others, own) = (0, 0)
        guard all > 0 else { return }
        own = Double(used) / all
        others = Swift.max(0, 1 - own - Double(free) / all)
    }
}

enum DownloadWords {
    /// "11.5 GB" or "640 MB", counted as add-ons count the size of a source.
    static func size(_ bytes: Int64) -> String {
        let megabytes = Double(max(0, bytes)) / Double(1 << 20)
        if megabytes < 1000 { return tr("\(bytes > 0 ? max(1, Int(megabytes.rounded())) : 0) MB") }
        let tenths = Int((megabytes / 1024 * 10).rounded())
        return tenths % 10 == 0 || tenths >= 1000 ? tr("\(Int((Double(tenths) / 10).rounded())) GB") : tr("\(tenths / 10).\(tenths % 10) GB")
    }

    /// Never 100 before all of it is there.
    static func percent(_ download: Download) -> Int? { download.share.map { min(99, Int($0 * 100)) } }

    /// "62% of 2.3 GB, 4 min left"
    static func state(_ download: Download) -> String {
        let part = download.size.flatMap { size in percent(download).map { "\($0)%" }.map { tr("\($0) of \(self.size(size))") } }
        return switch download.state {
        case .waiting where download.isRenewing == true: tr("Getting a new link")
        case .waiting: download.bytes > 0 ? tr("Waiting at \(part ?? size(download.bytes))") : tr("Waiting")
        case .running: [part ?? tr("\(size(download.bytes)) so far"), left(download)?.afterComma].compactMap { $0 }.joined(separator: ", ")
        case .paused: tr("Paused at \(part ?? size(download.bytes))")
        case .failed(let why): (why.isEmpty ? tr("It didn’t come through.") : why) + (download.again == nil ? "" : " " + tr("PPlay tries again by itself."))
        case .done: size(download.bytes)
        }
    }

    /// Nothing when it would take days, because then nobody can tell.
    private static func left(_ download: Download) -> String? {
        guard let size = download.size, let speed = download.speed, speed > 0, size > download.bytes else { return nil }
        let minutes = Double(size - download.bytes) / speed / 60
        return minutes < 48 * 60 ? tr("\(HomeWords.length(max(1, Int(minutes.rounded(.up))))) left") : nil
    }

    /// On the button and in the menu of a film or episode.
    static func action(_ download: Download?, isAsking: Bool) -> String {
        guard let download else { return isAsking ? tr("Finding a source") : tr("Download") }
        return switch download.state {
        case .waiting: tr("Waiting to download")
        case .running: [tr("Downloading"), percent(download).map { "\($0)%" }].compactMap { $0 }.joined(separator: " ")
        case .paused: tr("Download paused")
        case .failed: tr("Download failed")
        case .done: tr("Downloaded")
        }
    }

    /// How many episodes still need a source.
    static func finding(_ count: Int, isOffline: Bool) -> String {
        if isOffline { return tr("\(count: count) wait for a connection") }
        return tr("Finding \(count: count) sources")
    }

    /// "Episodes 2 and 3", "Season 2, episodes 1 to 4" or "7 episodes".
    static func episodes(_ names: [EpisodeName?]) -> String {
        let known = names.compactMap { $0 }, numbers = Set(known.map(\.episode)).sorted()
        guard let season = known.first?.season, known.count == names.count, known.allSatisfy({ $0.season == season }),
              let first = numbers.first, let last = numbers.last else { return tr("\(count: names.count) episodes") }
        let list: String
        if numbers.count > 2, last - first == numbers.count - 1 { list = tr("\(first) to \(last)") }
        else if numbers.count > 4 { return tr("\(count: names.count) episodes") }
        else if numbers.count == 1 { list = "\(first)" }
        else { list = Words.list(numbers.map(String.init)) }
        if numbers.count == 1 {
            return season == 1 ? tr("Episode \(list)") : season == 0 ? tr("Specials, episode \(list)") : tr("Season \(season), episode \(list)")
        }
        return season == 1 ? tr("Episodes \(list)") : season == 0 ? tr("Specials, episodes \(list)") : tr("Season \(season), episodes \(list)")
    }
}
