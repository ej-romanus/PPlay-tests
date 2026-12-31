import SwiftUI

/// Looks at a link first, shows whose it is, and only then offers to add it.
struct AddAddonSheet: View {
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(\.openURL) private var openURL
    @State private var link = ""
    /// The link that was looked at last.
    @State private var asked: String?
    @State private var isNonsense = false
    @State private var adds = false
    /// Why the add-on wasn't added.
    @State private var problem: String?
    @State private var height = 300.0
    /// Of a message with several, the ones after this.
    @State private var others: [String] = []
    @State private var count = 0

    private var check: AddonCheck { AddonCheck(core.addonFound, isNonsense: isNonsense, wasAdded: adds) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                head
                field
                AddonAnswer(check: check)
                if let problem { Message(icon: .info, title: tr("It wasn’t added"), text: problem) }
                button
                if !others.isEmpty, !isDone { Button("Leave this one out", action: next).buttonStyle(.theme(.quiet, fills: true)).disabled(adds) }
            }
            .padding(.horizontal, 20).padding(.top, 24).padding(.bottom, 16)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .foregroundStyle(theme.text)
        .modifier(SheetLook(height: height))
        .sheetSize(width: 520, height: min(height, 560))
        .onAppear {
            core.send(.forgetAddon)
            guard let chosen = places.addonLink else { return }
            places.addonLink = nil
            link = chosen
            look(at: chosen)
        }
        .onDisappear { core.send(.forgetAddon) }
        .onChange(of: link) { if asked != nil, link != asked { startAgain() } }
        .onChange(of: core.notice(of: .addonNotChanged)) { _, notice in
            guard let notice else { return }
            problem = notice.message.isEmpty ? tr("Try again in a moment.") : notice.message
            adds = false
            core.drop(.addonNotChanged)
        }
    }

    private var head: some View {
        HStack {
            Text(count > 1 ? tr("Add-on \(count - others.count) of \(count)") : tr("Add an add-on")).lettering(23, .bold).tracking(-0.23).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            IconButton(tr("Close"), .close, size: 22, disc: theme.surface) { dismiss() }.keyboardShortcut(.cancelAction)
        }
    }

    private var field: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Its link").lettering(14, .semibold).accessibilityHidden(true)
            HStack(spacing: 8) {
                TextField("", text: $link, prompt: Text("Paste it here").foregroundStyle(theme.muted))
                    .keyboardType(.URL).submitLabel(.search)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                    .onSubmit { take(link) }
                    .accessibilityLabel("Its link")
                if link.isEmpty {
                    // The system's own button may read what was copied without asking first.
                    PasteButton(payloadType: String.self) { texts in
                        Task { @MainActor in
                            guard let text = texts.first else { return }
                            take(text)
                        }
                    }
                    .labelStyle(.titleOnly)
                    .buttonBorderShape(.roundedRectangle(radius: theme.smallCorner))
                    .tint(theme.selected.color)
                    .padding(.trailing, -10)
                }
            }
            .boxed()
        }
    }

    @ViewBuilder private var button: some View {
        switch check {
        case .typing: main(tr("Check the link")) { take(link) }.disabled(link.isEmpty)
        case .looking: main(tr("Checking"), action: {}).disabled(true)
        case .nonsense, .silent, .notAddon: main(tr("Check again"), action: look).disabled(link.isEmpty)
        case .found(let addon):
            main(tr("Add \(addon.name)")) {
                problem = nil
                adds = true
                core.drop(.addonNotChanged)
                core.send(.installAddon)
            }
            .disabled(adds)
        case .needsSetup(let addon):
            if let page = addon.settings { main(tr("Open its page")) { openURL(page) } }
        case .here, .added: if others.isEmpty { main(tr("Done")) { dismiss() } } else { main(tr("Next"), action: next) }
        }
    }

    private func main(_ text: String, action: @escaping () -> Void) -> some View {
        Button(text, action: action).buttonStyle(.theme(.main, fills: true))
    }

    private var isDone: Bool {
        switch check {
        case .here, .added: true
        default: false
        }
    }

    /// One address, or a message with some in it.
    private func take(_ text: String) {
        others = AddonLinks.all(in: text)
        count = others.count
        if others.isEmpty {
            link = text.trimmingCharacters(in: .whitespacesAndNewlines)
            look()
        } else { next() }
    }

    private func next() {
        guard !others.isEmpty else { return }
        link = others.removeFirst()
        look()
    }

    private func look() { look(at: link) }

    private func look(at text: String) {
        guard !text.isEmpty else { return }
        startAgain()
        asked = text
        Task {
            do { try await core.run(.findAddon(url: text)) } catch { isNonsense = text == asked }
        }
    }

    private func startAgain() {
        asked = nil
        isNonsense = false
        adds = false
        problem = nil
        core.send(.forgetAddon)
    }
}

/// What came of looking at the link.
private struct AddonAnswer: View {
    let check: AddonCheck
    @Environment(\.theme) private var theme

    var body: some View {
        switch check {
        case .typing: EmptyView()
        case .looking:
            HStack(spacing: 13) {
                ProgressView().controlSize(.small)
                Text("Looking for the add-on").lettering(16)
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
        case .nonsense:
            Message(icon: .info, title: tr("That isn’t a link"), text: tr("Copy the add-on’s whole link. It usually ends in manifest.json."))
        case .silent:
            Message(icon: .info, title: tr("Nothing answers there"), text: tr("Check the link and your connection. The add-on may also be down for now."))
        case .notAddon:
            Message(icon: .info, title: tr("That link isn’t an add-on"),
                    text: tr("Something answered, but there is no add-on on that page. Links to add-ons usually end in manifest.json."))
        case .found(let addon): card(addon, note: nil)
        case .needsSetup(let addon):
            card(addon, note: nil)
            Message(icon: .gear, title: tr("Set it up first"), text: tr("This add-on has a page of its own for that. Copy the link it gives you, and paste it here."))
        case .here(let addon): card(addon, note: tr("It’s one of your add-ons already"))
        case .added(let addon):
            Message(icon: .check, title: tr("\(addon.name) is ready"), text: tr("It answers from the next film you open."))
        }
    }

    private func card(_ addon: Addon, note: String?) -> some View {
        HStack(spacing: 14) {
            LetterTile(name: addon.name, size: 52)
            VStack(alignment: .leading, spacing: 3) {
                Text(addon.name).lettering(17, .bold)
                let gives = Words.list(addon.gives.map(\.name.inSentence))
                if let text = note ?? (gives.isEmpty ? addon.description : tr("Gives you \(gives)")) {
                    Text(text).lettering(14).foregroundStyle(theme.muted).lineLimit(4)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(14)
        .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
        .accessibilityElement(children: .combine)
    }
}

/// As high as what is in it, in the theme's colours.
private struct SheetLook: ViewModifier {
    let height: Double
    @Environment(\.theme) private var theme

    func body(content: Content) -> some View {
        let sheet = content
            .presentationDetents([.height(height)])
            .presentationCornerRadius(28)
            .presentationBackground(theme.sheet.color)
        if #available(iOS 18, macOS 15, *) {
            sheet.presentationSizing(.form.fitted(horizontal: false, vertical: true))
        } else {
            sheet
        }
    }
}
