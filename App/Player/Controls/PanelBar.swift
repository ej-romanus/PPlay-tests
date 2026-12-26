import SwiftUI

/// A low panel above the lower edge, for what has to be seen in the film while it changes.
struct PanelBar<Content: View>: View {
    let name: String
    let layout: PlayerLayout
    var widest = 674.0
    /// Close above the dock, because it is high itself.
    var isLow = false
    let close: () -> Void
    @ViewBuilder let content: Content
    @Environment(\.theme) private var theme

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: theme.panelCorner)
        VStack(alignment: .leading, spacing: 8) { content }
            .foregroundStyle(theme.text)
            .padding(EdgeInsets(top: 12, leading: 16, bottom: 12, trailing: 12))
            .background(theme.sheet, in: shape)
            .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
            .contentShape(shape)
            .onTapGesture {}
            .accessibilityElement(children: .contain)
            .accessibilityLabel(name)
            .frame(maxWidth: widest)
            .padding(.horizontal, layout.side)
            .padding(.bottom, isLow && layout.isBig ? layout.dockTop + 14 : layout.barGap)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }
}

/// The name of a bar, and Done.
struct BarHead: View {
    let name: String
    let close: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            Text(name).lettering(18, .bold).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            BarDone(close: close)
        }
    }
}

struct BarDone: View {
    let close: () -> Void

    var body: some View { Button("Done", action: close).buttonStyle(.theme(.main, height: 40, padding: 18)) }
}

/// A switch in a panel, without the room that a card leaves around its lines.
struct PanelSwitch: View {
    let text: String
    let isOn: Bool
    let set: (Bool) -> Void

    var body: some View {
        Toggle(text, isOn: Binding(get: { isOn }, set: set)).toggleStyle(SwitchLook(inset: 0, height: 44))
    }
}

/// Shows the film as it was made for as long as a finger holds it.
struct CompareButton: View {
    let model: PlayerModel
    let touch: () -> Void
    @State private var isHeld = false
    @Environment(\.theme) private var theme

    var body: some View {
        Text(isHeld ? "As it was made" : "Hold to compare").lettering(15, .bold).lineLimit(1)
            .foregroundStyle(isHeld ? theme.onAccent : theme.text)
            .padding(.horizontal, 16)
            .frame(minHeight: 40)
            .background(isHeld ? theme.accent : theme.surface, in: .rect(cornerRadius: min(theme.corner, 20)))
            .contentShape(Rectangle())
            .onLongPressGesture(minimumDuration: 3600, maximumDistance: 200) {} onPressingChanged: { show($0) }
            .onDisappear { if isHeld { show(false) } }
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { show(!isHeld) }
    }

    private func show(_ on: Bool) {
        isHeld = on
        model.showOriginal(on)
        touch()
    }
}
