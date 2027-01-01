import SwiftUI

/// Picture by picture, keeping one of them, and playing a part or all of the film again and again.
struct MomentBar: View {
    let model: PlayerModel
    let fingers: Fingers
    let companion: Companion
    @Binding var dragging: Bool
    let layout: PlayerLayout
    let onPicture: (URL) -> Void
    let touch: () -> Void
    let close: () -> Void
    @State private var isSaving = false
    @AppStorage(PictureFormat.key) private var kept = PictureFormat.png.rawValue
    @Environment(\.theme) private var theme

    var body: some View {
        PanelBar(name: tr("Repeat and frames"), layout: layout, isLow: true, close: close) {
            // On an iPhone this lies over the dock, and to repeat a part its two ends have to be found.
            if layout.panel == .wide {
                // With its name in a row of its own it would also lie over the big buttons, and nothing could start the film.
                HStack(spacing: 14) {
                    timeline
                    BarClose(close: close)
                }
            } else {
                BarHead(name: tr("Repeat and frames"), close: close)
                if layout.panel == .sheet { timeline }
            }
            let parts = layout.isCompact ? AnyLayout(VStackLayout(spacing: 8)) : AnyLayout(HStackLayout(spacing: 8))
            parts {
                HStack(spacing: 8) {
                    button(tr("Previous frame"), .back) { model.step(-1) }.buttonRepeatBehavior(.enabled)
                    button(tr("Next frame"), .right) { model.step(1) }.buttonRepeatBehavior(.enabled)
                }
                HStack(spacing: 8) {
                    button(isSaving ? tr("Saving") : tr("Save this frame"), .camera, action: save).disabled(isSaving)
                    formats
                }
            }
            HStack(spacing: 8) {
                choice(tr("Repeat all"), isOn: model.repeats) { model.setRepeats(!model.repeats) }
                choice(loop, isOn: fingers.loop != nil) { fingers.press(.loop) }
            }
            Text(words).lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var timeline: some View {
        FilmTimeline(model: model, previews: companion.previews, skipper: companion.skipper, layout: layout, fingers: fingers, teaches: false, dragging: $dragging, touch: touch)
    }

    private var formats: some View {
        Menu {
            // A picker has no room for the second line.
            ForEach(PictureFormat.all) { format in
                Toggle(isOn: Binding { PictureFormat.chosen == format } set: { _ in PictureFormat.chosen = format; touch() }) {
                    Text(format.name)
                    Text(format.note(ofHDR: model.isHDR))
                }
            }
        } label: {
            HStack(spacing: 5) {
                Text((PictureFormat(rawValue: kept) ?? .png).name)
                IconView(.down, size: 14)
            }
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.theme(.quiet, height: 46, padding: 14))
        .fixedSize()
        .accessibilityLabel(tr("File format"))
        .accessibilityValue(PictureFormat.chosen.name)
    }

    private var loop: String {
        switch fingers.loop {
        case nil: tr("Repeat from here")
        case .from: tr("End the part here")
        case .between: tr("Stop repeating")
        }
    }

    private var words: String {
        switch fingers.loop {
        case nil: tr("To repeat a part, go to its start, and then to its end.")
        case .from(let start): tr("The part starts at \(Clock.text(start)). Go to where it ends.")
        case .between(let start, let end): tr("Repeats from \(Clock.text(start)) to \(Clock.text(end)).")
        }
    }

    private func save() {
        isSaving = true
        touch()
        // The one that is on the screen now, and not one that comes while it is made.
        if !model.paused { model.pause() }
        model.takePicture { url in
            isSaving = false
            if let url { onPicture(url) } else { fingers.say(tr("This frame couldn’t be saved")) }
        }
    }

    private func button(_ text: String, _ icon: Icon, action: @escaping () -> Void) -> some View {
        Button { action(); touch() } label: { Caption(text, icon, size: 19) }
            .buttonStyle(.theme(.quiet, height: 46, fills: true, padding: 10))
    }

    private func choice(_ text: String, isOn: Bool, action: @escaping () -> Void) -> some View {
        Button { action(); touch() } label: { HStack(spacing: 5) { ChosenTick(isOn: isOn); Text(text) } }
            .buttonStyle(.theme(isOn ? .main : .quiet, height: 46, fills: true, padding: 10))
            .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}
