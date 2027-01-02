import SwiftUI

/// What one add-on is and does, its settings, and the way to be rid of it.
struct AddonPage: View {
    let address: String
    let goBack: () -> Void
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.openURL) private var openURL
    /// It leaves the list before the page is gone.
    @State private var last: Addon?
    @State private var asksToRemove = false
    @State private var copied = 0
    @State private var isCopied = false

    var body: some View {
        let addon = core.addons.first { $0.url == address }
        NamedPage(name: (addon ?? last)?.name ?? tr("Add-on"), goBack: goBack) {
            if let addon = addon ?? last { about(addon) }
        }
        .onChange(of: addon, initial: true) { if let addon { last = addon } }
    }

    @ViewBuilder private func about(_ addon: Addon) -> some View {
        HStack(spacing: 15) {
            AddonTile(addon: addon, size: 64)
            if let description = addon.description {
                Text(description).lettering(16).lineSpacing(2).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, measures.margin)
        Card {
            let gives = addon.givesText, types = TypeName.list(addon.types)
            if !gives.isEmpty {
                InfoLine(name: tr("Gives you"), value: gives)
                Rule()
            }
            InfoLine(name: tr("Version"), value: addon.version)
            if !types.isEmpty {
                Rule()
                InfoLine(name: tr("Works for"), value: types)
            }
        }
        let page = addon.configurable ? addon.settings : nil
        if page != nil || !addon.fixed {
            Card {
                if let page {
                    Button {
                        places.settingUp = addon.url
                        openURL(page)
                    } label: { Line(text: tr("Set it up"), icon: .gear) }.buttonStyle(.press)
                }
                if !addon.fixed {
                    if page != nil { Rule() }
                    copy(addon)
                }
            }
        }
        if !addon.fixed {
            Button { asksToRemove = true } label: { Text(tr("Remove \(addon.name)")).foregroundStyle(theme.ink) }
                .buttonStyle(.theme(.quiet, fills: true))
                .padding(.horizontal, measures.margin)
                .confirmationDialog(tr("Remove \(addon.name)?"), isPresented: $asksToRemove, titleVisibility: .visible) {
                    Button("Remove", role: .destructive) {
                        core.send(.removeAddon(url: addon.url))
                        goBack()
                    }
                } message: {
                    Text(core.account.state == .signedIn
                        ? tr("It goes from your account, so from your other devices too. Copy its link first if you may want it back.")
                        : tr("Copy its link first if you may want it back."))
                }
        }
    }

    /// Whoever set it up with a key would have to do all of that again without its link.
    private func copy(_ addon: Addon) -> some View {
        Button {
            Device.copyPrivately(addon.url)
            copied += 1
        } label: {
            Line(text: isCopied ? tr("Copied") : tr("Copy its link"), icon: isCopied ? .check : .link,
                 note: addon.isShareable ? "" : tr("It can hold a key of yours. Don’t pass it on."), opens: false)
        }
        .buttonStyle(.press)
        .feels(.done, when: copied)
        .task(id: copied) {
            guard copied > 0 else { return }
            isCopied = true
            AccessibilityNotification.Announcement(tr("Copied")).post()
            try? await Task.sleep(for: .seconds(2))
            if !Task.isCancelled { isCopied = false }
        }
    }
}
