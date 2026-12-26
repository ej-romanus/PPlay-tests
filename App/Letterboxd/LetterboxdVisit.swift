import Foundation
import Observation
import WebKit

/// One visit to Letterboxd's own pages, to sign in or to look at the profile.
///
/// The viewer does everything there. When their own profile is on the page, PPlay takes the name and the picture from it. What is
/// typed into the page is never read. If Letterboxd asks whether a person is there, the viewer answers that too.
@MainActor @Observable
final class LetterboxdVisit: NSObject {
    enum Purpose: String, Identifiable {
        case signIn, look
        var id: Self { self }
    }

    enum Step: Equatable {
        /// The page is the viewer's to use.
        case page
        /// The viewer is signed in, and the profile is being opened.
        case reading
        case done
        case failed(String)
    }

    /// What a page says about the profile it shows.
    struct Found: Equatable {
        var name: String?
        var picture: URL?
    }

    typealias Fetch = @Sendable (URL) async -> Data?

    let purpose: Purpose
    private(set) var step = Step.page
    private(set) var isLoading = true
    @ObservationIgnored let view: WKWebView
    @ObservationIgnored private let keeper: Letterboxd
    @ObservationIgnored private let fetch: Fetch
    @ObservationIgnored private var wentToProfile = false
    @ObservationIgnored private var openLink: (URL) -> Void = { _ in }

    init(_ purpose: Purpose, keeper: Letterboxd? = nil, fetch: @escaping Fetch = LetterboxdVisit.live) {
        (self.purpose, self.keeper, self.fetch) = (purpose, keeper ?? .shared, fetch)
        let settings = WKWebViewConfiguration()
        settings.websiteDataStore = Letterboxd.pages
        view = WKWebView(frame: .zero, configuration: settings)
        super.init()
        view.navigationDelegate = self
        view.uiDelegate = self
        view.allowsBackForwardNavigationGestures = true
    }

    /// - Parameter openLink: For links that lead away from Letterboxd.
    func start(openLink: @escaping (URL) -> Void) {
        self.openLink = openLink
        guard view.url == nil else { return }
        load(purpose == .look ? keeper.profile?.page : nil)
    }

    func tryAgain() {
        step = .page
        if view.url == nil { load(wentToProfile || purpose == .look ? keeper.profile?.page : nil) } else { view.reload() }
    }

    private func load(_ page: URL?) {
        guard let page = page ?? URL(string: "https://letterboxd.com/sign-in/") else { return }
        isLoading = true
        view.load(URLRequest(url: page))
    }

    // MARK: Whose page it is

    /// Letterboxd itself notes who is signed in, for its own pages.
    private func signedInAs() async -> String? {
        let cookies = await view.configuration.websiteDataStore.httpCookieStore.allCookies()
        return Self.username(in: cookies)
    }

    nonisolated static func username(in cookies: [HTTPCookie]) -> String? {
        cookies.first { $0.name == "letterboxd.signed.in.as" && isLetterboxd(host: $0.domain) }
            .flatMap { LetterboxdProfile.isUsername($0.value) ? $0.value : nil }
    }

    private func arrived() async {
        guard let address = view.url, Self.isLetterboxd(address) else { return }
        let signedIn = await signedInAs()
        guard let username = signedIn ?? (purpose == .look ? keeper.profile?.username : nil) else { return }
        if Self.isProfile(address, of: username) {
            await take(username, from: address)
        } else if purpose == .signIn, !wentToProfile {
            // Kept at once, so that a picture that can't be read costs nothing but the picture.
            if keeper.profile?.username.lowercased() != username.lowercased() {
                keeper.keep(LetterboxdProfile(username: username, name: username))
            }
            wentToProfile = true
            step = .reading
            load(LetterboxdProfile.page(of: username))
        }
    }

    private func take(_ username: String, from address: URL) async {
        let found = await Self.read(view)
        // The viewer may have gone on in the meantime.
        guard view.url == address else { return }
        var picture: Data?
        if let place = found.picture, Self.isPicture(place) { picture = await fetch(place) }
        let known = keeper.profile?.username.lowercased() == username.lowercased() ? keeper.profile?.name : nil
        keeper.keep(LetterboxdProfile(username: username, name: found.name ?? known ?? username), picture: picture)
        guard purpose == .signIn else { return }
        // Without a picture the page is shown: it may be asking the viewer something first.
        step = picture == nil ? .page : .done
    }

    /// Reads what the page shows. It runs apart from the page's own scripts.
    static func read(_ view: WKWebView) async -> Found {
        let answer = try? await view.callAsyncJavaScript(reader, contentWorld: .defaultClient) as? [String: Any]
        let name = (answer?["name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        return Found(name: name.flatMap { $0.isEmpty ? nil : String($0.prefix(80)) },
                     picture: (answer?["picture"] as? String).flatMap { URL(string: $0) })
    }

    /// The profile's own picture first, then the small one of whoever is signed in. Pictures of others on the page are left alone.
    private static let reader = """
    const places = ['.profile-avatar img', '.profile-summary .avatar img', '.profile-header .avatar img', '#avatar-zoom img'];
    const small = ['.nav-account img', '.main-nav .avatar img', 'header .avatar img'];
    const isAvatar = address => /\\/avatar/.test(address || '');
    const find = list => {
        for (const place of list) {
            const image = document.querySelector(place);
            const address = image && [image.currentSrc, image.src].find(isAvatar);
            if (address) return { picture: address, name: image.alt || '' };
        }
        return null;
    };
    const card = document.querySelector('meta[property="og:image"]')?.content;
    const shown = document.querySelector('.profile-name .displayname, .person-display-name .displayname, .profile-summary .displayname');
    const found = find(places) || (isAvatar(card) ? { picture: card, name: '' } : null) || find(small) || { picture: null, name: '' };
    return { picture: found.picture, name: (shown?.textContent || '').trim() || found.name };
    """

    // MARK: Addresses

    nonisolated static func isLetterboxd(_ address: URL) -> Bool { address.scheme == "https" && isLetterboxd(host: address.host() ?? "") }

    private nonisolated static func isLetterboxd(host: String) -> Bool { belongs(host, to: "letterboxd.com") }

    nonisolated static func isProfile(_ address: URL, of username: String) -> Bool {
        isLetterboxd(address) && address.path().lowercased().split(separator: "/") == [Substring(username.lowercased())]
    }

    /// Only from where Letterboxd keeps its pictures.
    nonisolated static func isPicture(_ address: URL) -> Bool {
        address.scheme == "https" && ["ltrbxd.com", "letterboxd.com"].contains { belongs(address.host() ?? "", to: $0) }
    }

    private nonisolated static func belongs(_ host: String, to site: String) -> Bool {
        let host = host.lowercased()
        return host == site || host.hasSuffix("." + site)
    }

    /// Without cookies, and at most as large as a picture is.
    nonisolated static let live: Fetch = { address in
        let settings = URLSessionConfiguration.ephemeral
        settings.httpCookieStorage = nil
        settings.timeoutIntervalForRequest = 15
        let session = URLSession(configuration: settings)
        defer { session.finishTasksAndInvalidate() }
        guard let (data, response) = try? await session.data(from: address), (response as? HTTPURLResponse)?.statusCode == 200,
              data.count < 8 << 20 else { return nil }
        return data
    }
}

// MARK: What the page does

extension LetterboxdVisit: WKNavigationDelegate, WKUIDelegate {
    func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) { isLoading = true }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        isLoading = false
        Task { await arrived() }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { stopped(error) }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { stopped(error) }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { webView.reload() }

    private func stopped(_ error: Error) {
        isLoading = false
        let error = error as NSError
        // Another page was asked for before this one was there, or a link went to the browser.
        if error.domain == NSURLErrorDomain, error.code == NSURLErrorCancelled { return }
        if error.domain == "WebKitErrorDomain", error.code == 102 { return }
        step = .failed(error.localizedDescription)
    }

    /// Links that lead away open in the browser. Where signing in leads by itself is left alone.
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
        guard let address = action.request.url, action.navigationType == .linkActivated, !Self.isLetterboxd(address) else { return decisionHandler(.allow) }
        decisionHandler(.cancel)
        if ["http", "https"].contains(address.scheme) { openLink(address) }
    }

    /// What wants a window of its own gets this one.
    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures: WKWindowFeatures) -> WKWebView? {
        if action.targetFrame == nil { webView.load(action.request) }
        return nil
    }
}
