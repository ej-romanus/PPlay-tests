import Foundation

/// Public lists of when openings and credits are, which viewers fill in. Each is asked by a title's number, and nothing else
/// about the viewer or the source goes there.
enum SkipList: String {
    case theIntroDB = "TheIntroDB", introDB = "IntroDB", skipDB = "SkipDB", introHater = "IntroHater", aniSkip = "AniSkip"

    struct Answer: Equatable {
        var parts: [SkipPart] = []
        /// Someone checked that there is none.
        var hasNoOpening = false
    }

    // MARK: What to ask

    /// The lists that know titles by their number on IMDb or TMDB.
    static func addresses(for video: VideoNumber, length: TimeInterval) -> [(SkipList, URL)] {
        guard video.site == .imdb || video.site == .tmdb, !video.isSeries || video.episode ?? 0 > 0 else { return [] }
        let season = video.season ?? 1, episode = video.episode ?? 0
        let place = video.isSeries ? ["season": "\(season)", "episode": "\(episode)"] : [:], isLong = length > 0
        var all: [(SkipList, URL?)] = [
            (.theIntroDB, url("https://api.theintrodb.org/v4/media", place.merging([
                video.site == .imdb ? "imdb_id" : "tmdb_id": video.number, "duration_ms": isLong ? "\(Int(length * 1000))" : nil,
            ].compactMapValues { $0 }) { $1 })),
        ]
        if video.site == .imdb {
            all += [
                (.introDB, url("https://api.introdb.app/segments", place.merging(
                    video.isSeries ? ["imdb_id": video.number] : ["imdb_id": video.number, "is_movie": "true"]) { $1 })),
                (.skipDB, url("https://api.skipdb.tv/api/segments", place.merging(
                    ["imdb_id": video.number, "duration": isLong ? "\(Int(length))" : nil].compactMapValues { $0 }) { $1 })),
            ]
            if video.isSeries, season > 0 {
                all.append((.introHater, URL(string: "https://introhater.com/api/v1/segments/\(video.number):\(season):\(episode)")))
            }
        }
        return all.compactMap { list, url in url.map { (list, $0) } }
    }

    /// By MyAnimeList's number. Length 0 asks for every copy: asking for this one's finds nothing if it is a little off.
    static func aniSkip(_ anime: Int, episode: Int) -> URL? {
        URL(string: "https://api.aniskip.com/v2/skip-times/\(anime)/\(episode)?types=op&types=ed&types=recap&types=mixed-op&types=mixed-ed&episodeLength=0")
    }

    private static func url(_ address: String, _ query: [String: String]) -> URL? {
        var parts = URLComponents(string: address)
        parts?.queryItems = query.sorted { $0.key < $1.key }.map { URLQueryItem(name: $0.key, value: $0.value) }
        return parts?.url
    }

    // MARK: What they answer

    func read(_ json: Any?, for video: VideoNumber, length: TimeInterval) -> Answer {
        var answer: Answer
        switch self {
        case .theIntroDB, .introDB: answer = entries(json as? [String: Any], length)
        case .skipDB: answer = entries((json as? [String: Any])?["segments"] as? [String: Any], length)
        case .introHater: answer = introHater(json as? [[String: Any]], video)
        case .aniSkip: answer = aniSkip((json as? [String: Any])?["results"] as? [[String: Any]], length)
        }
        answer.parts = answer.parts.compactMap { Self.checked($0, length) }
        return answer
    }

    /// Times that can't be right are left out. Someone else's copy can run a little longer than this one.
    private static func checked(_ part: SkipPart, _ length: TimeInterval) -> SkipPart? {
        var part = part
        let isCredits = part.kind == .credits
        guard part.start.isFinite, part.end.isFinite, part.start >= 0 else { return nil }
        if length > 0 {
            if part.end > length + 5, !(isCredits && part.start < length - 10) { return nil }
            part.end = min(part.end, length)
        }
        return part.length > 2 && part.length <= (isCredits ? 900 : 300) ? part : nil
    }

    private static let kinds: [(String, SkipKind)] = [("intro", .opening), ("recap", .recap), ("outro", .credits), ("credits", .credits), ("preview", .preview)]

    /// Each kind is one entry, a list of them, or absent. Credits can be open at the end.
    private func entries(_ json: [String: Any]?, _ length: TimeInterval) -> Answer {
        guard let json else { return Answer() }
        var answer = Answer(hasNoOpening: json["no_intro"] as? Bool ?? false)
        for (name, kind) in Self.kinds {
            for entry in json[name] as? [[String: Any]] ?? (json[name] as? [String: Any]).map({ [$0] }) ?? [] {
                if let sureness = Self.number(entry["confidence"]), sureness < 0.5 { continue }
                func seconds(_ part: String) -> TimeInterval? {
                    Self.number(entry["\(part)_ms"]).map { $0 / 1000 } ?? Self.number(entry["\(part)_sec"])
                }
                func isOpen(_ part: String) -> Bool { entry["\(part)_ms"] is NSNull || entry["\(part)_sec"] is NSNull }
                let start = seconds("start") ?? (kind != .credits && isOpen("start") ? 0 : nil)
                let end = seconds("end") ?? (kind == .credits && isOpen("end") && length > 0 ? length : nil)
                guard let start, let end else { continue }
                if kind == .opening, start == 0, end == 0 { answer.hasNoOpening = true }
                // SkipDB says when its times come from a copy too different to trust.
                let isFar = entry["match"] as? String == "out-of-range"
                answer.parts.append(SkipPart(kind: kind, start: start, end: end, source: rawValue, weight: isFar ? 0.4 : 1))
            }
        }
        return answer
    }

    private func introHater(_ json: [[String: Any]]?, _ video: VideoNumber) -> Answer {
        let id = "\(video.number):\(video.season ?? 1):\(video.episode ?? 0)"
        let names: [String: SkipKind] = ["intro": .opening, "opening": .opening, "recap": .recap, "outro": .credits, "credits": .credits, "preview": .preview]
        return Answer(parts: (json ?? []).compactMap { entry in
            guard entry["videoId"] as? String == id, let kind = (entry["label"] as? String).flatMap({ names[$0.lowercased()] }),
                  let start = Self.number(entry["start"]), let end = Self.number(entry["end"]),
                  // One time for a whole series misses every episode that starts with a scene.
                  !(entry["seriesSkip"] as? Bool ?? false), (Self.number(entry["reportCount"]) ?? 0) == 0 else { return nil }
            // It answers this for unrelated series. Nobody timed that.
            if kind == .opening, abs(start - 116) < 1, abs(end - 206) < 1 { return nil }
            return SkipPart(kind: kind, start: start, end: end, source: rawValue, weight: 0.5)      // often far from the others
        })
    }

    private func aniSkip(_ results: [[String: Any]]?, _ length: TimeInterval) -> Answer {
        let names: [String: SkipKind] = ["op": .opening, "mixed-op": .opening, "ed": .credits, "mixed-ed": .credits, "recap": .recap]
        return Answer(parts: (results ?? []).compactMap { entry in
            guard let name = entry["skipType"] as? String, let kind = names[name], let times = entry["interval"] as? [String: Any],
                  let start = Self.number(times["startTime"]), let end = Self.number(times["endTime"]) else { return nil }
            let off = length > 0 ? abs((Self.number(entry["episodeLength"]) ?? 0) - length) : 0
            return SkipPart(kind: kind, start: start, end: end, source: rawValue, weight: off <= 15 ? 1 : 0.4, isMixed: name.hasPrefix("mixed"))
        })
    }

    static func number(_ value: Any?) -> Double? { (value as? NSNumber)?.doubleValue }
}
