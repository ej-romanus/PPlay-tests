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
    /// "Comes out on March 14", for what nobody can have yet.
    var coming: String?
    /// What plays now, for the list over the player.
    var playing: SourceChoice?
    /// What was tried there.
    var givenUp = GivenUp()
    /// Without it no source can be downloaded from here. The player has none.
    var download: ((SourceChoice) -> Void)?

    var body: some View {
        SourceSheetBody(title: title, video: video, about: about, openAddons: openAddons, isDrawn: isDrawn, coming: coming, playing: playing, givenUp: givenUp,
                        download: download)
            .themed(tint: Pictures.shared.knownTint(of: title.poster ?? about.poster))
    }
}

private struct SourceSheetBody: View {
    let title: TitleRef
    let video: String?
    let about: FilmAbout
    let openAddons: (() -> Void)?
    let isDrawn: Bool
    let coming: String?
    let playing: SourceChoice?
    let givenUp: GivenUp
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
    /// There was no connection since it last asked.
    @State private var wasOffline = false
    /// Something else was opened in the core while this is up, and the list asked for its own title once more.
    @State private var hasReturned = false
    @State private var part = ShownSources.Part.all
    @State private var wish = ShownSources.Wish()
    /// When there was something to read.
    @State private var since: ContinuousClock.Instant?
    /// The viewer asked for the best first, so what comes in has its place at once.
    @State private var sortsAgain = false
    /// The title is on the device, and Play goes for that.
    @State private var playsDownload = false
    /// How often the list began again at its top.
    @State private var top = 0
    /// When the rows at the top last changed places.
    @State private var moved: ContinuousClock.Instant?
    /// The hint about holding a row stands above the list, until it was there a few times.
    @State private var isNew = false
    @AppStorage(KeptSources.changeKey) private var kept = 0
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
        var hints: [String]
        var kept: Int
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
                if isNew, hasHint { Text(Self.hint).lettering(13).foregroundStyle(theme.muted).padding(.horizontal, edge) }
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
            let times = UserDefaults.standard.integer(forKey: "SourceHintTimes")
            if download != nil, times < 3 {
                isNew = true
                UserDefaults.standard.set(times + 1, forKey: "SourceHintTimes")
            }
        }
        .onChange(of: sources == nil) {
            guard sources == nil, read != nil, !hasReturned else { return }
            hasReturned = true
            open()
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
        .task(id: Asked(round: round, sources: sources, advice: AnimeAdvice.shared.known(for: video ?? title.id), limit: DearData.shared.limit,
                        hints: core.sourceHints(of: title), kept: kept)) {
            // The answers from before are still there for a moment after asking again.
            if round > 0, read == nil { try? await Task.sleep(for: .milliseconds(150)) }
            guard !Task.isCancelled, let sources else { return }
            let now = await SourceChooser.listedAway(sources, taste: .saved(for: title, video: video, details: core.details(of: title)))
            guard !Task.isCancelled else { return }
            take(now, from: sources)
            if frameMode == .waiting { chooseFramePair() }
        }
        // What failed without a connection comes in by itself, and what came in stays. A new one needs a moment until it carries something.
        .task(id: core.isOffline) {
            if core.isOffline { return wasOffline = true }
            guard wasOffline else { return }
            try? await Task.sleep(for: .milliseconds(600))
            guard !Task.isCancelled else { return }
            wasOffline = false
            if read?.groups.contains(where: { $0.state == .failed }) != false { open() }
        }
        .modifier(SourceSheetShape(isWide: isWide, size: size))
        .sheetSize(width: size.width, height: size.height, isGrown: true)
    }

    /// Of the card in wide windows. A film can have two hundred sources, so it is as high as there is room for.
    private var size: CGSize {
        CGSize(width: max(480, min(640 * measures.letters, measures.window.width - 80)), height: max(480, min(860 * measures.letters, measures.window.height - 120)))
    }

    private func take(_ now: SourceList, from sources: Sources) {
        let before = leading, isDone = SourceChooser.hasAnswered(sources)
        var title = title
        title.video = video
        playsDownload = download != nil && Downloads.shared.items.finished(title) != nil
        (read, listed) = (sources, now)
        shown.take(now.all, isDone: isDone)
        if !before.isEmpty, before != leading { moved = .now }
        // Nobody has read much of it yet. Later, what is new goes to the end, and a button brings it up.
        if sortsAgain || since.map({ $0.duration(to: .now) < .seconds(2.5) }) ?? true { shown.sort(like: now.all) }
        sortsAgain = false
        if since == nil, !now.all.isEmpty { since = .now }
        if isDone, !shown.has(part) { part = .all }
    }

    // MARK: Its parts

    private var handle: some View {
        Capsule().fill(theme.muted).opacity(0.5).frame(width: 36, height: 5).padding(.top, 8).accessibilityHidden(true)
    }

    private var head: some View {
        HStack(alignment: .top, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Choose a source").lettering(23, .bold).tracking(-0.23).accessibilityAddTraits(.isHeader)
                if !subject.isEmpty { Text(subject).lettering(15, .semibold).lineLimit(1) }
                if !shown.all.isEmpty || !isDone {
                    Text(SourceWords.count(shown.all.count, asking: read.map(SourceChooser.stillAsking) ?? [], isDone: isDone))
                        .lettering(14).foregroundStyle(theme.muted)
                }
                if listed.isLimited, let first = listed.all.first {
                    Text(DataLimit.saved.excess(first.facts) == 0 ? tr("On mobile data, Play picks at most \(DataLimit.saved.name).")
                        : tr("All of these are over your limit for mobile data. Play picks the one closest to it."))
                        .lettering(14).foregroundStyle(theme.muted)
                }
                if playsDownload { Text("Play takes your download.").lettering(14).foregroundStyle(theme.muted) }
                else if staysWithLast { staying }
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

    /// The episode, or the film's name.
    private var subject: String { title.isSeries && video != nil ? about.detail ?? about.title : about.title }

    private var staysWithLast: Bool {
        guard KeptSources.has(title.id) || KeptSources.hasLately(playedID) else { return false }
        return listed.all.contains { !$0.isStray && $0.holds(read?.last) }
    }

    private var playedID: String { video ?? title.playedID }

    private var staying: some View {
        let words = Text("Play stays with the source used before.").lettering(14).foregroundStyle(theme.muted)
        let button = WordButton(tr("Always take the best"), size: 14) {
            sortsAgain = true
            KeptSources.free(title.id, video: playedID)
        }
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) { words.fixedSize(); button.fixedSize() }
            VStack(alignment: .leading, spacing: 0) { words; button }
        }
    }

    private var chips: some View {
        let new = shown.newAbove(listed.all, besides: leading)
        return ScrollView(.horizontal) {
            HStack(spacing: 6) {
                if new > 0 {
                    Chip(text: tr("\(count: new) new, sort again"), isOn: false) {
                        shown.sort(like: listed.all)
                        top += 1
                    }
                }
                ForEach(shown.parts) { choice in
                    // Each keeps its place, so that no other one comes under the finger.
                    let isEmpty = isDone && choice != part && !shown.has(choice)
                    Chip(text: tr(known: choice.rawValue), isOn: choice == part) {
                        part = choice
                        shown.sort(like: listed.all)
                    }
                    .disabled(isEmpty)
                    .opacity(isEmpty ? 0.45 : 1)
                }
                if shown.all.count > 2 { wishMenu }
            }
        }
        .scrollIndicators(.never)
        .contentMargins(.horizontal, edge, for: .scrollContent)
        .showsArrows(32)
        .fixedSize(horizontal: false, vertical: true)
    }

    /// The order, and what to leave out.
    private var wishMenu: some View {
        let name = wish.name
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
            ChipFace(text: name ?? tr("Sort and filter"), isOn: name != nil, icon: .updown)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel("Sort and filter")
        .accessibilityValue(name ?? tr("As usual"))
    }

    private var list: some View {
        // These stand above everything else, and not in the list a second time.
        let leading = leading, first = leading.compactMap { id in listed.all.first { $0.id == id } }
        let choices = first + shown.part(part, wish).filter { !leading.contains($0.id) }, taken = taken
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if shown.all.isEmpty { blanks }
                else if choices.isEmpty { nothingFits }
                ForEach(choices) { choice in
                    Button { tap(choice) } label: {
                        SourceRow(choice: choice, marks: marks(of: choice, taken: taken), isWide: isWide, didNotOpen: !isPlaying(choice) && givenUp.hasDied(choice))
                    }
                    .buttonStyle(.press)
                    .disabled(!Self.plays(choice) && choice.source.page == nil)
                    .contextMenu { if Self.plays(choice) { menu(choice) } }
                    .overlay(alignment: .top) { if choice.id != choices.first?.id { Rule() } }
                }
                if choices.contains(where: \.facts.isTorrent) {
                    Text("Sources that people share come from their devices, and yours can send parts of them on. They can see your internet address meanwhile.")
                        .lettering(14).foregroundStyle(theme.muted).padding(.top, 14)
                }
                if !isNew, download != nil, choices.contains(where: Self.plays) {
                    Text(Self.hint).lettering(14).foregroundStyle(theme.muted).padding(.top, 14)
                }
                silent
            }
            .padding(.horizontal, edge)
            .padding(.bottom, 34)
        }
        .scrollIndicators(.never)
        // Another part of the list starts at its top, and so does another order.
        .id(part)
        .id(wish.order)
        .id(top)
    }

    private var nothingFits: some View {
        let words = switch (wish.name == nil, isDone) {
        case (true, true): tr("None of the sources is in this size.")
        case (true, false): tr("None of the sources so far is in this size.")
        case (false, true): tr("None of the sources fits.")
        case (false, false): tr("None of the sources so far fits.")
        }
        return VStack(alignment: .leading, spacing: 4) {
            Text(words).lettering(15).foregroundStyle(theme.muted)
            if wish.name != nil { WordButton(tr("Show all of them"), size: 15) { (wish, part) = (ShownSources.Wish(), .all) } }
        }
        .padding(.vertical, 20)
    }

    /// The ids of what stands at the top: what Play takes, and the two picks.
    private var leading: [String] {
        guard part == .all, wish == ShownSources.Wish() else { return [] }
        let taken = taken
        return (taken.map { [$0] } ?? []) + listed.picks(for: .saved).filter { $0 != taken }
    }

    /// What Play would start. In the player something plays already.
    private var taken: String? {
        guard download != nil, frameMode == .idle, !playsDownload else { return nil }
        return listed.all.first { Self.plays($0) && !$0.isStray }?.id
    }

    private func isPlaying(_ choice: SourceChoice) -> Bool { playing.map { choice.holds($0.id) || choice.fileKey == $0.fileKey } ?? false }

    private var hasHint: Bool { download != nil && shown.all.contains(where: Self.plays) }

    #if os(macOS)
    private static let hint = tr("Right-click a source to download it, or to read what its symbols mean.")
    #else
    private static let hint = tr("Touch and hold a source to download it, or to read what its symbols mean.")
    #endif

    private func marks(of choice: SourceChoice, taken: String?) -> [String] {
        let frameMark: String? = if choice.id == pickedOrdinary?.id { "Ordinary copy" }
            else if choice.id == pickedHDR?.id { "HDR10 copy" }
            else { nil }
        let isPlaying = isPlaying(choice), wasUsed = choice.holds(read?.last) && !choice.isStray && !isPlaying
        // Only at the top of the usual list. Elsewhere the row stands among others.
        let isTaken = choice.id == taken && part == .all && wish == ShownSources.Wish()
        let marks: [String?] = [frameMark, isPlaying ? tr("Playing now") : nil, isTaken ? tr("Play takes this one") : nil, listed.pickName(choice.id),
                                choice.advice?.name, wasUsed ? tr("Used before") : nil]
        return marks.compactMap { $0 }
    }

    /// The badges in words, and which player it is for.
    private func words(of choice: SourceChoice) -> [String] {
        choice.facts.badges.map(\.words) + [choice.facts.usesApplePlayer ? tr("Plays in Apple’s player") : tr("Plays in mpv")]
    }

    @ViewBuilder private func menu(_ choice: SourceChoice) -> some View {
        // A finger can't stand on a badge as a pointer does, so their names are here too.
        #if os(macOS)
        // A Mac's menu has titles of one line only.
        Section { ForEach(Array(words(of: choice).enumerated()), id: \.offset) { _, words in Text(words) } }
        Button { pick(choice) } label: { Label { Text("Play") } icon: { Image("icon-\(Icon.film.rawValue)") } }
        #else
        Section(words(of: choice).joined(separator: "\n")) {
            Button { pick(choice) } label: { Label { Text("Play") } icon: { Image("icon-\(Icon.film.rawValue)") } }
        }
        #endif
        // The same file, for when one add-on's link doesn't work.
        ForEach(choice.also.filter { !$0.addon.isEmpty && $0.addon != choice.addon }) { other in
            Button(tr("Play from \(other.addon)")) { pick(choice, from: other) }
        }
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
                .frame(minHeight: 74)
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
        let hasAddons = read?.groups.isEmpty == false && core.mayHaveMuch
        let areSilent = read?.groups.isEmpty == false && read?.groups.allSatisfy { $0.state == .failed } == true
        return GeometryReader { area in
            ScrollView {
                Group {
                    if areSilent {
                        Notice(icon: .cloud, title: core.isOffline ? tr("You’re offline") : tr("Your add-ons didn’t answer"),
                               text: core.isOffline ? tr("It comes in as soon as you’re online again.") : tr("They may be busy. You can ask them again.")) {
                            tryAgain(.main)
                        }
                    } else if hasAddons, let coming {
                        Notice(icon: .calendar, title: tr("Not out yet"), text: tr("\(coming). Add-ons usually have it soon after.")) { tryAgain(.quiet) }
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
            Button(core.mayHaveMuch ? tr("Add an add-on") : tr("Find an add-on")) { leave(for: openAddons) }.buttonStyle(.theme(look, height: 50, fills: true))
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

    private func tap(_ choice: SourceChoice) {
        // What stood there a moment ago was another one.
        if let moved, moved.duration(to: .now) < .milliseconds(400) { return }
        pick(choice)
    }

    /// - Parameter other: the same file from the add-on that the viewer wants it from.
    private func pick(_ choice: SourceChoice, from other: SourceChoice? = nil) {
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
        let source = other ?? choice.also.first { $0.id == read?.last } ?? choice
        // Whoever takes the best one wants the best the next time too, and not this one for ever.
        let isBest = !listed.isLimited && choice.id == listed.picks(for: .saved).first ?? listed.all.first?.id
        leave { [stage, core, about] in stage.play(source, of: title, about: about, isPicked: true, keeps: !isBest, with: core) }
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
        (read, since) = (nil, nil)
        round += 1
    }
}

private struct SourceSheetShape: ViewModifier {
    let isWide: Bool
    let size: CGSize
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
        if isWide, #available(iOS 18, macOS 15, *) { content.presentationSizing(CardSizing(size: size)) } else { content }
    }
}

@available(iOS 18, macOS 15, *)
private struct CardSizing: PresentationSizing {
    let size: CGSize

    func proposedSize(for root: PresentationSizingRoot, context: PresentationSizingContext) -> ProposedViewSize {
        ProposedViewSize(size)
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
