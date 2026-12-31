import SwiftUI

/// When the film stops by itself.
struct SleepBar: View {
    let timer: SleepTimer
    let isEpisode: Bool
    let layout: PlayerLayout
    let close: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: theme.panelCorner)
        VStack(alignment: .leading, spacing: 12) {
            Text("Stop playing after").lettering(18, .bold).accessibilityAddTraits(.isHeader)
            choices
            Text("The sound fades out, playback stops, and your place is saved.").lettering(14).foregroundStyle(theme.muted)
                .fixedSize(horizontal: false, vertical: true)
        }
        .foregroundStyle(theme.text)
        .padding(EdgeInsets(top: 16, leading: 16, bottom: 14, trailing: 16))
        .background(theme.sheet, in: shape)
        .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
        .contentShape(shape)
        .onTapGesture {}
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Sleep timer")
        .frame(maxWidth: 674)
        .padding(.horizontal, layout.side)
        .padding(.bottom, layout.isBig ? layout.dockTop + 78 : layout.isCompact ? max(40, layout.safe.bottom + 6) : 34)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    @ViewBuilder private var choices: some View {
        if layout.isCompact {
            LazyVGrid(columns: Array(repeating: GridItem(spacing: 6), count: 3), spacing: 6) {
                ForEach(SleepTimer.choices, id: \.self) { button($0) }
            }
            button(nil)
        } else {
            HStack(spacing: 6) {
                ForEach(SleepTimer.choices, id: \.self) { button($0).fixedSize(horizontal: $0 == .atEnd, vertical: false) }
                button(nil)
            }
        }
    }

    private func button(_ choice: SleepTimer.Choice?) -> some View {
        let isOn = timer.choice == choice, shape = RoundedRectangle(cornerRadius: min(theme.corner, 24))
        return Button {
            timer.set(choice)
            close()
        } label: {
            HStack(spacing: 4) {
                ChosenTick(isOn: isOn, size: 13)
                Text(name(choice)).lettering(15, .bold).lineLimit(1).minimumScaleFactor(0.7)
            }
                .foregroundStyle(isOn ? theme.onAccent : theme.text)
                .padding(.horizontal, 8)
                .frame(maxWidth: .infinity, minHeight: 48)
                .background {
                    shape.fill(isOn ? theme.accent : theme.surface)
                    if isOn, let edge = theme.edge { shape.strokeBorder(edge, lineWidth: 2) }
                }
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private func name(_ choice: SleepTimer.Choice?) -> String {
        switch choice {
        case nil: tr("Off")
        case .atEnd: isEpisode ? tr("This episode", "sleep") : tr("This film", "sleep")
        case .minutes(60): tr("1 hour")
        case .minutes(let minutes): tr("\(minutes) min")
        }
    }
}
