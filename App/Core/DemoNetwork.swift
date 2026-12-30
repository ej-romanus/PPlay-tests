#if DEBUG
import Foundation

// The made-up account and add-ons of scripts/demo, for looking at the screens. The launch argument
// -demo http://127.0.0.1:7777 turns them on.

extension CoreNetwork {
    /// Every request goes to the server at this address, as "<address>/<the host it was for>/<path and query>".
    static func demo(_ base: URL) -> CoreNetwork {
        let settings = URLSessionConfiguration.ephemeral
        settings.urlCache = nil
        settings.timeoutIntervalForRequest = 30
        let session = URLSession(configuration: settings)
        return CoreNetwork(send: { request, answer in
            guard let url = request.url.flatMap({ moved($0, to: base) }) else { return answer(.failure(URLError(.badURL))) }
            var request = request
            request.url = url
            session.dataTask(with: request) { body, response, error in
                if let response = response as? HTTPURLResponse { answer(.success((response.statusCode, body ?? Data()))) }
                else { answer(.failure(error ?? URLError(.badServerResponse))) }
            }.resume()
        })
    }

    /// The path stays exactly as it was: the ids of episodes have a %3A in them.
    static func moved(_ url: URL, to base: URL) -> URL? {
        guard let parts = URLComponents(url: url, resolvingAgainstBaseURL: true), let host = parts.percentEncodedHost else { return nil }
        if parts.scheme == base.scheme, parts.host == base.host(), parts.port == base.port { return url }
        let server = base.absoluteString.hasSuffix("/") ? String(base.absoluteString.dropLast()) : base.absoluteString
        return URL(string: server + "/" + host + parts.percentEncodedPath + (parts.percentEncodedQuery.map { "?" + $0 } ?? ""))
    }

    static let isDemo = ProcessInfo.processInfo.arguments.contains("-demo") || demoServer != nil
    static let demoFolder = URL.appSupport.appending(path: "Demo", directoryHint: .isDirectory)
    /// The demo server, or `nil` without that argument.
    static let demoServer: URL? = {
        let arguments = ProcessInfo.processInfo.arguments
        // Tests can't give the app arguments, only variables.
        var address = ProcessInfo.processInfo.environment["PPLAY_DEMO"]
        if let place = arguments.firstIndex(of: "-demo"), arguments.indices.contains(place + 1) { address = arguments[place + 1] }
        guard let base = address.flatMap({ URL(string: $0) }), base.host() != nil else { return nil }
        return base
    }()

    /// The core for -demo, or `nil` without that argument. It keeps to a folder of its own, which -demoReset YES empties
    /// first, and signs in by itself unless the server is for a guest.
    @MainActor static func core() -> Core? {
        guard let base = demoServer else { return nil }
        let folder = demoFolder
        if UserDefaults.standard.bool(forKey: "demoReset") { try? FileManager.default.removeItem(at: folder) }
        let core = Core(folder: folder.appending(path: "Core", directoryHint: .isDirectory), network: .demo(base))
        Task {
            await signIn(core, at: base)
            hasDemoViewer = true
        }
        return core
    }

    /// The demo's viewer is signed in, or there is none. Before that only a guest's add-ons are there, and they have no sources.
    @MainActor static private(set) var hasDemoViewer = demoServer == nil

    private struct Viewer: Decodable {
        var email: String?
        var password: String?
    }

    @MainActor private static func signIn(_ core: Core, at base: URL) async {
        while core.phase == .starting { try? await Task.sleep(for: .milliseconds(20)) }
        guard core.phase == .ready, core.account.state == .guest,
              let (answer, _) = try? await URLSession.shared.data(from: base.appending(path: "demo.json")),
              let viewer = try? JSONDecoder().decode(Viewer.self, from: answer),
              let email = viewer.email, let password = viewer.password else { return }
        core.send(.signIn(email: email, password: password))
        // A minute at most, so that a page still opens when the server refuses.
        for _ in 0..<1200 where core.account.state != .signedIn { try? await Task.sleep(for: .milliseconds(50)) }
    }
}
#endif
