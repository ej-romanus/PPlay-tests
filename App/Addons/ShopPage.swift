import SwiftUI

/// Add-ons that can be added, from the lists that the viewer's own add-ons have. A tap looks at one first, as its link would.
struct ShopPage: View {
    let goBack: () -> Void
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @State private var text = ""
    @State private var gift: Addon.Gift?
    /// None of the viewer's add-ons has such a list.
    @State private var hasNone = false
    @FocusState private var isTyping: Bool

    /// Nothing in this list gives what was asked for, and its chip isn't there to turn that off.
    private var lacksGift: Bool {
        guard let gift, let shop = core.shop, shop.state == .ready else { return false }
        return !shop.gifts.contains(gift)
    }

    var body: some View {
        NamedPage(name: tr("Find add-ons"), goBack: goBack) {
            if let shop = core.shop {
                if shop.state == .ready {
                    SearchField(text: $text, isFocused: $isTyping, prompt: tr("Name or what it does"), label: tr("Search these add-ons")) { isTyping = false }
                        .padding(.horizontal, measures.margin)
                    WordButton(tr("I have a link")) { places.addAddon() }.padding(.horizontal, measures.margin).padding(.vertical, -10)
                }
                chips(shop)
                content(shop)
            } else if hasNone {
                notice(.puzzle, tr("No list to look through"), tr("None of your add-ons has a list of others. You can still add one with its link.")) {
                    Button("Add an add-on") { places.addAddon() }.buttonStyle(.theme(.main, height: 50, fills: true))
                }
            } else {
                loading
            }
        }
        .refreshesWithMark { await core.refreshAndWait { await ask(core.shop?.lists.first(where: \.selected)?.id) } }
        .onAppear { if core.shop == nil { open(nil) } }
        .onChange(of: places.shopGift, initial: true) {
            guard let wanted = places.shopGift else { return }
            places.shopGift = nil
            gift = wanted
        }
        .onChange(of: lacksGift, initial: true) { if lacksGift { gift = nil } }
        .onDisappear {
            // An add-on's own page or another place only hides this one.
            if !(places.addons + places.settings).contains(.shop) { core.send(.closeShop) }
        }
    }

    private func open(_ list: String?) { Task { await ask(list) } }

    private func ask(_ list: String?) async {
        do {
            try await core.run(.openShop(list: list))
            hasNone = false
        } catch { hasNone = core.shop == nil }
    }

    @ViewBuilder private func chips(_ shop: Shop) -> some View {
        let gifts = shop.gifts
        if shop.lists.count > 1 || gifts.count > 1 {
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    if shop.lists.count > 1 {
                        ForEach(shop.lists) { list in
                            Chip(text: Shop.name(of: list), isOn: list.selected) {
                                gift = nil
                                if !list.selected { open(list.id) }
                            }
                        }
                        if gifts.count > 1 { Spacer().frame(width: 8) }
                    }
                    if gifts.count > 1 {
                        ForEach(gifts, id: \.self) { one in
                            Chip(text: one.name, isOn: gift == one) { gift = gift == one ? nil : one }
                        }
                    }
                }
            }
            .scrollIndicators(.hidden)
            .contentMargins(.horizontal, measures.margin, for: .scrollContent)
            .scrollClipDisabled()
            .showsArrows(32)
        }
    }

    @ViewBuilder private func content(_ shop: Shop) -> some View {
        switch shop.state {
        case .waiting, .loading: loading
        case .failed:
            notice(core.isOffline ? .cloud : .refresh, core.isOffline ? tr("You’re offline") : tr("This list didn’t load"),
                   core.isOffline ? tr("It comes in as soon as you’re online again.") : tr("It may be busy, or your connection may be weak.")) {
                Button("Try again") { open(shop.lists.first(where: \.selected)?.id) }.buttonStyle(.theme(.main, height: 50, fills: true))
                Button("I have a link") { places.addAddon() }.buttonStyle(.theme(.quiet, height: 50, fills: true))
            }
            .onChange(of: core.isOffline) { if !core.isOffline { open(shop.lists.first(where: \.selected)?.id) } }
        case .empty: nothing
        case .ready:
            let items = shop.items(matching: text, giving: gift)
            if items.isEmpty {
                nothing
            } else {
                Card {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(items) { item in
                            VStack(spacing: 0) {
                                if item.id != items.first?.id { Rule() }
                                line(item)
                            }
                        }
                    }
                }
                Remark(tr("Other people make these add-ons, and nobody at PPlay has checked them. Add only what you trust."))
            }
        }
    }

    @ViewBuilder private func line(_ item: Shop.Item) -> some View {
        if item.installed {
            NavigationLink(value: SettingsStep.addon(item.addon.url)) { ShopLine(item: item) }.buttonStyle(.press)
        } else {
            Button {
                isTyping = false
                places.addAddon(item.addon.url)
            } label: { ShopLine(item: item) }
                .buttonStyle(.press)
                .accessibilityHint("Looks at it before you add it")
        }
    }

    private var loading: some View {
        ProgressView().controlSize(.large).frame(maxWidth: .infinity).padding(.top, 60).accessibilityLabel("Loading the list")
    }

    private var nothing: some View {
        notice(.puzzle, tr("Nothing here"), tr("No add-on in this list fits. Try another word or another list.")) {}
    }

    private func notice(_ icon: Icon, _ title: String, _ text: String, @ViewBuilder buttons: () -> some View) -> some View {
        Notice(icon: icon, title: title, text: text, buttons: buttons).padding(.horizontal, 24).padding(.top, 60)
    }
}

private struct ShopLine: View {
    let item: Shop.Item
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let addon = item.addon, gives = addon.givesText
        HStack(spacing: 13) {
            AddonTile(addon: addon)
            VStack(alignment: .leading, spacing: 2) {
                Text(addon.name).lettering(16, .semibold).foregroundStyle(theme.text)
                if !gives.isEmpty { Text(gives).lettering(14, .medium).foregroundStyle(theme.text) }
                if let about = addon.description, !about.isEmpty {
                    Text(about).lettering(14).foregroundStyle(theme.muted).lineLimit(textSize.isAccessibilitySize ? 4 : 2)
                }
                if item.installed, textSize.isAccessibilitySize { added }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            if item.installed, !textSize.isAccessibilitySize { added }
            IconView(item.installed ? .right : .plus, size: item.installed ? 16 : 20).foregroundStyle(item.installed ? theme.muted : theme.ink)
        }
        .padding(.horizontal, 14).padding(.vertical, 10)
        .frame(minHeight: 72)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    private var added: some View { Text("Added").lettering(14).foregroundStyle(theme.muted) }
}
