import Foundation
import os

/// Sends the core's requests. Answers arrive on a thread of the session, never on the main one.
struct CoreNetwork: Sendable {
    /// The answer, or why there was none.
    typealias Answer = Result<(status: Int, body: Data), Error>

    var send: @Sendable (URLRequest, @escaping @Sendable (Answer) -> Void) -> Void
    /// Drops the answers that were kept. They came from the add-ons of an account that is gone.
    var forget: @Sendable () -> Void = {}

    static let live: CoreNetwork = {
        // Add-ons say how long their answers last, which spares most requests at the next start.
        let kept = URLCache(memoryCapacity: 8 << 20, diskCapacity: 64 << 20, directory: .appCaches.appending(path: "Answers", directoryHint: .isDirectory))
        // They are kept with their addresses, and nobody seals that. So those with a key in them are only remembered while PPlay is open.
        let remembered = URLCache(memoryCapacity: 16 << 20, diskCapacity: 0)
        let plain = session(keeping: kept), personal = session(keeping: remembered), services = session(keeping: nil)
        let accounts = OSAllocatedUnfairLock(initialState: 0)
        DispatchQueue.global(qos: .utility).async(execute: forgetEarlier)
        return CoreNetwork { request, answer in
            let account = accounts.withLock { $0 }
            // What these answer can hold the account's key.
            let isService = ["api.strem.io", "link.stremio.com"].contains(request.url?.host())
            let isPersonal = request.url.map(hasKey) ?? true
            var request = request
            // Add-ons give links that run out sooner than their answers.
            if request.value(forHTTPHeaderField: "Cache-Control") == "no-cache" { request.cachePolicy = .reloadIgnoringLocalCacheData }
            (isService ? services : isPersonal ? personal : plain).dataTask(with: request) { [request] body, response, error in
                if account != accounts.withLock({ $0 }) { (isPersonal ? remembered : kept).removeCachedResponse(for: request) }
                if let response = response as? HTTPURLResponse { answer(.success((response.statusCode, body ?? Data()))) }
                else { answer(.failure(error ?? URLError(.badServerResponse))) }
            }.resume()
        } forget: {
            accounts.withLock { $0 += 1 }
            kept.removeAllCachedResponses()
            remembered.removeAllCachedResponses()
        }
    }()

    /// Whether an add-on's address may have something of the viewer's in it. What they set up there, their keys too, comes before the part
    /// that is the same for everybody, as in `/realdebrid=…/stream/movie/tt1.json`.
    static func hasKey(_ url: URL) -> Bool {
        guard url.query() == nil, url.user() == nil else { return true }
        let parts = url.pathComponents.drop { $0 == "/" }
        guard let shared = parts.firstIndex(where: { ["manifest.json", "catalog", "meta", "stream", "subtitles", "addon_catalog"].contains($0) }) else { return true }
        return parts[..<shared].contains { $0.count >= 12 || $0.contains("=") }
    }

    /// Earlier versions kept every answer, with whatever was in its address.
    @Sendable private static func forgetEarlier() {
        let earlier = URL.appCaches.appending(path: "Core", directoryHint: .isDirectory)
        guard FileManager.default.fileExists(atPath: earlier.path) else { return }
        URLCache.shared.removeAllCachedResponses()
        try? FileManager.default.removeItem(at: earlier)
    }

    private static func session(keeping answers: URLCache?) -> URLSession {
        let settings = URLSessionConfiguration.default
        settings.urlCache = answers
        settings.httpCookieStorage = nil
        settings.timeoutIntervalForRequest = 30
        // That starts again with every byte, so an answer that trickles would never end.
        settings.timeoutIntervalForResource = 120
        return URLSession(configuration: settings)
    }
}
