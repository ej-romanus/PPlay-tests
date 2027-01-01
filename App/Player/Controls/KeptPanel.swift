import SwiftUI

/// What the viewer once picked for this film or series, and starts with every time. Each can be forgotten.
struct KeptPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @State private var kept = KeptTracks()
    @Environment(\.theme) private var theme

    var body: some View {
        PanelShell(name: tr("Kept for this title"), layout: layout, note: tr("What you forget starts as usual the next time."), close: close) {
            VStack(alignment: .leading, spacing: 0) {
                PanelBack(tr("Kept for this title"), to: tr("audio and subtitles")) { open = .tracks; touch() }.asPanelTop()
                if kept == KeptTracks() {
                    Text("Nothing. This title starts with your usual settings.").lettering(16).foregroundStyle(theme.muted).frame(minHeight: 44)
                }
                if let sound = kept.sound { line(tr("Sound"), Self.words(sound)) { $0.sound = nil } }
                if kept.hidesSubtitles { line(tr("Subtitles"), tr("Off")) { $0.hidesSubtitles = false } }
                if let subtitles = kept.subtitles { line(tr("Subtitles"), Self.words(subtitles)) { $0.subtitles = nil } }
                if let second = kept.second { line(tr("Second language"), Self.words(second)) { $0.second = nil } }
                if let delay = kept.delay {
                    line(tr("Subtitle timing"), Self.words(delay)) { $0.delay = nil } after: { model.setSubtitleDelay(0) }
                }
                if let picture = kept.picture {
                    line(tr("Picture"), Self.words(picture)) { $0.picture = nil } after: { model.setPicture(PictureLook()) }
                }
                if kept != KeptTracks() {
                    ActLine(text: tr("Forget all of it"), icon: .close) {
                        if kept.picture != nil { model.setPicture(PictureLook()) }
                        if kept.delay != nil { model.setSubtitleDelay(0) }
                        forget { $0 = KeptTracks() }
                    }
                }
            }
        }
        .onAppear { kept = model.wishes.now.kept }
    }

    private func line(_ name: String, _ value: String, _ change: @escaping (inout KeptTracks) -> Void, after: @escaping () -> Void = {}) -> some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 1) {
                Text(name).lettering(16, .medium)
                Text(value).lettering(14).foregroundStyle(theme.muted)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            Button("Forget") {
                after()
                forget(change)
            }
            .buttonStyle(.theme(.quiet, height: 36, padding: 14))
            .accessibilityLabel(tr("Forget \(name.inSentence)"))
        }
        .frame(minHeight: 50)
    }

    static func words(_ label: TrackLabel) -> String {
        label.language.isEmpty && label.title.isEmpty ? tr("As you picked")
            : TrackName.text(title: label.title, language: label.variant == "yue" ? "yue" : label.language, codec: "", number: 1)
    }

    static func words(_ look: PictureLook) -> String {
        let cartoon = look.upscales.map { $0 ? tr("Upscale cartoon") : tr("Cartoon not upscaled") }
        return [look.preset?.name, look.colours.arePlain ? nil : tr("Colours"), look.shape == .own ? nil : look.shape.name, look.reducesNoise ? tr("Less noise") : nil, cartoon,
                look.lift.map { $0 == .off ? tr("Not in HDR") : $0 == .release ? $0.name : tr("In HDR, \($0.name.inSentence)") }]
            .compactMap { $0 }.joined(separator: ", ")
    }

    static func words(_ delay: KeptTracks.Delay) -> String {
        let seconds = abs(delay.seconds).formatted(.number.precision(.fractionLength(1)))
        return delay.seconds < 0 ? tr("\(seconds) s earlier") : tr("\(seconds) s later")
    }

    private func forget(_ change: (inout KeptTracks) -> Void) {
        model.wishes.forget(change)
        kept = model.wishes.now.kept
        touch()
    }
}
