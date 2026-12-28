import Foundation

// Watching a series from the device: the next episodes come by themselves, and those that were watched go.

extension Download {
    /// The same add-on has to be asked for another episode. Its link is still unknown, which `Downloads` finds out by itself.
    /// - Returns: `nil` for a torrent, and for what says too little to ask again.
    func next(_ episode: Episode) -> Download? {
        guard title.isSeries, let last = title.video, origin.magnet == nil,
              var saved = (try? JSONSerialization.jsonObject(with: Data(origin.saved.utf8))) as? [String: Any],
              Self.ask(for: episode.id, "streamRequest", in: &saved) else { return nil }
        _ = Self.ask(for: episode.id, "subtitlesPath", in: &saved)
        // Nothing is known of the file. The best one is chosen from the add-on's answer.
        saved["stream"] = [String: Any]()
        guard let text = (try? JSONSerialization.data(withJSONObject: saved)).map({ String(decoding: $0, as: UTF8.self) }), FreshSource(saved: text) != nil else { return nil }
        var title = title, about = about
        title.video = episode.id
        (about.detail, about.source) = (episode.covered().label, origin.addon.map { tr("From \($0)") })
        let subtitles = (origin.subtitlesFrom ?? []).compactMap { Self.address($0, last, episode.id) }
        return Download(id: UUID(), title: title, about: about,
                        origin: Origin(source: "", saved: text, asksSubtitles: subtitles, isPicked: false, addon: origin.addon, subtitlesFrom: subtitles, cameByItself: true))
    }

    /// The core writes both the request and the path that way.
    private static func ask(for video: String, _ part: String, in saved: inout [String: Any]) -> Bool {
        guard var asked = saved[part] as? [String: Any] else { return false }
        if var path = asked["path"] as? [String: Any] {
            path["id"] = video
            asked["path"] = path
        } else { asked["id"] = video }
        saved[part] = asked
        return true
    }

    /// An add-on's address for another episode. The id is its last part.
    static func address(_ address: URL, _ last: String, _ next: String) -> URL? {
        let text = address.absoluteString, plain = CharacterSet.alphanumerics.union(.init(charactersIn: "-._~"))
        for allowed in [plain, plain.union(.init(charactersIn: ":"))] {
            guard let old = last.addingPercentEncoding(withAllowedCharacters: allowed), let new = next.addingPercentEncoding(withAllowedCharacters: allowed),
                  let place = text.range(of: "/\(old).json", options: [.backwards, .caseInsensitive]) else { continue }
            return URL(address: text.replacingCharacters(in: place, with: "/\(new).json"))
        }
        return nil
    }
}

extension Title.Details {
    /// The next ones that are out.
    func episodes(after video: String, _ count: Int) -> [Episode] {
        var found: [Episode] = [], last = video
        while found.count < count, let next = episode(after: last) {
            found.append(next)
            last = next.id
        }
        return found
    }
}
