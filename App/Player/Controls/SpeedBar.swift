import SwiftUI

/// Speed is one tap from the film: a single row above the dock, and the film stays in view.
struct SpeedBar: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let touch: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityDifferentiateWithoutColor) private var needsShapes

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: theme.panelCorner)
        HStack(spacing: 4) { ForEach(PlayerModel.speeds, id: \.self) { button($0) } }
            .padding(6)
            .background(theme.sheet, in: shape)
            .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
            .contentShape(shape)
            .onTapGesture {}
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Speed")
            .padding(.horizontal, layout.side)
            .padding(.bottom, layout.dockTop + layout.speedGap)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private func button(_ speed: Double) -> some View {
        let isOn = model.choices.speed == speed, shape = RoundedRectangle(cornerRadius: min(theme.corner, 23))
        return Button {
            model.setSpeed(speed)
            touch()
        } label: {
            Text(PlayerWords.speed(speed)).underline(isOn && needsShapes).lettering(15, .bold).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
                .foregroundStyle(isOn ? theme.onAccent : theme.text)
                .frame(minWidth: layout.hasWords ? 64 : 36, maxWidth: layout.hasWords ? 64 : .infinity, minHeight: 46)
                .background {
                    if isOn {
                        shape.fill(theme.accent)
                        if let edge = theme.edge { shape.strokeBorder(edge, lineWidth: 2) }
                    }
                }
        }
        .buttonStyle(.press)
        .accessibilityLabel(tr("\(speed.formatted()) times"))
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}
