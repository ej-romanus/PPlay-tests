import Foundation

enum TorrentProblem: LocalizedError, Equatable {
    case nobody, noVideo, failed(String)

    var errorDescription: String? {
        switch self {
        case .nobody: tr("Nobody who shares this can be reached right now. Try again later.")
        case .noVideo: tr("This link leads to files, but none of them is a video.")
        case .failed(let reason): Self.isSentence(reason) ? tr(known: reason) : tr("It couldn’t be opened. Try again, or pick another source.")
        }
    }

    /// The engine writes some for viewers, and gives on what the system said to it for the rest.
    private static func isSentence(_ reason: String) -> Bool { AppLanguage.isEnglish ? reason.hasSuffix(".") : AppLanguage.find(reason) != nil }
}

struct TorrentFile: Identifiable, Equatable {
    let index: Int
    let name, path: String
    let length: Int64

    var id: Int { index }
    var title: String { LinkParser.title(ofFile: name) }
    var isVideo: Bool { Self.videos.contains((name as NSString).pathExtension.lowercased()) }

    static let videos: Set = ["mkv", "mp4", "m4v", "mov", "webm", "avi", "ts", "m2ts", "wmv", "mpg", "mpeg", "flv", "ogv"]
}

/// What the engine says about a torrent.
struct TorrentStats: Decodable, Equatable {
    struct File: Decodable, Equatable {
        let name, path: String
        let length: Int64
    }

    /// People it is connected to, and people it has heard of.
    var peers = 0, unique = 0
    /// Bytes per second.
    var downloadSpeed = 0.0
    /// How much of the film is on this device, from 0 to 1.
    var streamProgress: Double?
    var files: [File] = []
    /// The largest video, or the largest file if there is no video.
    var guessedFileIdx: Int?
    /// Why the download stopped, such as on a full device.
    var error: String?

    var words: String {
        peers == 0 ? Self.looking : tr("\(count: peers) people, \(speed)")
    }

    /// Said wherever such a source is about to play.
    static let warning = tr("This comes from other people’s devices, and yours can send parts of it on. They can see your internet address meanwhile.")
    static let looking = tr("Looking for people who share this")

    var rows: [PlaybackInfo.Row] {
        [PlaybackInfo.Row(name: tr("People"), value: tr("\(peers) connected, \(unique) found")),
         PlaybackInfo.Row(name: tr("Download speed"), value: speed),
         PlaybackInfo.Row(name: tr("On this device"), value: (streamProgress ?? 0).formatted(.percent.precision(.fractionLength(0))))]
    }

    private var speed: String { Int64(downloadSpeed).formatted(.byteCount(style: .file, spellsOutZero: false)) + "/s" }
}

/// A torrent whose files are known.
struct Torrent {
    /// In the order they are watched. Samples and other short extras are left out.
    let videos: [TorrentFile]
    /// Nil leaves it to the viewer.
    let chosen: TorrentFile?
    /// Where the engine serves its files.
    let folder: URL

    init(_ stats: TorrentStats, wanted: Int?, folder: URL) throws {
        let all = stats.files.enumerated()
            .map { TorrentFile(index: $0.offset, name: $0.element.name, path: $0.element.path, length: $0.element.length) }
            .filter(\.isVideo)
        guard let main = all.first(where: { $0.index == stats.guessedFileIdx }) else { throw TorrentProblem.noVideo }
        videos = all.filter { $0.index == wanted || $0.length >= main.length / 10 }
            .sorted { $0.path.localizedStandardCompare($1.path) == .orderedAscending }
        chosen = videos.first { $0.index == wanted } ?? (videos.count == 1 ? main : nil)
        self.folder = folder
    }

    func link(to file: TorrentFile) -> URL { folder.appending(path: "\(file.index)") }
}
