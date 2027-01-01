import Foundation
import Observation
import WebKit

/// One visit to Letterboxd's own pages: to sign in, to look at the profile, to rate and review a film, to look for lists, or to get the file with
/// all films.
///
/// The viewer does everything there. When their own profile is on the page, PPlay takes the name and the picture from it, and from
/// a film's page their rating. What is typed into the page is never read. If Letterboxd asks whether a person is there, the viewer answers that too.
@MainActor @Observable
final class LetterboxdVisit: NSObject {
    enum Purpose: Hashable, Identifiable {
        case signIn, look, bringIn
        case film(Film)
        /// To look for lists with these words. Nothing is read there.
        case lists(String)
        var id: Self { self }
    }

    struct Film: Hashable {
        /// IMDb's.
        var id: String
        var name: String
        var year: Int?

        /// Letterboxd finds its own page for it.
        var page: URL? { Self.isKnown(id) ? URL(string: "https://letterboxd.com/imdb/\(id)/") : nil }

        static func isKnown(_ id: String) -> Bool { id.wholeMatch(of: #/tt[0-9]{5,12}/#) != nil }
    }

    enum Step: Equatable {
        /// The page is the viewer's to use.
        case page
        /// The viewer is signed in, and the profile is being opened. Or the file with all films is on its way.
        case reading
        case done
        case failed(String)
        /// The file with all films didn't come, or it was something else.
        case noFile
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
    /// The page of the film that the visit is for.
    @ObservationIgnored private var filmPage: String?
    @ObservationIgnored private var hasLeft = false
    @ObservationIgnored private var file: URL?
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
        load(firstPage)
    }

    func tryAgain() {
        step = .page
        if view.url == nil { load(wentToProfile ? keeper.profile?.page : firstPage) } else { view.reload() }
    }

    /// The viewer closed the page. What they did there comes back with it.
    func leave() {
        guard case .film(let film) = purpose, !hasLeft else { return }
        hasLeft = true
        let keeper = self.keeper, page = filmPage
        Task {
            if let page, view.url?.path() == page, let rating = await Self.rating(view) { await keeper.rate(film.name, film.year, rating) }
            await keeper.refresh(atOnce: true)
        }
        Task {
            // The feed can be a little behind.
            try? await Task.sleep(for: .seconds(60))
            await keeper.refresh(atOnce: true)
        }
    }

    private var firstPage: URL? {
        switch purpose {
        case .signIn: nil
        case .look: keeper.profile?.page
        case .bringIn: URL(string: "https://letterboxd.com/settings/data/")
        case .film(let film): film.page
        case .lists(let words): ListWords.letterboxdSearch(words)
        }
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
        if case .lists = purpose { return }
        guard let address = view.url, Self.isLetterboxd(address) else { return }
        if case .film = purpose, filmPage == nil, address.path().hasPrefix("/film/") { filmPage = address.path() }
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

    /// The viewer's own rating on a film's page, up to 5. `nil` without one, and for a page that is made in another way.
    static func rating(_ view: WKWebView) async -> Double? {
        guard let share = try? await view.callAsyncJavaScript(ratingReader, contentWorld: .defaultClient) as? Double else { return nil }
        let halves = share * 10
        return 1...10 ~= halves && abs(halves - halves.rounded()) < 0.01 ? halves.rounded() / 2 : nil
    }

    /// Only the stars among the film's own buttons: those in a review that is still being written can change.
    private static let ratingReader = """
    const stars = document.querySelector('#userpanel .rateit-range[aria-valuenow], .actions-panel .rateit-range[aria-valuenow]');
    if (!stars) return null;
    const now = Number(stars.getAttribute('aria-valuenow')), most = Number(stars.getAttribute('aria-valuemax'));
    return most === 5 || most === 10 ? now / most : null;
    """

    // MARK: The file with all films

    /// No one's is nearly as large.
    private static let largestFile = 64 << 20

    private func take(_ file: URL) async {
        defer { try? FileManager.default.removeItem(at: file) }
        guard let size = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size <= Self.largestFile,
              let data = try? await Task.detached(operation: { try Data(contentsOf: file) }).value else { return step = .noFile }
        // The viewer may have signed in as someone else on the way.
        if let username = await signedInAs(), keeper.profile?.username.lowercased() != username.lowercased() {
            keeper.keep(LetterboxdProfile(username: username, name: username))
        }
        step = await keeper.bringIn(data) ? .done : .noFile
    }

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

extension LetterboxdVisit: WKNavigationDelegate, WKUIDelegate, WKDownloadDelegate {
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
        if action.shouldPerformDownload { return decisionHandler(purpose == .bringIn ? .download : .cancel) }
        guard let address = action.request.url, action.navigationType == .linkActivated, !Self.isLetterboxd(address) else { return decisionHandler(.allow) }
        decisionHandler(.cancel)
        if ["http", "https"].contains(address.scheme) { openLink(address) }
    }

    /// The only file that is wanted is the one with all films.
    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse, decisionHandler: @escaping @MainActor (WKNavigationResponsePolicy) -> Void) {
        let way = (response.response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Disposition")
        let isFile = !response.canShowMIMEType || way?.lowercased().hasPrefix("attachment") == true
        decisionHandler(!isFile ? .allow : purpose == .bringIn ? .download : .cancel)
    }

    func webView(_ webView: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) { begin(download) }
    func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) { begin(download) }

    private func begin(_ download: WKDownload) {
        download.delegate = self
        isLoading = false
        step = .reading
    }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String,
                  completionHandler: @escaping @MainActor (URL?) -> Void) {
        let place = FileManager.default.temporaryDirectory.appending(path: "letterboxd-\(UUID().uuidString).zip")
        file = place
        completionHandler(place)
    }

    func downloadDidFinish(_ download: WKDownload) {
        guard let file else { return step = .noFile }
        self.file = nil
        Task { await take(file) }
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        if let file { try? FileManager.default.removeItem(at: file) }
        (file, step) = (nil, .noFile)
    }

    /// What wants a window of its own gets this one.
    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures: WKWindowFeatures) -> WKWebView? {
        if action.targetFrame == nil { webView.load(action.request) }
        return nil
    }
}
