import SwiftUI
import WebKit

/// The page of Settings for the profile on Letterboxd.
struct LetterboxdPage: View {
    let goBack: () -> Void
    @State private var visit: LetterboxdVisit.Purpose?
    @State private var asksToSignOut = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: "Letterboxd", goBack: goBack, limit: 640) {
            if let profile = Letterboxd.shared.profile { signedIn(profile) } else { signedOut }
            Remark(tr("PPlay isn’t made or endorsed by Letterboxd."))
        }
        .sheet(item: $visit) { LetterboxdSheet(purpose: $0) }
        .task(id: Letterboxd.shared.profile?.username) { await Letterboxd.shared.refresh() }
    }

    @ViewBuilder private var signedOut: some View {
        Text("Sign in to see your own ratings on film pages, to rate and review from there, and to have your picture in the corner that leads to Settings.")
            .lettering(16).lineSpacing(2)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, measures.margin)
        Button("Sign in to Letterboxd") { visit = .signIn }
            .buttonStyle(.theme(.main, height: 50, fills: true))
            .padding(.horizontal, measures.margin)
        Remark(tr("You sign in on Letterboxd’s own page. PPlay doesn’t read your password, and takes your name, your picture and the films you watched and rated."))
    }

    @ViewBuilder private func signedIn(_ profile: LetterboxdProfile) -> some View {
        Card {
            HStack(spacing: 14) {
                Portrait(size: 60, disc: theme.selected, ink: theme.ink)
                VStack(alignment: .leading, spacing: 2) {
                    Text(profile.name).lettering(18, .bold)
                    if profile.name != profile.username { Text(profile.username).lettering(15).foregroundStyle(theme.muted) }
                }
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            .padding(14)
            .accessibilityElement(children: .combine)
            Rule()
            Button { visit = .look } label: { Line(text: tr("Open your profile"), icon: .user) }.buttonStyle(.press)
        }
        Remark(tr("When you change your name or picture on Letterboxd, open your profile here once, and PPlay has the new one."))
        let films = Letterboxd.shared.films.diary
        Card {
            if !films.films.isEmpty {
                NavigationLink(value: SettingsStep.letterboxdFilms) { Line(text: tr("Your films"), icon: .film, value: films.films.count.formatted()) }
                    .buttonStyle(.press)
                Rule()
            }
            Button { visit = .bringIn } label: {
                Line(text: films.broughtIn == nil ? tr("Bring in all your films") : tr("Bring in all your films again"), icon: .down)
            }
            .buttonStyle(.press)
        }
        Remark(LetterboxdWords.films(broughtIn: films.broughtIn))
        Button { asksToSignOut = true } label: { Text("Sign out of Letterboxd").foregroundStyle(theme.ink) }
            .buttonStyle(.theme(.quiet, fills: true))
            .padding(.horizontal, measures.margin)
            .confirmationDialog("Sign out of Letterboxd?", isPresented: $asksToSignOut, titleVisibility: .visible) {
                Button("Sign out", role: .destructive) { Task { await Letterboxd.shared.signOut() } }
            } message: { Text("Your name, picture and films leave this device. Nothing changes on Letterboxd.") }
    }
}

/// Letterboxd's own page, with a way to close it.
struct LetterboxdSheet: View {
    @State private var visit: LetterboxdVisit
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(\.openURL) private var openURL

    init(purpose: LetterboxdVisit.Purpose) { _visit = State(initialValue: LetterboxdVisit(purpose)) }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                Text(name).lettering(19, .bold).lineLimit(1)
                    .minimumScaleFactor(0.7).accessibilityAddTraits(.isHeader)
                if visit.isLoading { ProgressView().controlSize(.small) }
                Spacer(minLength: 8)
                IconButton(tr("Close"), .close, size: 22, disc: theme.surface) { dismiss() }.keyboardShortcut(.cancelAction)
            }
            .padding(.horizontal, 20).padding(.vertical, 12)
            if visit.purpose == .bringIn {
                Text(Device.isClicked ? tr("Click Export your data on this page, and PPlay takes the file. You don’t have to save or open it.")
                    : tr("Tap Export your data on this page, and PPlay takes the file. You don’t have to save or open it."))
                    .lettering(15).lineSpacing(2).foregroundStyle(theme.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 20).padding(.bottom, 12)
            }
            WebPage(view: visit.view)
                .ignoresSafeArea(.container, edges: .bottom)
                .overlay { cover }
        }
        .foregroundStyle(theme.text)
        .background(theme.sheet, ignoresSafeAreaEdges: .all)
        .presentationDragIndicator(.hidden)
        // A page that is scrolled shouldn't close by accident.
        .interactiveDismissDisabled(visit.purpose != .look)
        .sheetSize(width: 760, height: 720)
        .onAppear { visit.start { openURL($0) } }
        .onDisappear { visit.leave() }
        .onChange(of: visit.step) { _, step in if step == .done { dismiss() } }
    }

    private var name: String {
        switch visit.purpose {
        case .signIn: tr("Sign in to Letterboxd")
        case .look: "Letterboxd"
        case .bringIn: tr("Bring in all your films")
        case .film(let film): film.name
        }
    }

    @ViewBuilder private var cover: some View {
        switch visit.step {
        case .page: EmptyView()
        case .reading, .done:
            VStack(spacing: 14) {
                ProgressView()
                Text(visit.purpose == .bringIn ? tr("Bringing in your films") : tr("Getting your picture")).lettering(16, .medium)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(theme.sheet)
        case .failed(let reason):
            sorry(tr("Letterboxd didn’t open"), reason)
        case .noFile:
            sorry(tr("Your films didn’t come in"), tr("The file from Letterboxd didn’t arrive, or it wasn’t the one with your films."))
        }
    }

    private func sorry(_ title: String, _ reason: String) -> some View {
        Notice(icon: .info, title: title, text: reason) {
            Button("Try again") { visit.tryAgain() }.buttonStyle(.theme(.main, height: 50, fills: true))
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(theme.sheet)
    }
}

#if os(macOS)
private struct WebPage: NSViewRepresentable {
    let view: WKWebView
    func makeNSView(context: Context) -> WKWebView { view }
    func updateNSView(_ view: WKWebView, context: Context) {}
}
#else
private struct WebPage: UIViewRepresentable {
    let view: WKWebView
    func makeUIView(context: Context) -> WKWebView { view }
    func updateUIView(_ view: WKWebView, context: Context) {}
}
#endif
