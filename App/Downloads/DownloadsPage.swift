import SwiftUI

/// The films and episodes on this device, the room they take, and those on their way.
struct DownloadsPage: View {
    var goBack: (() -> Void)?

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var asked: Download?
    @State private var asksAboutAll = false

    var body: some View {
        let hasColumns = measures.kind == .wide && !textSize.isAccessibilitySize
        NamedPage(name: tr("Downloads"), goBack: goBack, limit: hasColumns ? 1400 : 960) {
            RoomView()
            if hasColumns {
                HStack(alignment: .top, spacing: 0) {
                    VStack(alignment: .leading, spacing: 26) { lists }.padding(.trailing, 10 - measures.margin)
                    how.padding(.leading, 10 - measures.margin)
                }
            } else {
                VStack(alignment: .leading, spacing: 26) {
                    lists
                    how
                }
            }
        }
        .asksAbout($asked)
        .background { FailuresSeen() }
        // On a view of its own, so that the two questions don't get in each other's way.
        .background {
            Color.clear.confirmationDialog("Remove all downloads?", isPresented: $asksAboutAll, titleVisibility: .visible) {
                Button("Remove all", role: .destructive) { Downloads.shared.removeAll() }
                Button("Cancel", role: .cancel) {}
            } message: { Text("This also stops what is on its way.") }
        }
    }

    private var how: some View { HowView { asksAboutAll = true } }

    @ViewBuilder private var lists: some View {
        OnItsWay { asked = $0 }
        ReadyList { asked = $0 }
        RemoveWatched()
        NoDownloads()
    }
}

/// What failed is on the page, so nothing outside has to point to it. It follows the store alone.
private struct FailuresSeen: View {
    var body: some View {
        let failed = Downloads.shared.items.filter { $0.state.isFailed && $0.again == nil }.map(\.id)
        Color.clear.onChange(of: failed, initial: true) { Downloads.shared.seeFailed() }
    }
}

/// How full the device is.
private struct RoomView: View {
    @State private var total: Int64?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let used = Downloads.shared.used, free = Downloads.shared.free, room = DownloadRoom(used: used, free: free, total: total)
        VStack(alignment: .leading, spacing: 9) {
            GeometryReader { area in
                HStack(spacing: 0) {
                    Rectangle().fill(theme.muted).opacity(0.55).frame(width: area.size.width * room.others)
                    Rectangle().fill(theme.ink).frame(width: used > 0 ? max(3, area.size.width * room.own) : 0)
                }
            }
            .frame(height: 8)
            .background(theme.surface)
            .clipShape(.rect(cornerRadius: min(4, theme.barCorner)))
            .accessibilityHidden(true)
            Text(tr("\(DownloadWords.size(used)) used by PPlay, \(DownloadWords.size(free)) free"))
                .lettering(15).foregroundStyle(theme.muted)
        }
        .padding(.horizontal, measures.margin)
        .task { total = Self.capacity }
    }

    private static var capacity: Int64? {
        (try? URL.homeDirectory.resourceValues(forKeys: [.volumeTotalCapacityKey]))?.volumeTotalCapacity.map { Int64($0) }
    }
}

// MARK: The lists

private struct OnItsWay: View {
    let ask: (Download) -> Void
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let items = Downloads.shared.items.onTheirWay, series = DownloadGetter.shared.series
        if !items.isEmpty || !series.isEmpty {
            HomeSection(name: tr("On its way")) {
                Card {
                    ForEach(items) { item in
                        if item.id != items.first?.id { Rule() }
                        LoadingLine(item: item) { ask(item) }
                    }
                    ForEach(series, id: \.id) { title in
                        if !items.isEmpty || title.id != series.first?.id { Rule() }
                        FindingLine(title: title)
                    }
                }
                .animation(Motion.quick(reduced: reducesMotion), value: items.map(\.id))
                buttons(items)
            }
        }
    }

    @ViewBuilder private func buttons(_ items: [Download]) -> some View {
        let isMany = items.count > 1, isMoving = items.contains(where: \.isMoving), isPaused = !isMoving && items.contains { $0.state == .paused }
        let retries = items.count(where: \.state.isFailed) > 1, waits = Downloads.shared.hold == .wifi && isMoving
        if waits || retries || isMany && (isMoving || isPaused) {
            Wrap(gap: 22, lineGap: 0) {
                if waits { WordButton(tr("Use mobile data this once")) { Downloads.shared.useMobileOnce() } }
                if isMany, isMoving { WordButton(tr("Pause all")) { Downloads.shared.pauseAll() } }
                if isMany, isPaused { WordButton(tr("Carry on with all")) { Downloads.shared.resumeAll() } }
                if retries { WordButton(tr("Try all again")) { Downloads.shared.retryAll() } }
            }
            .padding(.horizontal, measures.margin)
        }
    }
}

/// The episodes of a series for which a source is still looked for.
private struct FindingLine: View {
    let title: TitleRef
    @Environment(\.isOffline) private var isOffline
    @Environment(\.theme) private var theme

    var body: some View {
        let left = DownloadGetter.shared.left(of: title.id)
        DownloadRow {
            DownloadFace(title: title, name: title.name, notes: [DownloadWords.finding(left, isOffline: isOffline)], number: left)
        } end: {
            IconButton(tr("Stop looking for episodes of \(title.name)"), .close, size: 20) { DownloadGetter.shared.stop(title.id) }.foregroundStyle(theme.muted)
        }
    }
}

private struct LoadingLine: View {
    let item: Download
    let ask: () -> Void
    @Environment(\.theme) private var theme

    private struct End {
        var name: String
        var icon: Icon
        var act: () -> Void
    }

    var body: some View {
        let end = end, isFailed = item.state.isFailed, isHeld = Downloads.shared.hold != nil
        let notes = [item.isEpisode ? item.title.name : nil, item.origin.magnet == nil ? nil : tr("Shared by people"), DownloadWords.now(item)]
        DownloadRow {
            Button(action: ask) {
                DownloadFace(title: item.pictured, name: item.episode?.line ?? item.title.name,
                             notes: notes.compactMap { $0 },
                             number: item.state == .running && !isHeld ? DownloadWords.percent(item) : nil,
                             part: isFailed ? nil : item.share)
            }
            .buttonStyle(.press)
            .accessibilityHint("Asks what to do with it")
        } end: {
            IconButton("\(end.name), \(item.fullName)", end.icon, size: 23, action: end.act).foregroundStyle(theme.ink)
        }
    }

    private var end: End {
        switch item.state {
        case .waiting, .running, .done: End(name: tr("Pause"), icon: .hold) { Downloads.shared.pause(item.id) }
        case .paused: End(name: tr("Carry on"), icon: .drop) { Downloads.shared.resume(item.id) }
        case .failed: End(name: tr("Try again"), icon: .refresh) { Downloads.shared.resume(item.id) }
        }
    }
}

private struct ReadyList: View {
    let ask: (Download) -> Void

    var body: some View {
        let groups = DownloadGroup.all(of: Downloads.shared.items.filter(\.isPlayable))
        if !groups.isEmpty {
            HomeSection(name: tr("Ready without a connection")) {
                Card {
                    ForEach(groups) { group in
                        if group.id != groups.first?.id { Rule() }
                        ReadyGroup(group: group, ask: ask)
                    }
                }
            }
        }
    }
}

/// Makes room in one go.
private struct RemoveWatched: View {
    @State private var asks = false
    @Environment(Core.self) private var core
    @Environment(\.measures) private var measures

    var body: some View {
        let watched = Downloads.shared.items.watched(films: core.watched), size = DownloadWords.size(watched.reduce(0) { $0 + $1.bytes })
        if !watched.isEmpty {
            WordButton(tr("Remove what you’ve watched, \(size)"), isDangerous: true) { asks = true }
                .padding(.horizontal, measures.margin)
                .confirmationDialog(watched.count == 1 ? tr("Remove \(watched[0].fullName)?") : tr("Remove \(count: watched.count) downloads?"), isPresented: $asks, titleVisibility: .visible) {
                    Button("Remove", role: .destructive) { watched.map(\.id).forEach(Downloads.shared.remove) }
                    Button("Cancel", role: .cancel) {}
                } message: { Text([Self.names(watched), tr("What you watched stays in your account.")].compactMap { $0 }.joined(separator: "\n\n")) }
        }
    }
}

extension RemoveWatched {
    /// Up to three of them by name. One is in the question already.
    fileprivate static func names(_ watched: [Download]) -> String? {
        guard watched.count > 1 else { return nil }
        let names = watched.prefix(watched.count == 4 ? 4 : 3).map(\.fullName), more = watched.count - names.count
        return (names + (more > 0 ? [tr("and \(count: more) more")] : [])).joined(separator: "\n")
    }
}

/// A film, or a series that opens to its episodes.
private struct ReadyGroup: View {
    let group: DownloadGroup
    let ask: (Download) -> Void
    @State private var isOpen = false
    @State private var asksAboutAll = false
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(Places.self) private var places
    @Environment(\.isOffline) private var isOffline
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    /// The one that the arrow plays.
    private var next: Download? {
        group.next(after: core.continueWatching.first { $0.id == group.items.first?.title.id }?.video)
    }

    private func seen(_ item: Download) -> DownloadSeen { item.seen(films: core.watched, going: core.continueWatching) }

    /// Of a series where the viewer isn't at the first episode any more.
    private var nextNote: String? {
        guard group.items.count > 1, let next else { return nil }
        let seen = seen(next)
        guard next.id != group.items.first?.id || seen.part != nil, seen != .watched else { return nil }
        return [tr("Next: \(next.episode?.line ?? next.title.name)"), seen.left?.afterComma].compactMap { $0 }.joined(separator: ", ")
    }

    var body: some View {
        if let first = group.items.first {
            DownloadRow {
                if group.items.count > 1 {
                    Button {
                        withAnimation(Motion.quick(reduced: reducesMotion)) { isOpen.toggle() }
                    } label: { face(first, [group.note, nextNote], opens: true) }
                        .buttonStyle(.press)
                        .contextMenu {
                            Button { play(next ?? first) } label: { Label { Text("Play") } icon: { Image("icon-play") } }
                            pageButton(TitleRef(type: first.title.type, id: first.title.id, name: first.title.name))
                            Button(tr("Remove these \(count: group.items.count) episodes"), role: .destructive) { asksAboutAll = true }
                        }
                        .accessibilityValue(isOpen ? tr("Open") : tr("Closed"))
                        .accessibilityHint("Shows its episodes")
                } else {
                    menu(first) { face(first, [group.note, seen(first).left], seen: seen(first)) }
                }
            } end: {
                playButton(first.title.name) { play(next ?? first) }
            }
            if isOpen, group.items.count > 1 {
                ForEach(group.items) { item in
                    let seen = seen(item)
                    Rule().padding(.leading, 12)
                    DownloadRow {
                        menu(item) {
                            DownloadFace(name: item.episode?.line ?? item.title.name, notes: [episodeNote(item)], seen: seen).padding(.leading, 8)
                        }
                    } end: {
                        playButton(item.fullName) { play(item) }
                    }
                }
                Rule().padding(.leading, 12)
                Wrap(gap: 22, lineGap: 0) {
                    if !isOffline { WordButton(tr("Go to its page")) { places.open(TitleRef(type: first.title.type, id: first.title.id, name: first.title.name)) } }
                    WordButton(tr("Remove these \(count: group.items.count) episodes"), isDangerous: true) { asksAboutAll = true }
                }
                .padding(.horizontal, 20)
            }
            // Also while the list is closed.
            Color.clear.frame(height: 0)
                .confirmationDialog(tr("Remove \(count: group.items.count) episodes of \(first.title.name)?"), isPresented: $asksAboutAll, titleVisibility: .visible) {
                    Button("Remove them", role: .destructive) { group.items.map(\.id).forEach(Downloads.shared.remove) }
                    Button("Cancel", role: .cancel) {}
                } message: { Text(tr("They take up \(DownloadWords.size(group.bytes)). What you watched stays in your account.")) }
        }
    }

    private func face(_ item: Download, _ notes: [String?], seen: DownloadSeen = .fresh, opens: Bool = false) -> some View {
        DownloadFace(title: item.pictured, name: item.title.name, notes: notes.compactMap { $0 }, seen: seen, isOpen: opens ? isOpen : nil)
    }

    /// Without a connection the page would have nothing to show.
    @ViewBuilder private func pageButton(_ title: TitleRef) -> some View {
        if !isOffline { Button { places.open(title) } label: { Label { Text("Go to its page") } icon: { Image("icon-info") } } }
    }

    @ViewBuilder private func choices(_ item: Download) -> some View {
        Button { play(item) } label: { Label { Text("Play") } icon: { Image("icon-play") } }
        pageButton(item.title)
        Button("Remove download", role: .destructive) { ask(item) }
    }

    /// The season is only said where there is more than one.
    private func episodeNote(_ item: Download) -> String {
        let hasSeasons = Set(group.items.map { $0.episode?.season }).count > 1
        let season = hasSeasons ? item.episode.map { tr("Season \($0.season)") } : nil
        return [season, item.episode?.overall.map { tr("\($0) overall") }, DownloadWords.size(item.bytes)].compactMap { $0 }.joined(separator: ", ")
    }

    private func playButton(_ name: String, act: @escaping () -> Void) -> some View {
        IconButton(tr("Play \(name)"), .play, size: 22, action: act).foregroundStyle(theme.ink)
    }

    private func menu(_ item: Download, @ViewBuilder label: () -> some View) -> some View {
        Menu { choices(item) } label: { label() }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.press)
            .contextMenu { choices(item) }
    }

    private func play(_ item: Download) { stage.play(item.title, about: item.about, with: core) }
}

/// What it is, and a button at its end.
private struct DownloadRow<Face: View, End: View>: View {
    @ViewBuilder let face: Face
    @ViewBuilder let end: End

    var body: some View {
        HStack(spacing: 6) {
            face.frame(maxWidth: .infinity, alignment: .leading)
            end.frame(minWidth: 48, minHeight: 48)
        }
        .padding(.leading, 12).padding(.trailing, 6).padding(.vertical, 11)
    }
}

struct DownloadFace: View {
    /// Whose picture it shows, if any.
    var title: TitleRef?
    let name: String
    let notes: [String]
    /// The one in the last note, which rolls when it changes.
    var number: Int?
    /// How much of it is here, from 0 to 1.
    var part: Double?
    /// How much of it the viewer has seen, for one that is complete.
    var seen = DownloadSeen.fresh
    /// `nil` for what doesn't open.
    var isOpen: Bool?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10))
            : AnyLayout(HStackLayout(spacing: 13))
        layout {
            if let title {
                TitlePicture(title: title, kind: .wide, size: measures.kind == .phone ? CGSize(width: 108, height: 61) : CGSize(width: 132, height: 74),
                             shape: .smallStill, anchor: UnitPoint(x: 0.5, y: 0.3), writesName: false)
                    .overlay(alignment: .bottom) { if let part = part ?? seen.part { ProgressLine(part: part, margin: 7) } }
                    .overlay(alignment: .topTrailing) {
                        if seen == .watched {
                            IconView(.check, size: 15).foregroundStyle(.white).frame(width: 24, height: 24).background(theme.veil(0.7), in: .circle).padding(5)
                                .dynamicTypeSize(.large)
                        }
                    }
            }
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(name).lettering(16, .semibold).foregroundStyle(theme.text)
                    if let isOpen { IconView(isOpen ? .up : .down, size: 16).foregroundStyle(theme.muted) }
                }
                ForEach(Array(notes.enumerated()), id: \.offset) { place, note in
                    HStack(spacing: 5) {
                        // An episode in its series' list has no picture to say it on.
                        if title == nil, seen == .watched, place == 0 { IconView(.check, size: 14).foregroundStyle(theme.ink) }
                        Text(note).lettering(14).foregroundStyle(theme.muted).rolls(place == notes.count - 1 ? number : nil)
                    }
                }
                if title == nil, let part = seen.part { ProgressLine(part: part, margin: 0).frame(maxWidth: 160).padding(.top, 3) }
            }
            .monospacedDigit()
            .multilineTextAlignment(.leading)
        }
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityValue(seen.words ?? "")
    }
}

private struct NoDownloads: View {
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    var body: some View {
        if Downloads.shared.items.isEmpty, !DownloadGetter.shared.isBusy {
            Notice(icon: .drop, title: tr("Nothing downloaded yet"),
                   text: tr("Open a film or series and choose Download. It then plays without a connection."),
                   scene: EmptyScene(icon: .drop)) {
                Button("Find something") { places.show(.home) }.buttonStyle(.theme(.main, height: 50, fills: true))
            }
            .padding(.horizontal, measures.margin).padding(.vertical, 30)
        }
    }
}

// MARK: How downloads work

private struct HowView: View {
    let removeAll: () -> Void

    var body: some View {
        @Bindable var downloads = Downloads.shared
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: tr("How downloads work")) {
                Card {
                    Toggle(isOn: $downloads.onlyWiFi) { LineWords(name: tr("Only on Wi-Fi"), note: tr("A phone’s hotspot counts as mobile data.")) }
                        .toggleStyle(SwitchLook())
                    Rule()
                    Toggle(isOn: $downloads.keepsAhead) {
                        LineWords(name: tr("Keep the next episodes ready"), note: tr("While you watch a downloaded episode, the next two come by themselves. Watched ones go."))
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    Toggle(isOn: $downloads.takesSmaller) {
                        LineWords(name: tr("Take smaller files"), note: tr("Films up to 12 GB and episodes up to 4 GB, where there are such copies."))
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    SpareLine(spare: $downloads.spare)
                }
            }
            Remark(AwayWork.isPossible ? tr("Downloads go on when you leave PPlay. One that people share stops when you close PPlay completely, and goes on when you open it again.")
                   : tr("Downloads go on when you leave PPlay. One that people share only goes on while PPlay is open."))
            RemoveAllButton(act: removeAll)
        }
    }
}

private struct RemoveAllButton: View {
    let act: () -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        if !Downloads.shared.items.isEmpty { WordButton(tr("Remove all downloads"), isDangerous: true, action: act).padding(.horizontal, measures.margin) }
    }
}

private struct SpareLine: View {
    @Binding var spare: Int64
    @Environment(\.theme) private var theme

    private var choices: [Int64] {
        let usual: [Int64] = [5 << 30, 10 << 30, 20 << 30]
        return usual.contains(spare) ? usual : (usual + [spare]).sorted()
    }

    var body: some View {
        Menu {
            Picker("Always leave free", selection: $spare) { ForEach(choices, id: \.self) { Text(DownloadWords.size($0)).tag($0) } }
                .pickerStyle(.inline)
        } label: {
            HStack(spacing: 12) {
                Text("Always leave free").lettering(16, .medium).multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text(DownloadWords.size(spare)).lettering(15).foregroundStyle(theme.muted).lineLimit(1)
                IconView(.updown, size: 17).foregroundStyle(theme.muted)
            }
            .foregroundStyle(theme.text)
            .padding(.horizontal, 14).padding(.vertical, 10)
            .frame(minHeight: 54)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel("Always leave free")
        .accessibilityValue(DownloadWords.size(spare))
    }
}
