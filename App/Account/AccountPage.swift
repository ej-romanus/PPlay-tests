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
            Button { asksToSignOut = true } label: { Text("Sign out").foregroundStyle(theme.ink) }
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
