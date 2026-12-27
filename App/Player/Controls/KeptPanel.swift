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
        PanelShell(name: "Kept for this title", layout: layout, note: "What you forget starts as usual the next time.", close: close) {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 4) {
                    IconButton("Back to audio and subtitles", .back) { open = .tracks; touch() }.padding(.leading, -11)
                    PanelHead("Kept for this title")
                }
                if kept == KeptTracks() {
                    Text("Nothing. This title starts with your usual settings.").lettering(16).foregroundStyle(theme.muted).frame(minHeight: 44)
                }
                if let sound = kept.sound { line("Sound", Self.words(sound)) { $0.sound = nil } }
                if kept.hidesSubtitles { line("Subtitles", "Off") { $0.hidesSubtitles = false } }
                if let subtitles = kept.subtitles { line("Subtitles", Self.words(subtitles)) { $0.subtitles = nil } }
                if let second = kept.second { line("Second language", Self.words(second)) { $0.second = nil } }
                if let delay = kept.delay {
                    line("Subtitle timing", Self.words(delay)) { $0.delay = nil } after: { model.setSubtitleDelay(0) }
                }
                if let picture = kept.picture {
                    line("Picture", Self.words(picture)) { $0.picture = nil } after: { model.setPicture(PictureLook()) }
                }
                if kept != KeptTracks() {
                    ActLine(text: "Forget all of it", icon: .close) {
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
            .accessibilityLabel("Forget \(name.lowercased())")
        }
        .frame(minHeight: 50)
    }

    static func words(_ label: TrackLabel) -> String {
        label.language.isEmpty && label.title.isEmpty ? "As you picked" : TrackName.text(title: label.title, language: label.language, codec: "", number: 1)
    }

    static func words(_ look: PictureLook) -> String {
        [look.preset?.name, look.colours.arePlain ? nil : "Colours", look.shape == .own ? nil : look.shape.name, look.reducesNoise ? "Less noise" : nil,
         look.lift.map { $0 == .off ? "Not in HDR" : $0 == .release ? "Like HDR releases" : "In HDR, \($0.name.lowercased())" }]
            .compactMap { $0 }.joined(separator: ", ")
    }

    static func words(_ delay: KeptTracks.Delay) -> String {
        let seconds = abs(delay.seconds).formatted(.number.precision(.fractionLength(1)))
        return "\(seconds) s \(delay.seconds < 0 ? "earlier" : "later")"
    }

    private func forget(_ change: (inout KeptTracks) -> Void) {
        model.wishes.forget(change)
        kept = model.wishes.now.kept
        touch()
    }
}
