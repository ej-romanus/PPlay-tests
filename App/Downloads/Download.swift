import Foundation

/// One film or episode that is kept on this device, or on its way there.
struct Download: Identifiable, Codable, Equatable {
    enum State: Codable, Equatable {
        /// Its turn hasn't come, or it waits for Wi-Fi.
        case waiting
        case running, paused
        /// Why, in words for the viewer. It can be tried again.
        case failed(String)
        case done
    }

    /// Where it comes from.
    struct Origin: Codable, Equatable {
        var source: String
        /// For the core, which can play the source again from this after it is gone from the screen.
        var saved: String
        /// Not for a torrent.
        var url: URL?
        var headers: [String: String] = [:]
        var magnet: Magnet?
        /// The file's name, as far as the add-on told it.
        var file: String?
        /// Where add-ons still have to be asked for subtitles.
        var asksSubtitles: [URL] = []
        var offered: [Offered] = []
        /// The viewer chose this source by hand, so no other takes its place. `nil` for downloads from before that was kept.
        var isPicked: Bool?
        /// The add-on's name.
        var addon: String?
        /// Where add-ons were asked for subtitles, also after they answered. The next episode's are found the same way.
        var subtitlesFrom: [URL]?
        /// The episode before it was watched from the device, and the viewer wants the next ones there too.
        var cameByItself: Bool?
        /// How large the add-on said it is.
        var promised: Int64?
    }

    struct Offered: Codable, Hashable {
        var url: URL
        var title: String
        var language: String
    }

    struct Subtitles: Codable, Equatable {
        /// In the downloads' folder, which moves when the app is updated.
        var file: String
        var title: String
        var language: String
    }

    let id: UUID
    var title: TitleRef
    var about: FilmAbout
    var state = State.waiting
    var bytes: Int64 = 0
    var size: Int64?
    /// Bytes per second, while it runs.
    var speed: Double?
    /// Until all of it is here, as long as `speed` is known.
    var minutesLeft: Int?

    var origin: Origin
    /// In the downloads' folder, once it is done.
    var file: String?
    var subtitles: [Subtitles] = []
    /// Where the viewer stopped, for a title that the account can't remember.
    var place: TimeInterval = 0
    /// While it waits: a new link is being asked for.
    var isRenewing: Bool?
    /// Why it failed can pass by itself. PPlay tries again after this.
    var again: Date?
    /// It stopped because the device is too full, and goes on once there is room.
    var lacksRoom: Bool?
    /// It was played from here to its end.
    var isSeen: Bool?
    /// Where it was made and what kind of film it is, which tell the language that it starts in. Without a connection nobody else says that.
    /// `nil` for downloads from before that was kept.
    var countries: [String]?, genres: [String]?

    var isPlayable: Bool { state == .done }

    /// From 0 to 1. `nil` while the size isn't known.
    var share: Double? {
        guard let size, size > 0 else { return state == .done ? 1 : nil }
        return min(1, Double(bytes) / Double(size))
    }

    /// What it will still take, as far as anyone knows.
    var missing: Int64 { max(0, (size ?? 0) - bytes) }

    var isMoving: Bool { state == .running || state == .waiting }
}

extension Download {
    /// What it takes to list and play it once it is complete. Even a poster's address can have the viewer's key for its service in it.
    var withoutLinks: Download {
        var plain = self
        plain.origin = Origin(source: "", saved: "")
        (plain.title.poster, plain.title.background) = (nil, nil)
        (plain.about.art, plain.about.poster, plain.about.logo) = (nil, nil, nil)
        return plain
    }

    /// For what another version of PPlay left out of the list. Something new here needs a value in it, also inside what is optional.
    static let example = Download(id: UUID(), title: TitleRef(type: "movie", id: "", name: ""), about: FilmAbout(title: ""), state: .paused, minutesLeft: 0,
                                  origin: Origin(source: "", saved: "", magnet: .example, offered: [Offered(url: URL(filePath: "/"), title: "", language: "")], promised: 0),
                                  subtitles: [Subtitles(file: "", title: "", language: "")], lacksRoom: false, isSeen: false, countries: [], genres: [])
    static let needed = ["id", "origin.magnet.hash", "origin.offered.url", "subtitles.file"]
}

enum DownloadProblem: LocalizedError, Equatable {
    case notAFile, noAddress, noRoom, refused(Int), cutShort, notReady

    var errorDescription: String? {
        switch self {
        case .notAFile: tr("This source can’t be downloaded, because it isn’t one file. Pick another one.")
        case .noAddress: tr("This source has no address that PPlay can download from.")
        case .noRoom: tr("There isn’t enough room for this. Make some space, or leave less free in Downloads.")
        case .refused(404), .refused(410), .refused(403), .refused(401): tr("This link no longer works. Pick the source again.")
        case .refused(let status): tr("The server didn’t give the film. It answered \(status).")
        case .cutShort: tr("The connection was lost before the film was complete.")
        case .notReady: StandInClip.reason
        }
    }

    /// Whether the source itself is no good any more. A new link can help, and time can't.
    var isAboutTheLink: Bool {
        switch self {
        case .notAFile, .noAddress: true
        case .refused(let status): (400..<500).contains(status) && ![408, 425, 429].contains(status)
        case .noRoom, .cutShort, .notReady: false
        }
    }

    /// Playlists and web pages answer like any file would.
    static func of(_ response: URLResponse?) -> DownloadProblem? {
        if let status = (response as? HTTPURLResponse)?.statusCode, !(200...299).contains(status) { return .refused(status) }
        let type = response?.mimeType?.lowercased() ?? ""
        return type.hasPrefix("text/") || type.contains("mpegurl") || type.contains("dash+xml") || type.contains("json") ? .notAFile : nil
    }
}

extension Download {
    /// The ending that belongs to the film. Players read what is inside, but not every one of them does so first.
    static func ending(_ names: [String?], type: String?) -> String {
        for case let name? in names {
            let ending = (name as NSString).pathExtension.lowercased()
            if TorrentFile.videos.contains(ending) { return ending }
        }
        return switch type?.lowercased() {
        case "video/mp4": "mp4"
        case "video/quicktime": "mov"
        default: "mkv"
        }
    }

    /// All that came with the source, and from the add-ons only the viewer's languages, a few of each.
    static func wanted(_ own: [Offered], _ more: [Offered], languages: [String] = [PlaybackSettings.subtitles()] + Locale.preferredLanguages) -> [Offered] {
        let mine = Set(languages.map { Spoken.code($0) } + ["en"])
        var counts: [String: Int] = [:], seen = Set(own.map(\.url))
        return own.prefix(10) + more.filter {
            let language = Spoken.code($0.language)
            guard mine.contains(language), counts[language, default: 0] < 3, seen.insert($0.url).inserted else { return false }
            counts[language, default: 0] += 1
            return true
        }
    }
}
