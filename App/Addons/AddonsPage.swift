import SwiftUI

struct AddonsPage: View {
    /// `nil` below the bar at the top, where this is a place of its own.
    var goBack: (() -> Void)?
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    /// No room beside the page's name.
    private var isStacked: Bool { measures.kind == .phone || textSize.isAccessibilitySize }

    /// Someone who has none that plays much has no link to one either.
    private var isNew: Bool { !core.givesSources }

    var body: some View {
        NamedPage(name: tr("Add-ons"), goBack: goBack) {
            if !isStacked { HStack(spacing: 10) { buttons } }
        } content: {
            if isStacked { VStack(spacing: 10) { buttons }.padding(.horizontal, measures.margin) }
            if !isNew || core.account.addonsFailed {
                Card {
                    NavigationLink(value: SettingsStep.shop) { Line(text: tr("Find add-ons"), icon: .search) }.buttonStyle(.press)
                }
            }
            if core.account.addonsFailed {
                Message(icon: .info, title: tr("Your account’s add-ons didn’t load"),
                        text: tr("These are the ones on this device. You can change them once your account’s have loaded."))
                    .padding(.horizontal, measures.margin)
            }
            if !core.addons.isEmpty {
                Card {
                    ForEach(core.addons) { addon in
                        if addon.id != core.addons.first?.id { Rule() }
                        NavigationLink(value: SettingsStep.addon(addon.url)) { AddonLine(addon: addon) }.buttonStyle(.press)
                    }
                }
            }
            Remark(tr("Add-ons come from other people. Add only what you trust."))
        }
        .refreshesWithMark { await core.refreshAndWait() }
    }

    @ViewBuilder private var buttons: some View {
        if core.account.addonsFailed {
            // None can be added before that.
            Button("Try again") { core.refresh() }.buttonStyle(style(.main))
        } else if isNew {
            NavigationLink(value: SettingsStep.shop) { Caption(tr("Find add-ons"), .search, size: 22) }.buttonStyle(style(.main))
            Button("Add an add-on") { places.addAddon() }.buttonStyle(style(.quiet))
        } else {
            Button { places.addAddon() } label: { Caption(tr("Add an add-on"), .plus, size: 22) }.buttonStyle(style(.main))
        }
    }

    private func style(_ look: ThemeButtonStyle.Look) -> ThemeButtonStyle {
        isStacked ? .theme(look, fills: true) : .theme(look, height: 46, padding: 18)
    }
}

private struct AddonLine: View {
    let addon: Addon
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        HStack(spacing: 13) {
            AddonTile(addon: addon)
            VStack(alignment: .leading, spacing: 2) {
                Text(addon.name).lettering(16, .semibold).foregroundStyle(theme.text)
                let gives = addon.givesText
                if !gives.isEmpty { Text(gives).lettering(14).foregroundStyle(theme.muted) }
                if addon.fixed, textSize.isAccessibilitySize { fixed }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            if addon.fixed, !textSize.isAccessibilitySize { fixed }
            IconView(.right, size: 16).foregroundStyle(theme.muted)
        }
        .padding(.horizontal, 14).padding(.vertical, 10)
        .frame(minHeight: 72)
        .contentShape(Rectangle())
    }

    private var fixed: some View { Text("Built in").lettering(14).foregroundStyle(theme.muted) }
}
