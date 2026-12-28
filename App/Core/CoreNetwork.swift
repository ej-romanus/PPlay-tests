import Foundation
import os

/// Sends the core's requests. Answers arrive on a thread of the session, never on the main one.
struct CoreNetwork {
    /// The answer, or why there was none.
    typealias Answer = Result<(status: Int, body: Data), Error>

    var send: (URLRequest, @escaping (Answer) -> Void) -> Void
    /// Drops the answers that were kept. They came from the add-ons of an account that is gone.
    var forget: () -> Void = {}

    static let live: CoreNetwork = {
        // Add-ons say how long their answers last, which spares most requests at the next start.
        let kept = URLCache(memoryCapacity: 8 << 20, diskCapacity: 64 << 20,
                            directory: .appCaches.appending(path: "Core", directoryHint: .isDirectory))
        let addons = session(keeping: kept), services = session(keeping: nil)
        let accounts = OSAllocatedUnfairLock(initialState: 0)
        return CoreNetwork { request, answer in
            let account = accounts.withLock { $0 }
            // What these answer can hold the account's key.
            let isService = ["api.strem.io", "link.stremio.com"].contains(request.url?.host())
            var request = request
            // Add-ons give links that run out sooner than their answers.
            if request.value(forHTTPHeaderField: "Cache-Control") == "no-cache" { request.cachePolicy = .reloadIgnoringLocalCacheData }
            (isService ? services : addons).dataTask(with: request) { body, response, error in
                if account != accounts.withLock({ $0 }) { kept.removeCachedResponse(for: request) }
                if let response = response as? HTTPURLResponse { answer(.success((response.statusCode, body ?? Data()))) }
                else { answer(.failure(error ?? URLError(.badServerResponse))) }
            }.resume()
        } forget: {
            accounts.withLock { $0 += 1 }
            kept.removeAllCachedResponses()
        }
    }()

    private static func session(keeping answers: URLCache?) -> URLSession {
        let settings = URLSessionConfiguration.default
        settings.urlCache = answers
        settings.httpCookieStorage = nil
        settings.timeoutIntervalForRequest = 30
        return URLSession(configuration: settings)
    }
}
