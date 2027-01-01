import Foundation

/// Whether anything comes in from the internet at all. iOS only knows whether there is a network, and a network can be there for minutes
/// without letting anything through. Then no source works, and none of them is to blame.
enum Reach {
    /// PPlay asks the last two all the time. The first is there for exactly this question.
    private static let places = ["https://www.apple.com/library/test/success.html", "https://v3-cinemeta.strem.io/manifest.json", "https://images.metahub.space"]
    static let patience: TimeInterval = 4

    /// One answer is enough, whatever it says. On connections of its own, because the old ones may be what hangs.
    static func answers() async -> Bool { await answers(from: places.compactMap { URL(string: $0) }) }

    static func answers(from places: [URL], within patience: TimeInterval = patience) async -> Bool {
        let settings = URLSessionConfiguration.ephemeral
        settings.timeoutIntervalForRequest = patience
        settings.timeoutIntervalForResource = patience
        settings.requestCachePolicy = .reloadIgnoringLocalCacheData
        let session = URLSession(configuration: settings)
        defer { session.invalidateAndCancel() }
        return await withTaskGroup(of: Bool.self) { group in
            for place in places {
                var request = URLRequest(url: place)
                request.httpMethod = "HEAD"
                group.addTask { [request] in (try? await session.data(for: request)) != nil }
            }
            for await answered in group where answered {
                group.cancelAll()
                return true
            }
            return false
        }
    }

    /// A film from a computer at home doesn't need the internet.
    static func isNeeded(for link: URL) -> Bool {
        guard let host = link.host()?.lowercased(), !link.isFileURL else { return false }
        return host.contains(".") && !host.hasSuffix(".local") && host.contains(where: \.isLetter) && !host.contains(":")
    }
}
