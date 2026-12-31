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
        // On a view of its own, so that the two questions don't get in each other's way.
        .background {
            Color.clear.confirmationDialog("Remove every download?", isPresented: $asksAboutAll, titleVisibility: .visible) {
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

    var body: some View {
        let items = Downloads.shared.items.filter { !$0.isPlayable }, series = DownloadGetter.shared.series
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
                if items.count > 1 { all(items) }
            }
        }
    }

    @ViewBuilder private func all(_ items: [Download]) -> some View {
        if items.contains(where: \.isMoving) {
            WordButton(tr("Pause all")) { Downloads.shared.pauseAll() }.padding(.horizontal, measures.margin)
        } else if items.contains(where: { $0.state == .paused }) {
            WordButton(tr("Carry on with all")) { Downloads.shared.resumeAll() }.padding(.horizontal, measures.margin)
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
        let end = end, isFailed = item.state.isFailed
        DownloadRow {
            Button(action: ask) {
                DownloadFace(title: item.pictured, name: item.episode?.line ?? item.title.name,
                             notes: [item.isEpisode ? item.title.name : nil, DownloadWords.state(item)].compactMap { $0 },
                             number: item.state == .running ? DownloadWords.percent(item) : nil,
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
                } message: { Text("What you watched stays in your account.") }
        }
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
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        if let first = group.items.first {
            DownloadRow {
                if group.items.count > 1 {
                    Button {
                        withAnimation(Motion.quick(reduced: reducesMotion)) { isOpen.toggle() }
                    } label: { face(first, group.note, opens: true) }
                        .buttonStyle(.press)
                        .accessibilityValue(isOpen ? tr("Open") : tr("Closed"))
                        .accessibilityHint("Shows its episodes")
                } else {
                    menu(first) { face(first, group.note) }
                }
            } end: {
                playButton(first.title.name) {
                    let last = core.continueWatching.first { $0.id == first.title.id }?.video
                    play(group.next(after: last) ?? first)
                }
            }
            if isOpen, group.items.count > 1 {
                ForEach(group.items) { item in
                    Rule().padding(.leading, 12)
                    DownloadRow {
                        menu(item) {
                            DownloadFace(name: item.episode?.line ?? item.title.name, notes: [episodeNote(item)]).padding(.leading, 8)
                        }
                    } end: {
                        playButton(item.fullName) { play(item) }
                    }
                }
                Rule().padding(.leading, 12)
                WordButton(tr("Remove these \(count: group.items.count) episodes"), isDangerous: true) { asksAboutAll = true }
                    .padding(.horizontal, 20)
                    .confirmationDialog(tr("Remove \(count: group.items.count) episodes of \(first.title.name)?"), isPresented: $asksAboutAll, titleVisibility: .visible) {
                        Button("Remove them", role: .destructive) { group.items.map(\.id).forEach(Downloads.shared.remove) }
                        Button("Cancel", role: .cancel) {}
                    } message: { Text(tr("They take up \(DownloadWords.size(group.bytes)). What you watched stays in your account.")) }
            }
        }
    }

    private func face(_ item: Download, _ note: String, opens: Bool = false) -> some View {
        DownloadFace(title: item.pictured, name: item.title.name, notes: [note], isOpen: opens ? isOpen : nil)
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
        Menu {
            Button { play(item) } label: { Label { Text("Play") } icon: { Image("icon-play") } }
            Button("Remove download", role: .destructive) { ask(item) }
        } label: { label() }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.press)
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
                    .overlay(alignment: .bottom) { if let part { ProgressLine(part: part, margin: 7) } }
            }
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(name).lettering(16, .semibold).foregroundStyle(theme.text)
                    if let isOpen { IconView(isOpen ? .up : .down, size: 16).foregroundStyle(theme.muted) }
                }
                ForEach(Array(notes.enumerated()), id: \.offset) { place, note in
                    Text(note).lettering(14).foregroundStyle(theme.muted).rolls(place == notes.count - 1 ? number : nil)
                }
            }
            .monospacedDigit()
            .multilineTextAlignment(.leading)
        }
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

private struct NoDownloads: View {
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures

    var body: some View {
        if Downloads.shared.items.isEmpty, !DownloadGetter.shared.isBusy {
            Notice(icon: .drop, title: tr("Nothing downloaded yet"),
                   text: tr("Choose Download on a film’s page, or the arrow beside a season. It then plays without a connection."),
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
                    Toggle("Only on Wi-Fi", isOn: $downloads.onlyWiFi).toggleStyle(SwitchLook())
                    Rule()
                    Toggle(isOn: $downloads.keepsAhead) {
                        LineWords(name: tr("Keep the next episodes ready"), note: tr("While you watch a downloaded episode, the next two come by themselves. Watched ones go."))
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    SpareLine(spare: $downloads.spare)
                }
            }
            Remark(AwayWork.isPossible ? tr("Downloads from a link carry on while PPlay is closed. Torrents carry on after you leave it too, as long as you don’t close it.")
                   : tr("Downloads from a link carry on while PPlay is closed. Torrents only carry on while it is open."))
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
