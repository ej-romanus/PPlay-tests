import SwiftUI

struct SoundPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let note: String?
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        PanelShell(name: "Sound", layout: layout, note: note, tallest: 580, close: close) {
            PanelParts(layout: layout, gap: 44) {
                TrackTabs(model: model, open: $open, touch: touch)
                ForEach(model.audio) { track in
                    PickLine(text: track.name, note: track.sound.words, isOn: track.selected) { model.selectAudio(track.id); touch() }
                }
            } second: {
                let look = model.choices.sound
                PanelHead("Adjust").frame(minHeight: TrackTabs.height).padding(.bottom, 8)
                ForEach(SoundLook.switches, id: \.name) { one in
                    PanelSwitch(text: one.name, isOn: look[keyPath: one.path]) { on in change { $0[keyPath: one.path] = on } }
                }
                StepLine(text: "Louder", value: look.boost > 0 ? "+" + look.boost.formatted(.percent.precision(.fractionLength(0))) : "Off") { step in
                    change { $0.boost(by: step * 0.1) }
                }
                StepLine(text: "Sound delay", value: "\(look.delay.formatted(.number.precision(.fractionLength(2)))) s") { step in
                    change { $0.delay(by: step * 0.05) }
                }
                PanelSwitch(text: "Natural voices at other speeds", isOn: model.choices.keepsVoices) { on in model.setKeepsVoices(on); touch() }
                Text(words).lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true).padding(.top, 6)
            }
        }
    }

    private var words: String {
        let kept = "Every film sounds like this on \(place)."
        if !model.usesApple { return "\(kept) mpv plays Dolby Atmos and DTS:X as ordinary surround." }
        return model.choices.sound.changesSound ? "\(kept) Dolby Atmos and DTS:X play as ordinary surround while one of these is on." : kept
    }

    private var place: String {
        switch model.soundOutput {
        case .speakers: "these speakers"
        case .bluetooth: "Bluetooth"
        case .wired: "wired headphones"
        case .screen: "a TV or AirPlay"
        }
    }

    private func change(_ change: (inout SoundLook) -> Void) {
        var look = model.choices.sound
        change(&look)
        model.setSound(look)
        touch()
    }
}

struct SubtitlesPanel: View {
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

    var body: some View {
        PanelShell(name: "Subtitles", layout: layout, note: note, tallest: 480, close: close) {
            PanelParts(layout: layout, gap: 44) {
                TrackTabs(model: model, open: $open, touch: touch)
                PickLine(text: "Off", isOn: !model.subtitles.contains(where: \.selected)) { select(0) }
                // Add-ons can find hundreds, so theirs have a panel of their own.
                ForEach(model.subtitles.filter { $0.label.addon == nil || $0.selected }) { track in
                    PickLine(text: track.name, isOn: track.selected) { select(track.id) }
                }
                if let found {
                    ActLine(text: "Find more", icon: .search, value: found.isSeeking && found.subtitles.isEmpty ? "Looking" : "\(found.subtitles.count)") {
                        open = .findSubtitles
                        touch()
                    }
                }
            } second: {
                PanelHead("Adjust").frame(minHeight: TrackTabs.height).padding(.bottom, 8)
                let isUpright = SubtitleArea.isUpright(shape: model.shape, in: layout.size, fills: model.choices.fills)
                StepLine(text: "Size", value: model.choices.subtitleLook[isUpright].sizeWords) { step in
                    var look = model.choices.subtitleLook
                    look[isUpright].scale += step * 0.1
                    model.setSubtitleLook(look)
                    touch()
                }
                go("Style and place", .subs, model.choices.subtitleLook.style.name, .moveSubtitles)
                go("Letters and colours", .palette, model.choices.subtitleLook.own == nil ? "" : "Changed", .letters)
                go("Timing", .clock, "\(model.choices.subtitleDelay.formatted(.number.precision(.fractionLength(1)))) s", .timing)
                if model.subtitles.count > 1 {
                    go("Second language", .globe, model.subtitles.first(where: \.isSecond).map { PlayerWords.parts(of: $0.name).name } ?? "None", .secondSubtitles)
                }
                if model.wishes.now.kept != KeptTracks() { go("Kept for this title", .saved, "", .kept) }
                // Its number depends on the film's own, which aren't known before that.
                if model.phase != .opening {
                    ActLine(text: "Add a file", icon: .plus, action: onAddFile)
                    ActLine(text: "Add a link", icon: .link, action: onAddLink)
                }
            }
        }
    }

    private func go(_ text: String, _ icon: Icon, _ value: String, _ panel: PlayerPanel) -> some View {
        ActLine(text: text, icon: icon, value: value) { open = panel; touch() }
    }

    private func select(_ id: Int) {
        model.selectSubtitles(id)
        touch()
    }
}

/// The heads of the two panels beside each other. On an iPhone they cover the dock, so this is the way from one to the other.
struct TrackTabs: View {
    static let height = 34.0

    let model: PlayerModel
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 22) {
            // A film without sound has nothing to choose there.
            if !model.audio.isEmpty { tab("Sound", .sound) }
            tab("Subtitles", .subtitles)
        }
        .padding(.bottom, 8)
    }

    private func tab(_ text: String, _ panel: PlayerPanel) -> some View {
        let isOn = open == panel
        return Button {
            open = panel
            touch()
        } label: {
            Text(text).lettering(18, .bold).lineLimit(1)
                .foregroundStyle(isOn ? theme.text : theme.muted)
                .frame(minHeight: Self.height)
                .overlay(alignment: .bottom) {
                    if isOn { RoundedRectangle(cornerRadius: min(theme.corner, 1.5)).fill(theme.accent).frame(height: 3) }
                }
                // Room for a finger, without moving the lines below.
                .contentShape(Rectangle().inset(by: -6))
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(isOn ? [.isHeader, .isSelected] : [])
    }
}
