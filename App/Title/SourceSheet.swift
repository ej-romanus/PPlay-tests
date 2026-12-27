import SwiftUI

/// Every source of a film or episode. A sheet on iPhone, a card in the middle of wide windows.
struct SourceSheet: View {
    let title: TitleRef
    /// `nil` for a film whose own id is all there is.
    let video: String?
    let about: FilmAbout
    /// Without it the list doesn't offer to add an add-on.
    var openAddons: (() -> Void)?
    /// Without it no source can be downloaded from here.
    var download: ((SourceChoice) -> Void)?

    var body: some View {
        SourceSheetBody(title: title, video: video, about: about, openAddons: openAddons, download: download)
            .themed(tint: Pictures.shared.knownTint(of: title.poster ?? about.poster))
    }
}

private struct SourceSheetBody: View {
    let title: TitleRef
    let video: String?
    let about: FilmAbout
    let openAddons: (() -> Void)?
    let download: ((SourceChoice) -> Void)?

    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL

    @State private var shown = ShownSources()
    /// Everything there is now, the best first.
    @State private var listed = SourceList()
    /// What the lists above were made from. The words follow these, so that they never run ahead of the list.
    @State private var read: Sources?
    /// How often the viewer asked again.
    @State private var round = 0
    @State private var part = ShownSources.Part.all
    /// The player can't come up before the sheet has gone.
    @State private var afterwards: (() -> Void)?

    private struct Asked: Equatable {
        var round: Int
        var sources: Sources?
        var advice: ReleaseAdvice?
        var limit: DataLimit
    }

    private var isWide: Bool { measures.kind != .phone }
    private var edge: Double { isWide ? 28 : 20 }
    private var isDone: Bool { read.map(SourceChooser.hasAnswered) ?? false }

    var body: some View {
        let sources = core.sources(of: title, video: video)
        VStack(alignment: .leading, spacing: 14) {
            head.padding(.horizontal, edge)
            if shown.all.isEmpty, isDone {
                nothing
            } else {
                if !shown.all.isEmpty { chips }
                list
            }
        }
        .padding(.top, 22)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .foregroundStyle(theme.text)
        .showsBadgeNames()
        .overlay(alignment: .top) { if !isWide { handle } }
        .onAppear { if sources == nil { open() } }
        .onDisappear {
            afterwards?()
            afterwards = nil
        }
        .asksForAdvice(about: video ?? title.id, of: title)
        .task(id: Asked(round: round, sources: sources, advice: AnimeAdvice.shared.known(for: video ?? title.id), limit: DearData.shared.limit)) {
            // The answers from before are still there for a moment after asking again.
            if round > 0, read == nil { try? await Task.sleep(for: .milliseconds(150)) }
            guard !Task.isCancelled, let sources else { return }
            let now = await SourceChooser.listedAway(sources, taste: .saved(for: title, video: video))
            guard !Task.isCancelled else { return }
            (read, listed) = (sources, now)
            shown.take(now.all, isDone: SourceChooser.hasAnswered(sources))
        }
        .modifier(SourceSheetShape(isWide: isWide))
        .sheetSize(width: 560, height: 580)
    }

    // MARK: Its parts

    private var handle: some View {
        Capsule().fill(theme.muted).opacity(0.5).frame(width: 36, height: 5).padding(.top, 8).accessibilityHidden(true)
    }

    private var head: some View {
        HStack(alignment: .top, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Choose a source").lettering(23, .bold).tracking(-0.23).accessibilityAddTraits(.isHeader)
                if !shown.all.isEmpty || !isDone {
                    Text(SourceWords.count(shown.all.count, asking: read.map(SourceChooser.stillAsking) ?? [], isDone: isDone))
                        .lettering(14).foregroundStyle(theme.muted)
                }
                if listed.isLimited, let first = listed.all.first {
                    Text(DataLimit.saved.excess(first.facts) == 0 ? "On mobile data Play takes \(DataLimit.saved.name)."
                        : "None is within your limit for mobile data. Play takes the closest one.")
                        .lettering(14).foregroundStyle(theme.muted)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            IconButton("Close", .close, size: 22, disc: theme.surface) { dismiss() }.keyboardShortcut(.cancelAction)
        }
    }

    private var chips: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(shown.parts) { choice in
                    Chip(text: choice.rawValue, isOn: choice == part) {
                        part = choice
                        shown.sort(like: listed.all)
                    }
                }
            }
        }
        .scrollIndicators(.hidden)
        .contentMargins(.horizontal, edge, for: .scrollContent)
        .showsArrows(32)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var list: some View {
        let picks = part == .all ? listed.picks(for: .saved).compactMap { id in listed.all.first { $0.id == id } } : []
        // The two picks stand above everything else, and not in the list a second time.
        let choices = picks + shown.part(part).filter { choice in !picks.contains { $0.id == choice.id } }
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if shown.all.isEmpty { blanks }
                else if choices.isEmpty {
                    Text("None of the sources so far is in this size.").lettering(15).foregroundStyle(theme.muted).padding(.vertical, 20)
                }
                ForEach(choices) { choice in
                    Button { pick(choice) } label: {
                        SourceRow(choice: choice, marks: marks(of: choice), isWide: isWide)
                    }
                    .buttonStyle(.press)
                    .disabled(!Self.plays(choice) && choice.source.page == nil)
                    .contextMenu { if Self.plays(choice) { menu(choice) } }
                    .overlay(alignment: .top) { if choice.id != choices.first?.id { Rule() } }
                }
                if download != nil, choices.contains(where: Self.plays) {
                    Text(Self.hint).lettering(14).foregroundStyle(theme.muted).padding(.top, 14)
                }
                silent
            }
            .padding(.horizontal, edge)
            .padding(.bottom, 34)
        }
        .scrollIndicators(.hidden)
        // Another part of the list starts at its top.
        .id(part)
    }

    #if os(macOS)
    private static let hint = "Right-click a source to download it, or to read what its symbols mean."
    #else
    private static let hint = "Touch and hold a source to download it, or to read what its symbols mean."
    #endif

    private func marks(of choice: SourceChoice) -> [String] {
        [listed.pickName(choice.id), choice.advice?.name, choice.id == read?.last ? "Used before" : nil].compactMap { $0 }
    }

    @ViewBuilder private func menu(_ choice: SourceChoice) -> some View {
        // A finger can't stand on a badge as a pointer does, so their names are here too.
        #if os(macOS)
        // A Mac's menu has titles of one line only.
        Section { ForEach(Array(choice.facts.badges.enumerated()), id: \.offset) { _, badge in Text(badge.words) } }
        Button { pick(choice) } label: { Label { Text("Play") } icon: { Image("icon-\(Icon.film.rawValue)") } }
        #else
        Section(choice.facts.badges.map(\.words).joined(separator: "\n")) {
            Button { pick(choice) } label: { Label { Text("Play") } icon: { Image("icon-\(Icon.film.rawValue)") } }
        }
        #endif
        if let download {
            let isInstead = Downloads.shared.find(title: title.id, video: video ?? title.id) != nil
            Button { leave { download(choice) } } label: {
                Label { Text(isInstead ? "Download this one instead" : "Download") } icon: { Image("icon-\(Icon.drop.rawValue)") }
            }
        }
    }

    private var blanks: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(0..<4, id: \.self) { _ in
                HStack(spacing: 14) {
                    TitleBlank(width: 64, height: 28).frame(width: 82, alignment: .leading)
                    VStack(alignment: .leading, spacing: 9) {
                        TitleBlank(width: 150, height: 15)
                        TitleBlank(width: 190, height: 13)
                    }
                }
                .frame(minHeight: isWide ? 74 : 86)
            }
        }
    }

    /// The add-ons that failed, and a way to ask them again.
    @ViewBuilder private var silent: some View {
        let names = read.map(SourceWords.silent) ?? []
        if !names.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(names, id: \.self) { Text("\($0) didn’t answer").lettering(14).foregroundStyle(theme.muted) }
                WordButton("Ask again", size: 15, action: askAgain)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 14)
            .overlay(alignment: .top) { if !shown.all.isEmpty { Rule() } }
        }
    }

    private var nothing: some View {
        let hasAddons = read?.groups.isEmpty == false
        let areSilent = hasAddons && read?.groups.allSatisfy { $0.state == .failed } == true
        return GeometryReader { area in
            ScrollView {
                Group {
                    if areSilent {
                        Notice(icon: .cloud, title: core.isOffline ? "You’re offline" : "Your add-ons didn’t answer",
                               text: core.isOffline ? "Connect to the internet, then ask again." : "They may be busy. You can ask them again.") {
                            tryAgain(.main)
                        }
                    } else if hasAddons {
                        Notice(icon: .search, title: "No add-on has this one yet",
                               text: "New and rare titles can take a while to turn up. You can ask again, or add an add-on that covers more.") {
                            tryAgain(.main)
                            addAddon(.quiet)
                        }
                    } else {
                        Notice(icon: .puzzle, title: "No add-on has sources yet", text: "Add-ons find where films and series can be played.") {
                            if openAddons == nil { tryAgain(.main) } else { addAddon(.main) }
                        }
                    }
                }
                .padding(.horizontal, edge)
                .padding(.bottom, 60)
                .frame(maxWidth: .infinity, minHeight: area.size.height)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
    }

    private func tryAgain(_ look: ThemeButtonStyle.Look) -> some View {
        Button("Try again", action: askAgain).buttonStyle(.theme(look, height: 50, fills: true))
    }

    @ViewBuilder private func addAddon(_ look: ThemeButtonStyle.Look) -> some View {
        if let openAddons {
            Button("Add an add-on") { leave(for: openAddons) }.buttonStyle(.theme(look, height: 50, fills: true))
        }
    }

    // MARK: What it does

    private static func plays(_ choice: SourceChoice) -> Bool { choice.source.kind == .link || choice.source.kind == .torrent }

    private func pick(_ choice: SourceChoice) {
        guard Self.plays(choice) else {
            if choice.source.kind == .page, let page = choice.source.page { openURL(page) }
            return
        }
        var title = title
        title.video = video
        leave { [stage, core, about] in stage.play(choice, of: title, about: about, isPicked: true, with: core) }
    }

    private func leave(for next: @escaping () -> Void) {
        afterwards = next
        dismiss()
    }

    private func open() { core.send(.openTitle(type: title.type, id: title.id, video: video)) }

    private func askAgain() {
        // The core keeps the answers it has for as long as the title is open.
        core.send(.closeTitle)
        open()
        read = nil
        round += 1
    }
}

private struct SourceSheetShape: ViewModifier {
    let isWide: Bool
    @Environment(\.theme) private var theme

    func body(content: Content) -> some View {
        sized(content)
            .presentationDetents(isWide ? [.large] : [.height(640), .large])
            .presentationDragIndicator(.hidden)
            .presentationContentInteraction(.scrolls)
            .presentationCornerRadius(isWide ? theme.panelCorner : 28)
            .presentationBackground(theme.sheet.color)
    }

    @ViewBuilder private func sized(_ content: Content) -> some View {
        if isWide, #available(iOS 18, macOS 15, *) { content.presentationSizing(CardSizing()) } else { content }
    }
}

@available(iOS 18, macOS 15, *)
private struct CardSizing: PresentationSizing {
    func proposedSize(for root: PresentationSizingRoot, context: PresentationSizingContext) -> ProposedViewSize {
        ProposedViewSize(width: 560, height: 580)
    }
}
