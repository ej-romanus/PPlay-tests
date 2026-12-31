import Foundation

/// A subtitle file on OpenSubtitles, as Stremio's open list of them says it. That list needs no account and no key.
struct OnlineSubtitle: Equatable, Identifiable, Sendable {
    /// Under which name the player lists what came from here.
    static let site = "OpenSubtitles"

    var url: URL
    /// As the site writes it, such as "eng" or "pob".
    var language: String
    /// What the file is called, which mostly says which copy of the film it was made for. Empty if it isn't known.
    var name: String
    /// Who made that copy.
    var group: String?

    var id: URL { url }
    /// It also has the sounds, for someone who can't hear them.
    var isForDeaf: Bool { name.range(of: #"\b(SDH|HI|CC)\b"#, options: .regularExpression) != nil }

    /// The name stays out of it: "Signs" and "Director's Cut" in the name of a film say nothing about its subtitles.
    var forPlayer: PlayerItem.Subtitle { PlayerItem.Subtitle(url: url, title: isForDeaf ? "SDH" : "", language: language, addon: Self.site) }

    /// Where the list of a film or an episode is. `nil` for what isn't known by its number on IMDb.
    static func address(for video: VideoNumber) -> URL? {
        guard video.site == .imdb else { return nil }
        let root = "https://opensubtitles-v3.strem.io/subtitles"
        guard video.isSeries else { return URL(string: "\(root)/movie/\(video.number).json") }
        guard let season = video.season, let episode = video.episode else { return nil }
        return URL(string: "\(root)/series/\(video.number)%3A\(season)%3A\(episode).json")
    }

    /// `nil` for something that is no answer. A site can say anything, so only what can be used of it counts.
    static func read(_ answer: Data) -> [OnlineSubtitle]? {
        guard let json = try? JSONSerialization.jsonObject(with: answer) as? [String: Any], let list = json["subtitles"] as? [Any] else { return nil }
        var seen: Set<URL> = []
        return list.prefix(2000).compactMap { $0 as? [String: Any] }.compactMap { one in
            guard let url = (one["url"] as? String).flatMap({ URL(address: $0) }), ["http", "https"].contains(url.scheme?.lowercased()), url.host() != nil,
                  seen.insert(url).inserted else { return nil }
            let words = { (key: String) in (one[key] as? String).map { String($0.prefix(200)).trimmingCharacters(in: .whitespacesAndNewlines) } ?? "" }
            let file = words("subtitleFileName"), group = words("releaseGroup")
            return OnlineSubtitle(url: url, language: words("lang"), name: file.isEmpty ? words("movieReleaseName") : ReleaseName.withoutEnding(file),
                                  group: group.isEmpty ? nil : group)
        }
    }
}

/// How well a subtitle file goes with the copy of the film that plays. Its lines come at the right time if it was made for the same one.
enum SubtitleMatch: Int, Comparable, Sendable {
    case other, unknown
    /// Both are from a disc, or both from a streaming service.
    case alike
    /// The same people made that copy.
    case same

    static func < (a: SubtitleMatch, b: SubtitleMatch) -> Bool { a.rawValue < b.rawValue }

    /// For the list. `nil` when there is nothing good to say.
    var words: String? {
        switch self {
        case .same: tr("Made for this copy")
        case .alike: tr("Made for a similar copy")
        case .other, .unknown: nil
        }
    }
}

/// What the name of a film's file says about where it comes from.
struct ReleaseName: Equatable, Sendable {
    private enum Origin { case disc, web, tv }

    private let plain: String
    private let words: Set<String>
    private let origin: Origin?
    private let group: String?

    /// - Parameter file: with or without its ending.
    init(_ file: String) {
        let name = Self.withoutEnding(file)
        plain = FilmName.plain(name)
        words = Set(name.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init))
        origin = switch SourceText(name, as: .file).making {
        case .disc, .remux, .encode, .copyOfCopy: .disc
        case .web, .webRip: .web
        case .tv: .tv
        case .dvd, nil: nil
        }
        // "Film.2014.1080p.BluRay.x264-GROUP", also with "[site]" behind it.
        group = name.firstMatch(of: #/-([A-Za-z0-9]{2,20})(?:\[[^\]]*\])?$/#).map { $0.1.lowercased() }
    }

    func match(_ subtitle: OnlineSubtitle) -> SubtitleMatch {
        guard !subtitle.name.isEmpty else { return .unknown }
        let other = ReleaseName(subtitle.name)
        if !plain.isEmpty, plain == other.plain { return .same }
        // A longer or shorter cut never fits, whoever made it.
        if cut != other.cut { return .other }
        let mine = origin, theirs = other.origin
        if let mine, let theirs, mine != theirs { return .other }
        // Some file names go on after the group, as in "DAA-HI", so the site's own word for it counts first.
        if let group, let maker = (subtitle.group ?? other.group)?.lowercased(), maker == group { return .same }
        return mine != nil && mine == theirs ? .alike : .unknown
    }

    private static let cuts: Set = ["extended", "unrated", "uncut", "theatrical", "redux", "director", "directors"]
    private var cut: Set<String> { Set(words.intersection(Self.cuts).map { $0 == "directors" ? "director" : $0 }).subtracting(["theatrical"]) }

    static func withoutEnding(_ file: String) -> String {
        let ending = (file as NSString).pathExtension.lowercased()
        return SourceText.endings.contains(ending) || ["srt", "ass", "ssa", "vtt", "sub", "txt"].contains(ending) ? (file as NSString).deletingPathExtension : file
    }

    /// What to look for when only a file's name is known: "Big Buck Bunny" from "Big.Buck.Bunny.2008.1080p.mkv", with the episode if it says one.
    static func guess(_ file: String) -> (name: String, season: Int?, episode: Int?, year: Int?) {
        var name = withoutEnding(file).replacing(#/^\[[^\]]*\]\s*/#, with: "")
        var number: (Int, Int)?, year: Int?
        if let found = name.firstMatch(of: #/(?i)(?:^|[ ._(\[-])s(\d{1,2})[ ._-]?e(\d{1,3})(?![0-9])/#), let season = Int(found.1), let episode = Int(found.2) {
            number = (season, episode)
            name = String(name[..<found.range.lowerBound])
        }
        // The year ends it, unless the title begins with one, and so does anything about the picture.
        if let end = name.firstMatch(of: #/(?i)[ ._(\[-]+(?:((?:19|20)\d\d)|\d{3,4}p|4k|uhd|bluray|web(?:-?dl|rip)?|hdtv|dvdrip|x26[45])(?![a-z0-9])/#) {
            year = end.output.1.flatMap { Int($0) }
            name = String(name[..<end.range.lowerBound])
        }
        return (LinkParser.tidy(name).trimmingCharacters(in: CharacterSet(charactersIn: " -([")), number?.0, number?.1, year)
    }
}
