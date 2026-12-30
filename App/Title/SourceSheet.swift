import SwiftUI

/// Every source of a film or episode. A sheet on iPhone, a card in the middle of wide windows.
struct SourceSheet: View {
    let title: TitleRef
    /// `nil` for a film whose own id is all there is.
    let video: String?
    let about: FilmAbout
    /// Without it the list doesn't offer to add an add-on.
    var openAddons: (() -> Void)?
    /// Drawn or animated title, used as the default when collecting HDR training frames.
    var isDrawn = false
    /// Without it no source can be downloaded from here.
    var download: ((SourceChoice) -> Void)?

    var body: some View {
        SourceSheetBody(title: title, video: video, about: about, openAddons: openAddons, isDrawn: isDrawn, download: download)
            .themed(tint: Pictures.shared.knownTint(of: title.poster ?? about.poster))
    }
}

private struct SourceSheetBody: View {
    let title: TitleRef
    let video: String?
    let about: FilmAbout
    let openAddons: (() -> Void)?
    let isDrawn: Bool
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
    @State private var wish = ShownSources.Wish()
    /// The player can't come up before the sheet has gone.
    @State private var afterwards: (() -> Void)?
    /// Collecting matched SDR + HDR10 training frames directly from two sources without downloading either film.
    private enum FrameMode { case idle, waiting, manual }
    @State private var frameMode = FrameMode.idle
    @State private var pickedOrdinary: SourceChoice?
    @State private var pickedHDR: SourceChoice?
    @State private var frameDrawn = false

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
            FrameJobBannerSlot().padding(.horizontal, edge)
            if frameMode == .waiting {
                Text("Looking for SDR and HDR10 sources…").lettering(14).foregroundStyle(theme.muted).padding(.horizontal, edge)
            } else if frameMode == .manual {
                framePickerBanner.padding(.horizontal, edge)
            }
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
        .onAppear {
            frameDrawn = isDrawn
            if sources == nil { open() }
        }
        .onChange(of: HDRFrameCollector.shared.isBusy) { _, busy in
            if busy { stopPickingFrames() }
        }
        .onDisappear {
            if frameMode == .waiting { stopPickingFrames() }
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
            if frameMode == .waiting { chooseFramePair() }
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
                    Text(DataLimit.saved.excess(first.facts) == 0 ? tr("On mobile data Play takes \(DataLimit.saved.name).")
                        : tr("None is within your limit for mobile data. Play takes the closest one."))
                        .lettering(14).foregroundStyle(theme.muted)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if HDRFrameCollector.shared.isWanted, frameMode != .idle || shown.all.count(where: Self.plays) >= 2 {
                Chip(text: frameMode == .idle ? "HDR frames" : tr("Cancel"), isOn: frameMode != .idle) {
                    if frameMode == .idle { chooseFramePair() }
                    else { stopPickingFrames() }
                }
                .disabled(HDRFrameCollector.shared.isBusy)
                .contextMenu {
                    Button("Choose SDR and HDR10 manually…") { startPickingFrames(with: nil) }
                }
                .accessibilityHint(frameMode == .idle ? "Choose SDR and HDR10 sources automatically and collect matching frames." : "Stop choosing sources.")
            }
            IconButton(tr("Close"), .close, size: 22, disc: theme.surface) { dismiss() }.keyboardShortcut(.cancelAction)
        }
    }

    private var chips: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(shown.parts) { choice in
                    Chip(text: tr(known: choice.rawValue), isOn: choice == part) {
                        part = choice
                        shown.sort(like: listed.all)
                    }
                }
                if shown.all.count > 2 { wishMenu }
            }
        }
        .scrollIndicators(.hidden)
        .contentMargins(.horizontal, edge, for: .scrollContent)
        .showsArrows(32)
        .fixedSize(horizontal: false, vertical: true)
    }

    /// The order, and what to leave out.
    private var wishMenu: some View {
        let shape = RoundedRectangle(cornerRadius: min(theme.corner, 22)), name = wish.name, ink = name == nil ? theme.text : theme.onAccent
        return Menu {
            Picker("Order", selection: $wish.order) { ForEach(shown.orders) { Text($0.name).tag($0) } }.pickerStyle(.inline)
            if shown.hasBothPictures || wish.needsHDR { Toggle("Only HDR and Dolby Vision", isOn: $wish.needsHDR) }
            if !shown.addons.isEmpty {
                Picker("Add-on", selection: $wish.addon) {
                    Text("Every add-on").tag(String?.none)
                    ForEach(shown.addons, id: \.self) { Text($0).tag(Optional($0)) }
                }
                .pickerStyle(.inline)
            }
        } label: {
            HStack(spacing: 7) {
                IconView(.updown, size: 17)
                Text(name ?? tr("Sort and filter")).lettering(15, .semibold).lineLimit(1)
            }
            .foregroundStyle(ink)
            .padding(.horizontal, 15)
            .frame(minHeight: 44)
            .background(name == nil ? theme.surface : theme.accent, in: shape)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel("Sort and filter")
        .accessibilityValue(name ?? tr("As usual"))
    }

    private var list: some View {
        let picks = part == .all && wish == ShownSources.Wish() ? listed.picks(for: .saved).compactMap { id in listed.all.first { $0.id == id } } : []
        // The two picks stand above everything else, and not in the list a second time.
        let choices = picks + shown.part(part, wish).filter { choice in !picks.contains { $0.id == choice.id } }
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if shown.all.isEmpty { blanks }
                else if choices.isEmpty {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(wish.name == nil ? tr("None of the sources so far is in this size.") : tr("None of the sources so far fits.")).lettering(15).foregroundStyle(theme.muted)
                        if wish.name != nil { WordButton(tr("Show all of them"), size: 15) { (wish, part) = (ShownSources.Wish(), .all) } }
                    }
                    .padding(.vertical, 20)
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
        // Another part of the list starts at its top, and so does another order.
        .id(part)
        .id(wish.order)
    }

    #if os(macOS)
    private static let hint = tr("Right-click a source to download it, or to read what its symbols mean.")
    #else
    private static let hint = tr("Touch and hold a source to download it, or to read what its symbols mean.")
    #endif

    private func marks(of choice: SourceChoice) -> [String] {
        let frameMark: String? = if choice.id == pickedOrdinary?.id { "Ordinary copy" }
            else if choice.id == pickedHDR?.id { "HDR10 copy" }
            else { nil }
        return [frameMark, listed.pickName(choice.id), choice.advice?.name, choice.id == read?.last && !choice.isStray ? tr("Used before") : nil].compactMap { $0 }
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
        if let file = choice.source.file, !file.isEmpty { Section("File") { Text(file) } }
        if HDRFrameCollector.shared.isWanted {
            Button { startPickingFrames(with: choice) } label: {
                Label { Text("Collect HDR frames from this…") } icon: { Image("icon-\(Icon.picture.rawValue)") }
            }
            .disabled(HDRFrameCollector.shared.isBusy)
        }
        if let download {
            let isInstead = Downloads.shared.find(title: title.id, video: video ?? title.id) != nil
            Button { leave { download(choice) } } label: {
                Label { Text(isInstead ? tr("Download this one instead") : tr("Download")) } icon: { Image("icon-\(Icon.drop.rawValue)") }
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
                ForEach(names, id: \.self) { Text(tr("\($0) didn’t answer")).lettering(14).foregroundStyle(theme.muted) }
                WordButton(tr("Ask again"), size: 15, action: askAgain)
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
                        Notice(icon: .cloud, title: core.isOffline ? tr("You’re offline") : tr("Your add-ons didn’t answer"),
                               text: core.isOffline ? tr("Connect to the internet, then ask again.") : tr("They may be busy. You can ask them again.")) {
                            tryAgain(.main)
                        }
                    } else if hasAddons {
                        Notice(icon: .search, title: tr("No add-on has this one yet"),
                               text: tr("New and rare titles can take a while to turn up. You can ask again, or add an add-on that covers more.")) {
                            tryAgain(.main)
                            addAddon(.quiet)
                        }
                    } else {
                        Notice(icon: .puzzle, title: tr("No add-on has sources yet"), text: tr("Add-ons find where films and series can be played.")) {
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

    private var framePickerBanner: some View {
        let prompt: String = if pickedHDR != nil {
            "Choose the ordinary (SDR) copy"
        } else if pickedOrdinary == nil {
            "1 of 2: choose the ordinary (SDR) copy"
        } else {
            "2 of 2: choose the HDR10 copy"
        }
        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(prompt).lettering(15, .bold)
                    Text(isDone && listed.framePair == nil ? "No automatic match. Choose the sources manually." : "PPlay checks both video formats before matching frames.")
                        .lettering(13).foregroundStyle(theme.muted)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Chip(text: frameDrawn ? "Drawn" : "Filmed", isOn: frameDrawn) { frameDrawn.toggle() }
            }
            if let picked = pickedOrdinary ?? pickedHDR {
                HStack(spacing: 8) {
                    Text("\(pickedOrdinary != nil ? "Ordinary" : "HDR10"): \(picked.summary)")
                        .lettering(13).foregroundStyle(theme.muted).lineLimit(1)
                    Spacer(minLength: 4)
                    WordButton("Clear", size: 13) { pickedOrdinary = nil; pickedHDR = nil }
                }
            }
        }
        .padding(12)
        .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
    }

    // MARK: What it does

    private static func plays(_ choice: SourceChoice) -> Bool { choice.source.kind == .link || choice.source.kind == .torrent }

    private func stopPickingFrames() {
        frameMode = .idle
        pickedOrdinary = nil
        pickedHDR = nil
    }

    private func chooseFramePair() {
        guard !HDRFrameCollector.shared.isBusy else { return stopPickingFrames() }
        if listed.framePair != nil {
            let rawName = about.detail.map { "\(about.title) \($0)" } ?? about.title
            HDRFrameCollector.shared.collect(from: listed, title: title, video: video, name: rawName, drawn: isDrawn, with: core)
            stopPickingFrames()
        } else if isDone {
            part = .all
            startPickingFrames(with: nil)
        } else {
            HDRFrameCollector.shared.dismissOutcome()
            frameMode = .waiting
        }
    }

    private func collectFrames(ordinary: SourceChoice, hdr: SourceChoice, drawn: Bool) {
        let rawName = about.detail.map { "\(about.title) \($0)" } ?? about.title
        HDRFrameCollector.shared.collect(ordinary: ordinary, hdr: hdr, name: rawName, drawn: drawn, titleID: title.id, with: core)
        stopPickingFrames()
    }

    private func startPickingFrames(with choice: SourceChoice?) {
        guard !HDRFrameCollector.shared.isBusy else { return }
        HDRFrameCollector.shared.dismissOutcome()
        frameMode = .manual
        frameDrawn = isDrawn
        pickedOrdinary = nil
        pickedHDR = nil
        guard let choice else { return }
        if choice.facts.picture == .plain {
            pickedOrdinary = choice
        } else {
            pickedHDR = choice
        }
    }

    private func pick(_ choice: SourceChoice) {
        guard Self.plays(choice) else {
            if choice.source.kind == .page, let page = choice.source.page { openURL(page) }
            return
        }
        if frameMode == .manual {
            guard !HDRFrameCollector.shared.isBusy else { return }
            if pickedOrdinary == nil {
                if choice.id == pickedHDR?.id { return }
                pickedOrdinary = choice
            } else if pickedHDR == nil {
                if choice.id == pickedOrdinary?.id { return }
                pickedHDR = choice
            }
            if let ord = pickedOrdinary, let hdr = pickedHDR {
                collectFrames(ordinary: ord, hdr: hdr, drawn: frameDrawn)
            }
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

/// Isolated leaf view so 10 Hz frame-collection progress updates never re-render the source list.
private struct FrameJobBannerSlot: View {
    @Environment(\.theme) private var theme

    var body: some View {
        let collector = HDRFrameCollector.shared
        if let job = collector.job {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Collecting frames: \(job.name)").lettering(14, .bold).lineLimit(1)
                        if let sources = job.sources {
                            Text(sources).lettering(12).foregroundStyle(theme.muted).lineLimit(1)
                        }
                        Text(job.summary).lettering(13).foregroundStyle(theme.muted).monospacedDigit()
                    }
                    Spacer(minLength: 8)
                    WordButton("Stop", size: 14) { collector.cancel() }
                }
                ProgressView(value: job.stage.hasDeterminateProgress ? job.progress : nil)
                    .tint(theme.accent)
            }
            .padding(12)
            .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
        } else if let outcome = collector.outcome {
            HStack(alignment: .top, spacing: 8) {
                Message(icon: outcome.isError ? .info : .check, title: outcome.title, text: outcome.text)
                IconButton("Dismiss", .close, size: 16) { collector.dismissOutcome() }
                    .foregroundStyle(theme.muted).padding(.top, 8)
            }
        }
    }
}
