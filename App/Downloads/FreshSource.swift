import Foundation

/// Asks the add-on that a download came from once more, for when its link ran out or never was a film. What was kept for the
/// core says which add-on that is and what it was asked, so nobody has to have the title open.
struct FreshSource {
    struct Found: Equatable {
        var url: URL
        var headers: [String: String]
        var file: String?
        var size: Int64?
        /// For the core, if it is another source than before.
        var saved: String?
        /// "1080p", if it is another one.
        var summary: String?
    }

    /// As add-ons write it, and as the core does.
    fileprivate struct Stream: Decodable, Equatable {
        struct Hints: Decodable, Equatable {
            struct Headers: Decodable, Equatable { var request: [String: String]? }
            var filename: String?
            var videoSize: Int64?
            var proxyHeaders: Headers?
        }

        var url: String?
        var name: String?
        var description: String?
        var title: String?
        var behaviorHints: Hints?

        var words: String? { description ?? title }

        /// The same file, though its link can be another.
        func isSame(as other: Stream) -> Bool {
            if let mine = behaviorHints?.filename, let its = other.behaviorHints?.filename {
                let sizes = [behaviorHints?.videoSize, other.behaviorHints?.videoSize].compactMap { $0 }
                return mine == its && Set(sizes).count < 2 && name == other.name
            }
            return name == other.name && words == other.words && (name ?? words) != nil
        }

        /// One that can be fetched as a file.
        var link: URL? {
            guard let url = url.flatMap(URL.init(address:)), ["http", "https"].contains(url.scheme?.lowercased()),
                  !["m3u8", "mpd"].contains(url.pathExtension.lowercased()) else { return nil }
            return url
        }
    }

    /// Where the add-on answers.
    let address: URL
    private let stream: Stream
    private let saved: [String: Any]

    /// `nil` for what says too little to ask again.
    init?(saved text: String) {
        guard let saved = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any],
              let stream: Stream = Self.read(saved["stream"]),
              let request = saved["streamRequest"] as? [String: Any], let base = request["base"] as? String,
              let path = request["path"] as? [String: Any], let type = path["type"] as? String, let id = path["id"] as? String,
              var parts = URLComponents(string: base), ["http", "https"].contains(parts.scheme?.lowercased()),
              parts.percentEncodedPath.hasSuffix("/manifest.json") else { return nil }
        let names = ["stream", type, id].map { $0.addingPercentEncoding(withAllowedCharacters: .alphanumerics.union(.init(charactersIn: "-._~:"))) ?? $0 }
        parts.percentEncodedPath = parts.percentEncodedPath.dropLast("manifest.json".count) + names.joined(separator: "/") + ".json"
        guard let address = parts.url else { return nil }
        (self.address, self.stream, self.saved) = (address, stream, saved)
    }

    /// The same source with a link that wasn't tried, or else another one.
    /// - Parameters:
    ///   - mayChange: the viewer didn't pick this source by hand, so another will do.
    ///   - title: what it should be, so that a file of another series isn't taken for it.
    func choose(from answer: Data, without tried: Set<URL>, mayChange: Bool, of title: TitleRef? = nil, cap: Int64? = nil, on screen: Screen) -> Found? {
        guard let answer = (try? JSONSerialization.jsonObject(with: answer)) as? [String: Any], let all = answer["streams"] as? [Any] else { return nil }
        let streams = all.compactMap { raw -> (raw: Any, stream: Stream, link: URL)? in
            guard let stream: Stream = Self.read(raw), let link = stream.link else { return nil }
            return (raw, stream, link)
        }
        if let same = streams.first(where: { !tried.contains($0.link) && $0.stream.isSame(as: stream) }) { return Self.found(same.stream, same.link) }
        guard mayChange else { return nil }
        let items = streams.enumerated().map { place, one in
            Source(id: "\(place)", kind: .link, name: one.stream.name, description: one.stream.words, file: one.stream.behaviorHints?.filename,
                   size: one.stream.behaviorHints?.videoSize, hashes: Self.hashes(in: one.link))
        }
        // What was tried still tells the others apart.
        let used = Set(items.indices.filter { tried.contains(streams[$0].link) }.map { items[$0].id })
        let sources = Sources(video: "", groups: [.init(id: "", addon: "", state: .ready, items: items)])
        let taste = SourceTaste(aim: .compatibility, film: title.map { WantedFile($0, video: $0.video) }, isKept: true, cap: cap)
        guard let best = SourceChooser.ranked(sources, on: screen, taste: taste, without: used).first(where: SourceChooser.isEasy),
              let place = Int(best.id) else { return nil }
        var saved = self.saved
        saved["stream"] = streams[place].raw
        var found = Self.found(streams[place].stream, streams[place].link)
        found.saved = (try? JSONSerialization.data(withJSONObject: saved)).map { String(decoding: $0, as: UTF8.self) }
        found.summary = best.facts.described
        found.size = best.facts.size
        return found
    }

    /// The torrents that a link says it is from, as the core reads them.
    private static func hashes(in link: URL) -> [String] {
        link.path().split { !$0.isASCII || !($0.isLetter || $0.isNumber) }.filter { $0.count == 40 && $0.allSatisfy(\.isHexDigit) }.map { $0.lowercased() }
    }

    private static func found(_ stream: Stream, _ link: URL) -> Found {
        Found(url: link, headers: stream.behaviorHints?.proxyHeaders?.request ?? [:], file: stream.behaviorHints?.filename,
              size: stream.behaviorHints?.videoSize)
    }

    private static func read(_ raw: Any?) -> Stream? {
        guard let raw, JSONSerialization.isValidJSONObject(raw), let data = try? JSONSerialization.data(withJSONObject: raw) else { return nil }
        return try? JSONDecoder().decode(Stream.self, from: data)
    }
}
