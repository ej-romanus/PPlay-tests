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
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceTransparency) private var isSolid
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let corner = layout.isBig ? theme.panelCorner : min(28, theme.panelCorner * 1.4)
        let white = theme.onPanel
        let shape = UnevenRoundedRectangle(topLeadingRadius: corner, topTrailingRadius: corner)
        lists
            .foregroundStyle(white.text)
            .padding(.horizontal, layout.isBig ? layout.size.width > 1000 ? 90 : layout.side : layout.side + 4)
            .padding(.top, layout.isBig ? 32 : 18)
            .frame(width: layout.size.width, height: layout.tracksHeight)
            // Beside its buttons, it doesn't close.
            .background { shape.fill(.black.opacity(isSolid ? 0.92 : Self.shade)).onTapGesture {} }
            .overlay(alignment: .topTrailing) {
                IconButton(tr("Close"), .close, size: 26, action: close)
                    .foregroundStyle(white.text)
                    .padding(.top, layout.isBig ? 18 : 8)
                    .padding(.trailing, layout.isBig ? 24 : max(8, layout.side - 14))
            }
            .showsBadgeNames()
            .frame(maxHeight: .infinity, alignment: .bottom)
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Audio and subtitles")
            .environment(\.theme, white)
    }

    /// So that the film can be seen through it. With less, white words can't be read over a white picture.
    static let shade = 0.55

    /// From the last line to the edge.
    private var below: Double { max(16, layout.safe.bottom + 4) }

    @ViewBuilder private var lists: some View {
        if layout.isCompact || typeSize.isAccessibilitySize {
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    if !model.audio.isEmpty { VStack(alignment: .leading, spacing: 0) { PanelHead(tr("Audio")); sounds } }
                    VStack(alignment: .leading, spacing: 0) { PanelHead(tr("Subtitles")); subtitles }
                    VStack(alignment: .leading, spacing: 0) { PanelHead(tr("Adjust")); settings }
                }
                .padding(.bottom, below)
            }
            .scrollBounceBehavior(.basedOnSize)
        } else {
            HStack(alignment: .top, spacing: layout.isBig ? 44 : 26) {
                if !model.audio.isEmpty { column(tr("Audio")) { sounds } }
                column(tr("Subtitles")) { subtitles }
                column(tr("Adjust")) { settings }
            }
        }
    }

    /// Each scrolls by itself, because one list is often much longer than the others.
    private func column(_ name: String, @ViewBuilder _ lines: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            PanelHead(name)
            ScrollView { VStack(alignment: .leading, spacing: 0) { lines() }.padding(.bottom, below) }
                .scrollBounceBehavior(.basedOnSize)
                .scrollIndicatorsFlash(onAppear: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    // MARK: What is in them

    private var sounds: some View {
        ForEach(model.audio) { track in
            TrackLine(text: track.name, badge: track.sound.badge, note: track.sound.isSeparate ? tr("separate file") : "", isOn: track.selected) { model.selectAudio(track.id); touch() }
        }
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
        // Add-ons can find hundreds, so theirs have a panel of their own.
        ForEach(model.subtitles.filter { $0.label.addon == nil || $0.selected }) { track in
            TrackLine(text: track.name, isOn: track.selected) { select(track.id) }
        }
    }

    private var findNote: String {
        guard let found, found.isSeeking || !found.subtitles.isEmpty else { return "" }
        return found.subtitles.isEmpty ? tr("Looking") : tr("\(count: found.subtitles.count) found")
    }

    @ViewBuilder private var settings: some View {
        let isUpright = SubtitleArea.isUpright(shape: model.shape, in: layout.size, fills: model.choices.fills)
        StepLine(text: tr("Size"), value: model.choices.subtitleLook[isUpright].sizeWords) { step in
            var look = model.choices.subtitleLook
            look[isUpright].scale += step * 0.1
            model.setSubtitleLook(look)
            touch()
        }
        go(tr("Style and place"), model.choices.subtitleLook.style.name, .moveSubtitles)
        go(tr("Letters and colours"), model.choices.subtitleLook.own == nil ? "" : tr("Changed"), .letters)
        go(tr("Timing"), tr("\(model.choices.subtitleDelay.formatted(.number.precision(.fractionLength(1)))) s"), .timing)
        if model.subtitles.count > 1 {
            go(tr("Second language"), model.subtitles.first(where: \.isSecond).map { PlayerWords.parts(of: $0.name).name } ?? tr("None"), .secondSubtitles)
        }
        if !model.audio.isEmpty { go(tr("Sound options"), model.choices.sound.changesSound ? tr("On") : tr("Off"), .sound) }
        if model.wishes.now.kept != KeptTracks() { go(tr("Kept for this title"), "", .kept) }
        // Its number depends on the film's own, which aren't known before that.
        if model.phase != .opening {
            SettingLine(text: tr("Add a file"), action: onAddFile)
            SettingLine(text: tr("Add a link"), action: onAddLink)
        }
        if let note { Text(note).lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true).padding(.top, 8) }
    }

    private func go(_ text: String, _ value: String, _ panel: PlayerPanel) -> some View {
        SettingLine(text: text, value: value) { open = panel; touch() }
    }

    private func select(_ id: Int) {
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
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                IconView(icon ?? .check, size: 20).opacity(isOn || icon != nil ? 1 : 0)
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
        PanelShell(name: tr("Sound options"), layout: layout, tallest: 480, close: close) {
            PanelBack(tr("Sound options"), to: tr("audio and subtitles")) { open = .tracks; touch() }.asPanelTop()
            PanelParts(layout: layout, gap: 44) {
                ForEach(SoundLook.switches, id: \.name) { one in
                    PanelSwitch(text: one.name, isOn: look[keyPath: one.path]) { on in change { $0[keyPath: one.path] = on } }
                }
            } second: {
                StepLine(text: tr("Louder"), value: look.boost > 0 ? "+" + look.boost.formatted(.percent.precision(.fractionLength(0))) : tr("Off")) { step in
                    change { $0.boost(by: step * 0.1) }
                }
                StepLine(text: tr("Sound delay"), value: tr("\(look.delay.formatted(.number.precision(.fractionLength(2)))) s")) { step in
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
        return model.choices.sound.changesSound ? kept + " " + tr("Dolby Atmos and DTS:X play as ordinary surround while one of these is on.") : kept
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
