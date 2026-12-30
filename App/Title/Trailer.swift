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

/// The trailer in a dark room, as large as it goes. Nothing may lie over YouTube's player, so its name and the ways out are around it.
struct TrailerView: View {
    let trailer: Trailer
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 14) {
                Text(trailer.name).lettering(17, .bold).lineLimit(1).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                IconButton(tr("Close"), .close, size: 26) { dismiss() }.keyboardShortcut(.cancelAction)
            }
            .padding(.horizontal, 18)
            Spacer(minLength: 0)
            TrailerPlayer(trailer: trailer).aspectRatio(16 / 9, contentMode: .fit)
            Spacer(minLength: 0)
            Button("Open in YouTube") {
                dismiss()
                openURL(trailer.page)
            }
            .buttonStyle(.theme(.film, height: 46))
            .padding(.vertical, 12)
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .foregroundStyle(.white)
        .background(.black, ignoresSafeAreaEdges: .all)
        .preferredColorScheme(.dark)
    }
}

#if os(macOS)
private struct TrailerPlayer: NSViewRepresentable {
    let trailer: Trailer
    func makeCoordinator() -> TrailerDoor { TrailerDoor() }
    func makeNSView(context: Context) -> WKWebView { context.coordinator.player(for: trailer) }
    func updateNSView(_ view: WKWebView, context: Context) {}
    static func dismantleNSView(_ view: WKWebView, coordinator: TrailerDoor) { coordinator.stop(view) }
}
#else
private struct TrailerPlayer: UIViewRepresentable {
    let trailer: Trailer
    func makeCoordinator() -> TrailerDoor { TrailerDoor() }
    func makeUIView(context: Context) -> WKWebView { context.coordinator.player(for: trailer) }
    func updateUIView(_ view: WKWebView, context: Context) {}
    static func dismantleUIView(_ view: WKWebView, coordinator: TrailerDoor) { coordinator.stop(view) }
}
#endif

/// Makes the player's web view, and lets it go nowhere but to the player.
@MainActor
final class TrailerDoor: NSObject, WKNavigationDelegate {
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
}
