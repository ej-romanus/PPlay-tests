import SwiftUI

/// What is heard, what is read, and what can be changed about both, beside each other in one sheet from below. The film goes
/// on behind it, so its words are white in every theme.
struct TracksPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let note: String?
    /// What add-ons found. `nil` for a film that they aren't asked about.
    let found: FoundSubtitles?
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let onAddFile: () -> Void
    let onAddLink: () -> Void
    let close: () -> Void
    /// Stay as they are while the panel is open, so that no line moves away under a finger.
    @State private var soundOrder: [Int] = []
    @State private var subtitleOrder: [Int] = []
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceTransparency) private var isSolid
    @Environment(\.dynamicTypeSize) private var typeSize
    /// Then a list stays where it is.
    @State private var hasPicked = false
    /// The list that shows where there is only room for one.
    @State private var part = Part.subtitles

    private enum Part: CaseIterable {
        case sounds, subtitles, settings

        var name: String {
            switch self {
            case .sounds: tr("Audio")
            case .subtitles: tr("Subtitles")
            case .settings: tr("Adjust")
            }
        }
    }

    private var white: Theme { theme.onPanel }

    var body: some View {
        PulledSheet(width: layout.size.width, close: close) { sheet }
            .frame(maxHeight: .infinity, alignment: .bottom)
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Audio and subtitles")
            .environment(\.theme, white)
    }

    private var sheet: some View {
        let corner = layout.isBig ? theme.panelCorner : min(28, theme.panelCorner * 1.4)
        let shape = UnevenRoundedRectangle(topLeadingRadius: corner, topTrailingRadius: corner)
        return lists
            .foregroundStyle(white.text)
            .padding(.horizontal, layout.isBig ? layout.size.width > 1000 ? 90 : layout.side : layout.side + 4)
            .padding(.top, layout.isBig ? 32 : 26)
            .frame(width: layout.size.width, height: layout.tracksHeight)
            // Beside its buttons, it doesn't close.
            .background { shape.fill(.black.opacity(isSolid ? 0.92 : Self.shade)).onTapGesture {} }
            .overlay(alignment: .topTrailing) {
                IconButton(tr("Close"), .close, size: 26, action: close)
                    .foregroundStyle(white.text)
                    .padding(.top, layout.isBig ? 18 : 16)
                    .padding(.trailing, layout.isBig ? 24 : max(8, layout.side - 14))
            }
            .showsBadgeNames()
            .onChange(of: model.audio.map(\.id), initial: true) { soundOrder = model.orderOfSounds }
            // Without those of add-ons, which are only listed while they are chosen.
            .onChange(of: model.subtitles.filter { $0.label.addon == nil }.map(\.id), initial: true) { subtitleOrder = model.orderOfSubtitles() }
    }

    /// So that the film can still be seen through it. With less, small grey words can't be read over a white picture.
    static let shade = 0.72

    /// From the last line to the edge.
    private var below: Double { max(16, layout.safe.bottom + 4) }

    @ViewBuilder private var lists: some View {
        if layout.isCompact, !typeSize.isAccessibilitySize, model.audio.count + ownSubtitles.count > 8 {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 20) { ForEach(Part.allCases.filter { $0 != .sounds || !model.audio.isEmpty }, id: \.self) { name(of: $0) } }
                    // Beside the way out.
                    .padding(.trailing, 40)
                    .padding(.top, -11)
                switch part {
                case .sounds: list(model.audio.count, chosen: chosenSound) { sounds; soundOptions }
                case .subtitles: list(ownSubtitles.count, chosen: chosenSubtitles) { subtitles }
                case .settings: list { settings }
                }
            }
        } else if layout.isCompact || typeSize.isAccessibilitySize {
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    if !model.audio.isEmpty { VStack(alignment: .leading, spacing: 0) { PanelHead(tr("Audio")); sounds; soundOptions } }
                    VStack(alignment: .leading, spacing: 0) { PanelHead(tr("Subtitles")); subtitles }
                    VStack(alignment: .leading, spacing: 0) { PanelHead(tr("Adjust")); settings }
                }
                .padding(.bottom, below)
            }
            .scrollBounceBehavior(.basedOnSize)
        } else {
            HStack(alignment: .top, spacing: layout.isBig ? 44 : 26) {
                if !model.audio.isEmpty { soundColumn }
                column(tr("Subtitles")) { list(ownSubtitles.count, chosen: chosenSubtitles) { subtitles } }
                column(tr("Adjust")) { list { settings } }
            }
        }
    }

    /// Each scrolls by itself, because one list is often much longer than the others.
    private func column(_ name: String, @ViewBuilder _ list: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            PanelHead(name)
            list()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// Opens at the line that is chosen, or it would look as if none were.
    /// - Parameter endsAbove: how much room there is after its last line, if it isn't the edge's.
    private func list(_ count: Int = 0, chosen: String? = nil, endsAbove: Double? = nil, @ViewBuilder _ lines: () -> some View) -> some View {
        let lines = lines()
        return ScrollViewReader { list in
            ScrollView { VStack(alignment: .leading, spacing: 0) { lines }.padding(.bottom, endsAbove ?? below) }
                .scrollBounceBehavior(.basedOnSize)
                .scrollIndicatorsFlash(onAppear: true)
                .task(id: count) {
                    await Task.yield()
                    if count > 6, !hasPicked, let chosen { list.scrollTo(chosen, anchor: .center) }
                }
        }
    }

    private func name(of part: Part) -> some View {
        Button { self.part = part; touch() } label: {
            Text(part.name).lettering(18, .bold).lineLimit(1).minimumScaleFactor(0.8)
                .foregroundStyle(part == self.part ? white.text : white.muted)
                .frame(minHeight: 44)
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(part == self.part ? .isSelected : [])
    }

    /// What can be changed about the sound stands below its tracks, and stays there when a dozen dubs have to scroll.
    private var soundColumn: some View {
        VStack(alignment: .leading, spacing: 6) {
            PanelHead(tr("Audio"))
            ViewThatFits(in: .vertical) {
                AnyView(VStack(alignment: .leading, spacing: 0) { sounds; soundOptions }.padding(.bottom, below))
                AnyView(VStack(alignment: .leading, spacing: 0) {
                    list(model.audio.count, chosen: chosenSound, endsAbove: 0) { sounds }
                    soundOptions.padding(.bottom, below)
                })
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    // MARK: What is in them

    private var sounds: some View {
        let told = ToldTrack.all(model.audio)
        return ForEach(TrackOrder.sorted(model.audio, by: soundOrder)) { track in
            let note = [told[track.id]?.note ?? "", track.sound.isSeparate ? tr("separate file") : ""].filter { !$0.isEmpty }.joined(separator: " · ")
            TrackLine(text: told[track.id]?.name ?? track.name, badge: track.sound.badge, note: note, isOn: track.selected) {
                hasPicked = true
                model.selectAudio(track.id)
                touch()
            }
            .id("sound \(track.id)")
        }
    }

    private var soundOptions: some View {
        TrackLine(text: tr("Audio options"), note: soundNote, isOn: false, isTrack: false, icon: .sound) { open = .sound; touch() }
    }

    /// What is on, if anything is.
    private var soundNote: String {
        let sound = model.choices.sound, on = SoundLook.switches.filter { sound[keyPath: $0.path] }
        if on.count == 1, sound.delay == 0, sound.boost == 0 { return on[0].name }
        return sound.changesSound ? tr("On") : ""
    }

    @ViewBuilder private var subtitles: some View {
        TrackLine(text: tr("Off"), isOn: !model.subtitles.contains(where: \.selected)) { select(0) }
        // Before the film's own, because at the end of a long list nobody finds it. Its number depends on those, which aren't known before that.
        if model.phase != .opening {
            TrackLine(text: tr("Find on the internet"), note: findNote, isOn: false, isTrack: false, icon: .globe) {
                open = .findSubtitles
                touch()
            }
        }
        let listed = ownSubtitles, told = ToldTrack.all(listed)
        ForEach(TrackOrder.sorted(listed, by: subtitleOrder)) { track in
            TrackLine(text: told[track.id]?.name ?? track.name, note: told[track.id]?.note ?? "", isOn: track.selected, isLoading: track.isLoading) { select(track.id) }
                .id("text \(track.id)")
        }
    }

    /// Add-ons can find hundreds, so theirs have a panel of their own.
    private var ownSubtitles: [PlayerTrack] { model.listedSubtitles }
    private var chosenSound: String? { model.audio.first(where: \.selected).map { "sound \($0.id)" } }
    private var chosenSubtitles: String? { model.subtitles.first(where: \.selected).map { "text \($0.id)" } }

    private var findNote: String {
        guard let found, found.isSeeking || !found.subtitles.isEmpty else { return "" }
        return found.subtitles.isEmpty ? tr("Looking") : tr("\(count: found.subtitles.count) found")
    }

    @ViewBuilder private var settings: some View {
        let isUpright = SubtitleArea.isUpright(shape: model.shape, in: layout.size, fills: model.choices.fills), shown = model.subtitles.first(where: \.selected)
        if !layout.tracksLeaveSubtitles, let shown, model.choices.subtitleLook.shapes(shown.kind) { AnyView(sample(shown.kind, isUpright: isUpright)) }
        StepLine(text: tr("Size"), value: model.choices.subtitleLook[isUpright].sizeWords) { step in
            var look = model.choices.subtitleLook
            look[isUpright].grow(step)
            model.setSubtitleLook(look)
            touch()
        }
        go(tr("Style and place"), model.choices.subtitleLook.style.name, .moveSubtitles)
        go(tr("Letters and colours"), model.choices.subtitleLook.own == nil ? "" : tr("Changed"), .letters)
        if shown != nil { AnyView(whileShown) }
        if model.wishes.now.kept != KeptTracks() { go(tr("Kept for this title"), "", .kept) }
        // Its number depends on the film's own, which aren't known before that.
        if model.phase != .opening {
            SettingLine(text: tr("Add a file"), action: onAddFile)
            SettingLine(text: tr("Add a link"), action: onAddLink)
        }
        if let note { Text(note).lettering(14).foregroundStyle(white.muted).fixedSize(horizontal: false, vertical: true).padding(.top, 8) }
    }

    /// The film's own lines are behind the panel here, so another shows what a step does. It keeps its height, or the button would move away
    /// under the finger that holds it.
    private func sample(_ kind: SubtitleKind, isUpright: Bool) -> some View {
        let look = model.choices.subtitleLook
        let drawn = SubtitleArea.drawn(look, shape: model.shape, in: layout.size, fills: model.choices.fills, kind: kind, isApple: model.usesApple)
        return SubtitleSample(text: tr("That’s not an echo."), look: look, picture: SubtitleArea.picture(shape: model.shape, in: layout.size, fills: model.choices.fills),
                              scale: drawn[isUpright].scale)
            .lineLimit(1).fixedSize()
            .frame(maxWidth: .infinity).frame(height: 72)
            .background(Color(hex: "4A5560"))
            .clipShape(.rect(cornerRadius: theme.smallCorner))
            .padding(.vertical, 6)
            .accessibilityHidden(true)
    }

    @ViewBuilder private var whileShown: some View {
        go(tr("Timing"), tr("\(model.choices.subtitleDelay.formatted(.number.precision(.fractionLength(1)))) s"), .timing)
        if model.subtitles.count > 1 {
            go(tr("Second language"), model.subtitles.first(where: \.isSecond).map { PlayerWords.parts(of: $0.name).name } ?? tr("None"), .secondSubtitles)
        }
    }

    private func go(_ text: String, _ value: String, _ panel: PlayerPanel) -> some View {
        SettingLine(text: text, value: value) { open = panel; touch() }
    }

    private func select(_ id: Int) {
        hasPicked = true
        model.selectSubtitles(id)
        touch()
    }
}

/// A track, with a tick before the one that is on.
private struct TrackLine: View {
    let text: String
    /// What its sound is made of.
    var badge: FormatBadge?
    var note = ""
    let isOn: Bool
    /// Or else it leads to more of them.
    var isTrack = true
    /// In the place of the tick.
    var icon: Icon?
    var isLoading = false
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                if let icon { IconView(icon, size: 20) } else { LineTick(size: 20, isLoading: isLoading).opacity(isOn ? 1 : 0) }
                VStack(alignment: .leading, spacing: 1) {
                    Text(text).lettering(16, isOn ? .bold : .medium).foregroundStyle(isOn || !isTrack ? theme.text : theme.muted)
                    if badge != nil || !note.isEmpty {
                        Wrap(gap: 8) {
                            if let badge { FormatBadgeView(badge, size: 13) }
                            if !note.isEmpty { Text(note).lettering(13) }
                        }
                        .foregroundStyle(theme.muted)
                    }
                }
                .multilineTextAlignment(.leading)
            }
            .padding(.vertical, 5)
            .frame(maxWidth: .infinity, minHeight: 46, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityLabel([text, badge?.words ?? "", note].filter { !$0.isEmpty }.joined(separator: ", "))
        .accessibilityValue(isLoading ? tr("Loading") : "")
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// Something to change, and how it is now.
private struct SettingLine: View {
    let text: String
    var value = ""
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Text(text).lettering(16, .medium).multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                if !value.isEmpty { Text(value).lettering(15, .medium).foregroundStyle(theme.muted).lineLimit(1) }
            }
            .padding(.vertical, 5)
            .frame(minHeight: 46)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityLabel(text)
        .accessibilityValue(value)
    }
}

/// How every film sounds here.
struct SoundPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let look = model.choices.sound
        PanelShell(name: tr("Audio options"), layout: layout, tallest: 560, close: close) {
            PanelBack(tr("Audio options"), to: tr("audio and subtitles")) { open = .tracks; touch() }.asPanelTop()
            PanelParts(layout: layout, gap: 44) {
                ForEach(SoundLook.switches, id: \.name) { one in
                    PanelSwitch(text: one.name, note: one.note, isOn: look[keyPath: one.path]) { on in change { $0[keyPath: one.path] = on } }
                }
            } second: {
                StepLine(text: tr("Louder"), value: look.boost > 0 ? "+" + look.boost.formatted(.percent.precision(.fractionLength(0))) : tr("Off")) { step in
                    change { $0.boost(by: step * 0.1) }
                }
                StepLine(text: tr("Audio delay"), value: tr("\(look.delay.formatted(.number.precision(.fractionLength(2)))) s")) { step in
                    change { $0.delay(by: step * 0.05) }
                }
                PanelSwitch(text: tr("Natural voices at other speeds"), isOn: model.choices.keepsVoices) { on in model.setKeepsVoices(on); touch() }
                Text(words).lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true).padding(.top, 6)
            }
        }
    }

    private var words: String {
        let kept = tr("Every film sounds like this on \(place).")
        if !model.usesApple { return kept + " " + tr("mpv plays Dolby Atmos and DTS:X as ordinary surround.") }
        if model.choices.sound.changesSound { return kept + " " + tr("Dolby Atmos and DTS:X play as ordinary surround while one of these is on.") }
        // Before they turn one on, and only for a film that has something to lose.
        guard let sound = model.audio.first(where: \.selected)?.sound, sound.hasHeight else { return kept }
        return kept + " " + tr("\(sound.height) plays as ordinary surround while one of these is on.")
    }

    private var place: String {
        switch model.soundOutput {
        case .speakers: tr("these speakers")
        case .bluetooth: tr("Bluetooth")
        case .wired: tr("wired headphones")
        case .screen: tr("a TV or AirPlay")
        }
    }

    private func change(_ change: (inout SoundLook) -> Void) {
        var look = model.choices.sound
        change(&look)
        model.setSound(look)
        touch()
    }
}
