import Foundation

/// Fetches the subtitles that belong to a download: those that its source named, and those of the add-ons.
struct DownloadSubtitles {
    let folder: DownloadFolder
    let session: URLSession

    struct Result {
        var kept: [Download.Subtitles] = []
        /// What didn't come in. It is asked for again at the next start.
        var missed: [Download.Offered] = []
        var unanswered: [URL] = []
    }

    /// `nil` if the download is gone by the time they are here.
    @MainActor func fetch(for id: UUID, _ origin: Download.Origin, isWanted: () -> Bool) async -> Result? {
        var result = Result(), more: [Download.Offered] = []
        for address in origin.asksSubtitles {
            guard let data = await session.words(at: address), let answer = try? JSONDecoder().decode(SubtitleAnswer.self, from: data) else {
                result.unanswered.append(address)
                continue
            }
            more += answer.offered
        }
        for offer in Download.wanted(origin.offered, more) {
            guard let data = await session.words(at: offer.url), !data.isEmpty else {
                result.missed.append(offer)
                continue
            }
            let ending = offer.url.pathExtension.lowercased()
            let name = "\(id.uuidString)-\(UUID().uuidString.prefix(8)).\(["srt", "vtt", "ass", "ssa"].contains(ending) ? ending : "srt")"
            guard isWanted(), (try? data.write(to: folder.file(name))) != nil else { return nil }
            result.kept.append(Download.Subtitles(file: name, title: offer.title, language: offer.language))
        }
        return result
    }
}

extension URLSession {
    /// Leaves nothing on the device. The usual one keeps answers with their addresses, and those of add-ons can have the viewer's keys in them.
    static let unkept: URLSession = {
        let settings = URLSessionConfiguration.ephemeral
        settings.urlCache = nil
        settings.httpCookieStorage = nil
        return URLSession(configuration: settings)
    }()

    /// An add-on's answer, or a file with subtitles. `nil` for anything else, and for what is too large to be either.
    func words(at url: URL) async -> Data? {
        guard let (data, answer) = try? await self.data(from: url), (answer as? HTTPURLResponse)?.statusCode ?? 200 == 200,
              data.count < 10_000_000 else { return nil }
        return data
    }
}

/// What an add-on answers when it is asked for subtitles.
struct SubtitleAnswer: Decodable {
    struct Entry: Decodable {
        var url: String
        var lang: String
        var label: String?
    }

    var subtitles: [Entry]

    var offered: [Download.Offered] {
        subtitles.compactMap { entry in
            URL(address: entry.url).map { Download.Offered(url: $0, title: entry.label ?? "", language: entry.lang) }
        }
    }
}
