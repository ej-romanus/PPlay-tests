import SwiftUI

/// Looks at a link first, shows whose it is, and only then offers to add it.
struct AddAddonSheet: View {
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(\.openURL) private var openURL
    @Environment(\.letters) private var letters
    @Environment(\.dynamicTypeSize) private var textSize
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
    /// Something played before this sheet.
    @State private var playedBefore = true
    /// The address of the add-on that goes once the new one is there.
    @State private var replaced: String?

    private var check: AddonCheck {
        AddonCheck(core.addonFound, isNonsense: isNonsense, wasAdded: adds, own: core.addons, settingUp: places.settingUp)
    }

    /// The first add-on with something to play is in.
    private var isReady: Bool {
        if case .added = check { !playedBefore && core.givesSources && others.isEmpty } else { false }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                head
                field
                AddonAnswer(check: check, isReady: isReady)
                if let problem { Message(icon: .info, title: tr("It wasn’t added"), text: problem) }
                if canAdd, core.account.addonsFailed {
                    Message(icon: .info, title: tr("Your account’s add-ons didn’t load"),
                            text: tr(known: "The add-ons in your account haven't loaded yet. Try again once you are connected."))
                }
                button
                if !others.isEmpty, !isDone { Button("Leave this one out", action: next).buttonStyle(.theme(.quiet, fills: true)).disabled(adds) }
            }
            .padding(.horizontal, 20).padding(.top, 24).padding(.bottom, 16)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .foregroundStyle(theme.text)
        .modifier(SheetLook(height: height))
        .sheetSize(width: 520 * letters, height: min(height, 560 * letters), isGrown: true)
        .onAppear {
            core.send(.forgetAddon)
            playedBefore = core.givesSources
        }
        // One can also come from the add-on's own page while this is open.
        .onChange(of: places.addonLink, initial: true) {
            guard let chosen = places.addonLink else { return }
            places.addonLink = nil
            take(chosen)
        }
        .onDisappear { core.send(.forgetAddon) }
        .onChange(of: link) { if asked != nil, link != asked { startAgain() } }
        .onChange(of: core.notice(of: .addonNotChanged)) { _, notice in
            guard let notice else { return }
            problem = notice.why
            (adds, replaced) = (false, nil)
            core.drop(.addonNotChanged)
        }
        .onChange(of: core.addonFound?.installed) {
            guard let old = replaced, let new = core.addonFound, new.installed else { return }
            replaced = nil
            core.send(.removeAddon(url: old))
            places.addonMoved(from: old, to: new.url)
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
                if wantsLink, !textSize.isAccessibilitySize { paste.padding(.trailing, -10) }
            }
            .boxed()
            .disabled(adds)
            // Beside it, very large text would leave no room for the link.
            if wantsLink, textSize.isAccessibilitySize { paste }
        }
    }

    /// It takes the place of whatever is in the field, such as the link of an add-on that had to be set up first.
    private var paste: some View {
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
    }

    /// Nothing came of the link that is there, if there is one.
    private var wantsLink: Bool {
        switch check {
        case .typing, .nonsense, .silent, .notAddon, .needsSetup: true
        case .looking, .found, .replaces, .here, .added: false
        }
    }

    private var canAdd: Bool {
        switch check {
        case .found, .replaces: true
        default: false
        }
    }

    @ViewBuilder private var button: some View {
        switch check {
        case .typing:
            main(tr("Check the link")) { take(link) }.disabled(link.isEmpty)
            if link.isEmpty {
                WordButton(tr("No link? Find one in the list")) {
                    dismiss()
                    places.findAddons()
                }
                .frame(maxWidth: .infinity)
            }
        case .looking: main(tr("Checking"), action: {}).disabled(true)
        case .nonsense, .silent, .notAddon: main(tr("Check again"), action: look).disabled(link.isEmpty)
        case .found where core.account.addonsFailed, .replaces where core.account.addonsFailed: main(tr("Try again")) { core.refresh() }
        case .found(let addon): main(tr("Add \(addon.name)")) { add() }.disabled(adds)
        case .replaces(_, let old):
            main(tr("Replace it")) { add(insteadOf: old) }.disabled(adds)
            Button("Keep both") { add() }.buttonStyle(.theme(.quiet, fills: true)).disabled(adds)
        case .needsSetup(let addon):
            if let page = addon.settings { main(tr("Open its page")) { openURL(page) } }
        case .added where isReady:
            main(places.waitingTitle.map { tr("Back to \($0.name)") } ?? tr("Find something to watch")) {
                dismiss()
                places.leaveAddons()
            }
            Button("Done") { dismiss() }.buttonStyle(.theme(.quiet, fills: true))
        case .here, .added: if others.isEmpty { main(tr("Done")) { dismiss() } } else { main(tr("Next"), action: next) }
        }
    }

    private func add(insteadOf old: Addon? = nil) {
        problem = nil
        (adds, replaced) = (true, old?.url)
        core.send(.installAddon)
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
        (adds, replaced) = (false, nil)
        problem = nil
        core.send(.forgetAddon)
    }
}

/// What came of looking at the link.
private struct AddonAnswer: View {
    let check: AddonCheck
    /// It is the first one with something to play.
    let isReady: Bool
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
        case .replaces(let addon, _): card(addon, note: tr("You have this one already, with other settings."))
        case .needsSetup(let addon):
            card(addon, note: nil)
            Message(icon: .gear, title: tr("Set it up first"), text: tr("This add-on has a page of its own for that. Choose Install there and come back, or copy its link and paste it here."))
        case .here(let addon): card(addon, note: tr("It’s one of your add-ons already"))
        case .added where isReady: Message(icon: .check, title: tr("You’re ready"), text: tr("Choose a film and press Play."))
        case .added(let addon): Message(icon: .check, title: tr("\(addon.name) is ready"), text: tr("It is asked from now on."))
        }
    }

    private func card(_ addon: Addon, note: String?) -> some View {
        HStack(spacing: 14) {
            AddonTile(addon: addon, size: 52)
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
