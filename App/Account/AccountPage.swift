import SwiftUI

/// Who is signed in, or the way to sign in.
struct AccountPage: View {
    let goBack: () -> Void
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places

    var body: some View {
        Group {
            if core.account.state == .signedIn { SignedInPage(goBack: goBack) } else { SignInPage(leave: goBack) }
        }
        .onChange(of: core.account.state) { _, now in if now == .signedIn, places.cameFrom != nil { goBack() } }
    }
}

private struct SignedInPage: View {
    let goBack: () -> Void
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @State private var asksToSignOut = false

    var body: some View {
        NamedPage(name: tr("Account"), goBack: goBack) {
            Card { InfoLine(name: tr("Signed in as"), value: core.account.email ?? "") }
            if core.account.addonsFailed {
                problem(tr("Your add-ons didn’t load"), tr("These are the ones on this device. You can change them once your account’s have loaded."))
            }
            if core.account.libraryFailed {
                problem(tr("Your library didn’t load"), tr("This is what the device remembers."))
            }
            Card {
                Button { core.refresh() } label: { Line(text: tr("Update from the account"), icon: .refresh, opens: false) }.buttonStyle(.press)
            }
            Remark(tr("Your add-ons, library and progress are the same in every app that uses this account."))
            TraktCard()
            Button { asksToSignOut = true } label: { Text("Sign out").foregroundStyle(theme.danger) }
                .buttonStyle(.theme(.quiet, fills: true))
                .padding(.horizontal, measures.margin)
                .confirmationDialog("Sign out?", isPresented: $asksToSignOut, titleVisibility: .visible) {
                    Button("Sign out", role: .destructive) { core.send(.signOut) }
                } message: { Text("Your library stays in your account and leaves this device.") }
        }
    }

    private func problem(_ title: String, _ text: String) -> some View {
        Message(icon: .info, title: title, text: text).padding(.horizontal, measures.margin)
    }
}

/// Keeps what is watched on Trakt too. The account does that itself, once the viewer has connected the two in the browser.
private struct TraktCard: View {
    @Environment(Core.self) private var core
    @Environment(\.openURL) private var openURL
    @State private var isConnecting = false

    var body: some View {
        let hasTrakt = core.account.hasTrakt
        Card {
            if hasTrakt {
                InfoLine(name: "Trakt", value: tr("Connected"))
                Rule()
                Button { core.send(.leaveTrakt) } label: { Line(text: tr("Disconnect Trakt"), icon: .close, opens: false) }.buttonStyle(.press)
            } else {
                Button(action: connect) { Line(text: tr("Connect Trakt"), icon: .stats, value: isConnecting ? tr("Waiting for you") : "") }
                    .buttonStyle(.press)
                    .disabled(core.account.traktPage == nil)
            }
        }
        .task(id: isConnecting) { await wait() }
        Remark(hasTrakt ? tr("What you watch is added to your history on Trakt. Its lists are among your add-ons.")
            : isConnecting ? tr("Sign in to Trakt in the browser, and come back here.")
            : tr("For a history of what you watch on Trakt. PPlay then tells your account what plays, and your account tells Trakt."))
    }

    private func connect() {
        guard let page = core.account.traktPage else { return }
        openURL(page)
        isConnecting = true
    }

    /// The browser doesn't say when it is done. PPlay sleeps while the browser is in front, so this mostly asks once it is back.
    private func wait() async {
        guard isConnecting else { return }
        for _ in 0..<200 {
            do { try await Task.sleep(for: .seconds(3)) } catch { return }
            if core.account.hasTrakt { core.send(.addTraktLists); break }
            core.send(.askAboutTrakt)
        }
        isConnecting = false
    }
}
