import SwiftUI

/// The timeline and what is chosen most, on the theme's own background.
struct Dock<AtEnd: View>: View {
    let model: PlayerModel
    let previews: Previews
    let skipper: Skipper
    let sleep: SleepTimer
    let layout: PlayerLayout
    /// In this order.
    let buttons: [PlayerButton]
    @Binding var panel: PlayerPanel?
    @Binding var dragging: Bool
    let touch: () -> Void
    /// What the ones do that open no panel.
    let act: (PlayerButton) -> Void
    /// At the other end of the row, where there is room for it.
    @ViewBuilder let atEnd: AtEnd
    @Environment(\.theme) private var theme

    /// How much a button says. The most that fits.
    private enum Words: CaseIterable { case both, one, none }

    var body: some View {
        VStack(spacing: 0) {
            FilmTimeline(model: model, previews: previews, skipper: skipper, layout: layout, dragging: $dragging, touch: touch)
                // A part to repeat is found here on an iPad and a Mac.
                .allowsHitTesting(panel == nil || panel == .speed || panel == .moment)
                .padding(.horizontal, layout.isCompact ? 6 : 0)
            Group {
                if layout.hasWords {
                    ViewThatFits(in: .horizontal) { ForEach(Words.allCases, id: \.self) { row($0) } }
                } else {
                    HStack(spacing: 0) { ForEach(buttons, id: \.self) { small($0) } }
                }
            }
            .padding(.horizontal, layout.hasWords ? -8 : 0)
            .frame(minHeight: layout.hasWords ? 46 : 56)
        }
        .padding(.top, 4)
        .padding(.horizontal, layout.isCompact ? 10 : 14)
        .padding(.bottom, 2)
        .foregroundStyle(theme.dockText)
        .background { back }
        // A finger that misses a button here doesn't hide the controls.
        .contentShape(Rectangle())
        .onTapGesture {
            panel = nil
            touch()
        }
        .padding(.horizontal, layout.side)
        .padding(.bottom, layout.dockGap)
    }

    private func row(_ words: Words) -> some View {
        HStack(spacing: 0) {
            ForEach(buttons.filter { $0 != .episodes && $0 != .next }, id: \.self) { wide($0, words) }
            Spacer(minLength: 0)
            ForEach(buttons.filter { $0 == .episodes || $0 == .next }, id: \.self) { wide($0, words) }
            atEnd.buttonStyle(.press)
        }
    }

    @ViewBuilder private var back: some View {
        if let dock = theme.dock {
            if theme.dockNotch > 0 {
                Notched(notch: theme.dockNotch).fill(dock)
            } else {
                let shape = RoundedRectangle(cornerRadius: theme.dockCorner)
                shape.fill(dock)
                    .overlay { if let border = theme.dockBorder { shape.strokeBorder(border.tone, lineWidth: border.width) } }
            }
        }
    }

    // MARK: One button

    /// What is on now, or nothing for a button that only does something.
    private func value(_ button: PlayerButton) -> String? {
        switch button {
        case .speed: PlayerWords.speed(model.choices.speed)
        case .sound: model.audio.first(where: \.selected).map { PlayerWords.short($0) }
        case .subtitles: model.subtitles.first(where: \.selected).map { PlayerWords.short($0) } ?? "Off"
        case .picture: model.pictureWords
        case .chapters: "\(model.chapters.count)"
        case .moment: model.repeats ? "On" : "Off"
        case .sleep: sleep.words
        case .fill: model.choices.fills ? "On" : "Off"
        case .sources, .lock, .episodes, .next, .airplay, .window, .turn: nil
        }
    }

    /// Something else than usual, which a colour shows.
    private func isOn(_ button: PlayerButton) -> Bool {
        switch button {
        case .speed: model.choices.speed != 1
        case .subtitles: model.subtitles.contains(where: \.selected)
        case .picture: model.pictureWords != "Original"
        case .moment: model.repeats
        case .sleep: sleep.choice != nil
        default: false
        }
    }

    private func press(_ button: PlayerButton) {
        if let opens = PlayerPanel(button) {
            panel = panel == opens ? nil : opens
            touch()
        } else {
            act(button)
        }
    }

    private func wide(_ button: PlayerButton, _ words: Words) -> some View {
        let value = value(button), hasValue = words == .both && value != nil
        return pressable(button) {
            HStack(spacing: 8) {
                IconView(button.icon, size: 23).foregroundStyle(isOn(button) ? theme.dockAccent : theme.dockText)
                if hasValue, let value {
                    VStack(alignment: .leading, spacing: 0) {
                        Text(button.name).lettering(12, .medium).opacity(0.75)
                        Text(value).lettering(14, .bold).monospacedDigit()
                    }
                    .lineLimit(1)
                    .fixedSize()
                } else if words != .none {
                    Text(button == .speed && isOn(button) ? value ?? "" : button == .next && words == .one ? "Next" : button.name)
                        .lettering(14, .semibold).lineLimit(1).fixedSize()
                }
            }
            .padding(.horizontal, 11)
            .frame(minHeight: 46)
        }
    }

    private func small(_ button: PlayerButton) -> some View {
        let isOn = isOn(button)
        return pressable(button) {
            VStack(spacing: 4) {
                IconView(button.icon, size: 23).foregroundStyle(isOn ? theme.dockAccent : theme.dockText)
                Text(isOn && (button == .speed || button == .sleep) ? value(button) ?? "" : button == .next ? "Next" : button.name)
                    .lettering(11, .semibold).lineLimit(1).minimumScaleFactor(0.8)
            }
            .frame(maxWidth: .infinity, minHeight: 54)
        }
    }

    private func pressable(_ button: PlayerButton, @ViewBuilder label: () -> some View) -> some View {
        Button { press(button) } label: { label() }
            .buttonStyle(.press)
            .accessibilityLabel(button.name)
            .accessibilityValue(value(button) ?? "")
            .accessibilityShowsLargeContentViewer { Text(button.name) }
            .helped(button.name)
    }
}
