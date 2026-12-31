import SwiftUI
import WebKit

/// A trailer on YouTube that can play inside the app.
struct Trailer: Identifiable, Equatable {
    /// YouTube's own.
    var id: String
    /// Its page there.
    var page: URL
    var name: String

    /// `nil` for a page elsewhere, which opens in the browser.
    init?(page: URL, name: String) {
        let parts = URLComponents(url: page, resolvingAgainstBaseURL: false)
        let host = (parts?.host ?? "").lowercased().replacing(#/^(www|m)\./#, with: "")
        let id = host == "youtu.be" ? page.lastPathComponent : host == "youtube.com" ? parts?.queryItems?.first { $0.name == "v" }?.value : nil
        guard let id, id.wholeMatch(of: #/[A-Za-z0-9_\-]{6,20}/#) != nil else { return nil }
        (self.id, self.page, self.name) = (id, page, name)
    }

    /// YouTube's player alone. It only plays for an app that says which one it is, as its rules for apps ask.
    var request: URLRequest? {
        let app = Bundle.main.bundleIdentifier ?? "com.pplay.app"
        guard let address = URL(string: "https://www.youtube.com/embed/\(id)?autoplay=1&playsinline=1&rel=0") else { return nil }
        var request = URLRequest(url: address)
        request.setValue("https://\(app)", forHTTPHeaderField: "Referer")
        return request
    }
}

extension View {
    /// Shows a trailer over everything.
    func shows(_ trailer: Binding<Trailer?>) -> some View {
        #if os(macOS)
        sheet(item: trailer) { TrailerView(trailer: $0).frame(minWidth: 860, minHeight: 580) }
        #else
        fullScreenCover(item: trailer) { TrailerView(trailer: $0) }
        #endif
    }
}

/// How far YouTube's player is.
@MainActor @Observable
final class TrailerState {
    enum Step { case loading, shown, failed }

    fileprivate(set) var step = Step.loading
    /// How often the viewer tried again.
    private(set) var round = 0

    /// After this long nothing comes any more.
    static let patience = Duration.seconds(15)

    func tryAgain() {
        step = .loading
        round += 1
    }

    /// Whether the player is gone, or was only told not to go somewhere else.
    nonisolated static func isLost(_ error: Error) -> Bool {
        let error = error as NSError
        // 102 is WebKit's own, for what the door didn't let through.
        return !(error.domain == NSURLErrorDomain && error.code == NSURLErrorCancelled) && !(error.domain == "WebKitErrorDomain" && error.code == 102)
    }
}

/// The trailer in a dark room, as large as it goes. Nothing may lie over YouTube's player, so its name and the ways out are around it.
struct TrailerView: View {
    let trailer: Trailer
    @State private var state = TrailerState()
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(\.isOffline) private var isOffline

    var body: some View {
        GeometryReader { area in
            // On an iPhone on its side what stands above and below the film would take a third of its height.
            let isLow = area.size.height < 480 && area.size.width > area.size.height
            let layout = isLow ? AnyLayout(HStackLayout(alignment: .top, spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
            layout {
                if isLow {
                    close.padding(.horizontal, 4)
                } else {
                    HStack(spacing: 14) {
                        Text(trailer.name).lettering(17, .bold).lineLimit(1).accessibilityAddTraits(.isHeader)
                        Spacer(minLength: 0)
                        close
                    }
                    .padding(.horizontal, 18)
                }
                film.frame(maxWidth: .infinity, maxHeight: .infinity)
                if isLow {
                    IconButton(tr("Open in YouTube"), .link, size: 26, action: openPage).padding(.horizontal, 4)
                } else {
                    Button("Open in YouTube", action: openPage).buttonStyle(.theme(.film, height: 46)).padding(.vertical, 12)
                }
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .foregroundStyle(.white)
        .background(.black, ignoresSafeAreaEdges: .all)
        .preferredColorScheme(.dark)
        .task(id: state.round) {
            try? await Task.sleep(for: TrailerState.patience)
            if !Task.isCancelled, state.step == .loading { state.step = .failed }
        }
    }

    private var close: some View { IconButton(tr("Close"), .close, size: 26) { dismiss() }.hears(.cancelAction) { dismiss() } }

    private var film: some View {
        ZStack {
            if state.step == .failed {
                VStack(spacing: 14) {
                    IconView(.cloud, size: 40)
                    Text(isOffline ? tr("You’re offline") : tr("The trailer didn’t load")).lettering(21, .bold).accessibilityAddTraits(.isHeader)
                    Text(tr("Try again, or watch it in YouTube.")).lettering(16).opacity(0.75)
                    Button("Try again") { state.tryAgain() }.buttonStyle(.theme(.film, height: 46)).padding(.top, 6)
                }
                .multilineTextAlignment(.center)
                .padding(.horizontal, 20)
            } else {
                TrailerPlayer(trailer: trailer, state: state).id(state.round).aspectRatio(16 / 9, contentMode: .fit)
                    .accessibilityElement(children: .contain).accessibilityLabel(trailer.name)
                if state.step == .loading { ProgressView().tint(.white) }
            }
        }
    }

    private func openPage() {
        dismiss()
        openURL(trailer.page)
    }
}

#if os(macOS)
private struct TrailerPlayer: NSViewRepresentable {
    let trailer: Trailer
    let state: TrailerState
    func makeCoordinator() -> TrailerDoor { TrailerDoor(state) }
    func makeNSView(context: Context) -> WKWebView { context.coordinator.player(for: trailer) }
    func updateNSView(_ view: WKWebView, context: Context) {}
    static func dismantleNSView(_ view: WKWebView, coordinator: TrailerDoor) { coordinator.stop(view) }
}
#else
private struct TrailerPlayer: UIViewRepresentable {
    let trailer: Trailer
    let state: TrailerState
    func makeCoordinator() -> TrailerDoor { TrailerDoor(state) }
    func makeUIView(context: Context) -> WKWebView { context.coordinator.player(for: trailer) }
    func updateUIView(_ view: WKWebView, context: Context) {}
    static func dismantleUIView(_ view: WKWebView, coordinator: TrailerDoor) { coordinator.stop(view) }
}
#endif

/// Makes the player's web view, and lets it go nowhere but to the player.
@MainActor
final class TrailerDoor: NSObject, WKNavigationDelegate {
    private let state: TrailerState

    init(_ state: TrailerState) { self.state = state }

    func player(for trailer: Trailer) -> WKWebView {
        let settings = WKWebViewConfiguration()
        // Nothing of it is kept, and nobody's YouTube account is in it.
        settings.websiteDataStore = .nonPersistent()
        settings.mediaTypesRequiringUserActionForPlayback = []
        #if os(iOS)
        settings.allowsInlineMediaPlayback = true
        #endif
        let view = WKWebView(frame: .zero, configuration: settings)
        view.navigationDelegate = self
        #if os(iOS)
        view.isOpaque = false
        view.backgroundColor = .black
        view.scrollView.isScrollEnabled = false
        #endif
        if let request = trailer.request { view.load(request) }
        return view
    }

    /// Its sound would go on for a moment.
    func stop(_ view: WKWebView) {
        view.stopLoading()
        view.navigationDelegate = nil
        view.loadHTMLString("", baseURL: nil)
    }

    func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
        // The page's own parts may load what they need. The page itself stays the player.
        let isPage = action.targetFrame?.isMainFrame ?? true
        decisionHandler(!isPage || action.request.url?.path().hasPrefix("/embed/") == true ? .allow : .cancel)
    }

    func webView(_ view: WKWebView, didCommit navigation: WKNavigation!) { state.step = .shown }

    func webView(_ view: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { fail(error) }

    func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { fail(error) }

    func webViewWebContentProcessDidTerminate(_ view: WKWebView) { state.step = .failed }

    private func fail(_ error: Error) { if TrailerState.isLost(error) { state.step = .failed } }
}
