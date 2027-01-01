import SwiftUI

/// The timeline and below it what is chosen most, evenly spread. Some themes have a background of their own for it.
struct Dock<AtEnd: View>: View {
    let model: PlayerModel
    let fingers: Fingers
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
    let hold: (PlayerButton) -> Void
    /// What the button for the next one leads to, such as "Next film".
    let nextName: String
    /// At the other end of the row, where there is room for it.
    @ViewBuilder let atEnd: AtEnd
    @Environment(\.theme) private var theme

    /// How much the buttons say. The most that fits.
    private enum Words: CaseIterable { case full, short, none }

    var body: some View {
        VStack(spacing: 0) {
            FilmTimeline(model: model, previews: previews, skipper: skipper, layout: layout, fingers: fingers, dragging: $dragging, touch: touch)
                // A part to repeat is found here on an iPad and a Mac.
                .allowsHitTesting(panel == nil || panel == .speed || panel == .moment)
                .padding(.horizontal, layout.isCompact ? 6 : 0)
            Group {
                if layout.hasWords {
                    ViewThatFits(in: .horizontal) { ForEach(Words.allCases, id: \.self) { row($0) } }
                } else {
                    smallRow
                }
            }
            .padding(.horizontal, layout.hasWords ? -8 : 0)
            .frame(minHeight: layout.hasWords ? 46 : 56)
            .opacity(dragging ? 0 : 1)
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
            ForEach(buttons, id: \.self) { button in
                if button != buttons.first { Spacer(minLength: 0) }
                wide(button, words)
            }
            if AtEnd.self != EmptyView.self {
                Spacer(minLength: 0)
                atEnd.buttonStyle(.press)
            }
        }
    }

    /// The words below the icons are all of one size: the largest at which the row has room for them.
    private var smallRow: some View {
        ViewThatFits(in: .horizontal) {
            ForEach([11.0, 10, 9], id: \.self) { size in
                HStack(spacing: 0) {
                    ForEach(buttons, id: \.self) { button in
                        if button != buttons.first { Spacer(minLength: 4) }
                        small(button) { Text(words(button, isShort: true)).lettering(size, .semibold).lineLimit(1).fixedSize() }
                    }
                }
            }
            // Large letters: columns of one width, and each word as large as its own has room for.
            HStack(spacing: 0) {
                ForEach(buttons, id: \.self) { button in
                    small(button) { Text(words(button, isShort: true)).lettering(11, .semibold).lineLimit(1).minimumScaleFactor(0.75).frame(maxWidth: .infinity) }
                }
            }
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

    /// What is on now, for VoiceOver, or nothing for a button that only does something.
    private func value(_ button: PlayerButton) -> String? {
        switch button {
        case .speed: PlayerWords.speed(model.choices.speed)
        case .tracks:
            [model.audio, model.subtitles].compactMap { $0.first(where: \.selected).map { PlayerWords.short($0) } }.joined(separator: ", ")
        case .picture: model.pictureWords
        case .chapters: "\(model.chapters.count)"
        case .moment: model.repeats ? tr("On") : tr("Off")
        case .sleep: sleep.words
        case .fill: model.choices.fills ? tr("On") : tr("Off")
        case .sources, .lock, .episodes, .next, .airplay, .window, .turn: nil
        }
    }

    /// Something else than usual, which a colour shows.
    private func isOn(_ button: PlayerButton) -> Bool {
        switch button {
        case .speed: model.choices.speed != 1
        case .picture: model.pictureWords != tr("Original")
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

    private func name(_ button: PlayerButton) -> String { button == .next ? nextName : button.name }

    private func words(_ button: PlayerButton, isShort: Bool) -> String {
        switch button {
        case .speed: isShort && isOn(.speed) ? value(.speed) ?? "" : isShort ? button.name : "\(button.name) (\(value(.speed) ?? ""))"
        case .sleep where isOn(.sleep): value(.sleep) ?? ""
        default: isShort ? button.shortName : name(button)
        }
    }

    private func wide(_ button: PlayerButton, _ words: Words) -> some View {
        pressable(button) {
            HStack(spacing: 9) {
                IconView(button.icon, size: 24).foregroundStyle(isOn(button) ? theme.dockAccent : theme.dockText)
                if words != .none {
                    Text(self.words(button, isShort: words == .short)).lettering(layout.isBig ? 16 : 14, .semibold).monospacedDigit().lineLimit(1).fixedSize()
                }
            }
            .padding(.horizontal, 8)
            .frame(minHeight: 46)
        }
    }

    private func small(_ button: PlayerButton, @ViewBuilder word: () -> some View) -> some View {
        pressable(button) {
            VStack(spacing: 4) {
                IconView(button.icon, size: 23).foregroundStyle(isOn(button) ? theme.dockAccent : theme.dockText)
                word()
            }
            .frame(minWidth: 44, minHeight: 54)
        }
    }

    private func pressable(_ button: PlayerButton, @ViewBuilder label: () -> some View) -> some View {
        HoldButton(held: button.held, hold: { hold(button) }) { press(button) } label: { label() }
            .buttonStyle(.press)
            .accessibilityLabel(name(button))
            .accessibilityValue(value(button) ?? "")
            .accessibilityShowsLargeContentViewer { Text(name(button)) }
            .helped(button.held.map { tr("\(button.name). Hold: \($0)") } ?? name(button))
    }
}

/// A button that does something else when it is held.
struct HoldButton<Label: View>: View {
    /// What that is, for VoiceOver. `nil` for nothing.
    let held: String?
    let hold: () -> Void
    let action: () -> Void
    @ViewBuilder let label: Label
    /// Until the finger lets go. That would be a tap too.
    @State private var isHeld = false

    init(held: String?, hold: @escaping () -> Void, action: @escaping () -> Void, @ViewBuilder label: () -> Label) {
        (self.held, self.hold, self.action, self.label) = (held, hold, action, label())
    }

    var body: some View {
        let button = Button { if !isHeld { action() } } label: { label }
        if let held {
            button
                .simultaneousGesture(LongPressGesture(minimumDuration: 0.45).onEnded { _ in
                    isHeld = true
                    hold()
                })
                .simultaneousGesture(DragGesture(minimumDistance: 0).onEnded { _ in
                    guard isHeld else { return }
                    Task {
                        try? await Task.sleep(for: .milliseconds(100))
                        isHeld = false
                    }
                })
                .feels(.hold, when: isHeld) { $1 }
                .accessibilityAction(named: held, hold)
        } else {
            button
        }
    }
}
