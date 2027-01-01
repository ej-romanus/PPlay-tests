import SwiftUI

/// A panel over the film: a card at its right side, or a sheet from below on an upright screen. The film stays in sight, because most of what is
/// in panels changes something in it.
///
/// What is in it is kept elsewhere than in the view itself (`AnyView`). Every line carries the whole theme, so a long panel is tens of kilobytes,
/// and each step of `box` would put a few copies of that on the stack. An iPad gives 1 MB, and the longest panels took all of it.
struct PanelShell: View {
    let name: String
    let layout: PlayerLayout
    /// Below everything else.
    let note: String?
    /// For content that scrolls by itself.
    let isWhole: Bool
    /// Its name stands at the top, and stays there while the rest scrolls. Without it, the content has a first line of its own.
    let hasHead: Bool
    /// To the panel that opened this one.
    let back: PanelWay?
    /// How much lower than a plain title the middle of the first line is. The way out goes along.
    let lowers: Double
    let close: () -> Void
    private let content: AnyView
    @Environment(\.theme) private var theme
    /// The film doesn't show through, for whoever wants that nowhere.
    @Environment(\.accessibilityReduceTransparency) private var isSolid
    @Environment(\.dynamicTypeSize) private var typeSize

    init(name: String, layout: PlayerLayout, note: String? = nil, isWhole: Bool = false, hasHead: Bool = true, back: PanelWay? = nil, lowers: Double = 0,
         close: @escaping () -> Void, @ViewBuilder content: () -> some View) {
        (self.name, self.layout, self.note, self.isWhole, self.hasHead, self.back, self.lowers, self.close) = (name, layout, note, isWhole, hasHead, back, lowers, close)
        self.content = AnyView(content())
    }

    var body: some View {
        placed
            .accessibilityElement(children: .contain)
            .accessibilityLabel(name)
    }

    @ViewBuilder private var placed: some View {
        switch layout.panel {
        case .sheet:
            PulledSheet(width: layout.size.width, close: close) { fitted }
                .frame(maxHeight: layout.tallestSheet, alignment: .bottom)
                .frame(maxHeight: .infinity, alignment: .bottom)
        case .card:
            fitted
                .frame(width: layout.cardWidth(isHuge: typeSize.isAccessibilitySize))
                .frame(maxHeight: layout.tallestCard, alignment: .bottom)
                .padding(.trailing, layout.side)
                .padding(.bottom, layout.cardGap)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
        }
    }

    /// It only scrolls when there is more than fits.
    @ViewBuilder private var fitted: some View {
        if isWhole {
            box { content; words }
        } else {
            ViewThatFits(in: .vertical) {
                box { content; words }
                // The lines can end just where the panel does, and then nothing else says that there are more.
                box {
                    ScrollView { VStack(alignment: .leading, spacing: 10) { content; words }.besideScrollBar().padding(.bottom, 14) }
                        .barAtTheEdge()
                        .scrollBounceBehavior(.basedOnSize)
                        .scrollIndicatorsFlash(onAppear: true)
                        .fadesBelow()
                }
            }
        }
    }

    private var isSheet: Bool { layout.panel == .sheet }

    @ViewBuilder private var words: some View {
        if let note { Text(note).lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true) }
    }

    @ViewBuilder private var head: some View {
        if let back { PanelBack(name, to: back.place, back: back.go).besideClose().asPanelTop() } else { PanelHead(name).besideClose() }
    }

    private func box(@ViewBuilder _ inside: () -> some View) -> some View {
        let padding = isSheet ? EdgeInsets(top: 28, leading: 20, bottom: max(30, layout.safe.bottom), trailing: 20) : EdgeInsets(top: 20, leading: 22, bottom: 18, trailing: 22)
        return VStack(alignment: .leading, spacing: 10) {
            if hasHead { head }
            inside()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .foregroundStyle(theme.text)
        .padding(padding)
        // Beside its buttons, it doesn't close. Around the content, this would take the taps of a list's own buttons.
        .background { shape.fill(isSolid ? theme.background : theme.sheet).onTapGesture {} }
        .overlay { shape.strokeBorder(theme.line, lineWidth: 1).allowsHitTesting(false) }
        .overlay(alignment: .topTrailing) {
            IconButton(tr("Close"), .close, size: 24, action: close).foregroundStyle(theme.text).padding(.top, (isSheet ? 18 : 9) + lowers).padding(.trailing, isSheet ? 12 : 8)
        }
    }

    private var shape: UnevenRoundedRectangle {
        let corner = isSheet ? 28 : theme.panelCorner, below = isSheet ? 0 : theme.panelCorner
        return UnevenRoundedRectangle(topLeadingRadius: corner, bottomLeadingRadius: below, bottomTrailingRadius: below,
                                      topTrailingRadius: corner)
    }
}

/// A sheet from below that a finger pulls down by its head to close it. Lists in it scroll as ever.
///
/// Only this moves with the finger. What is in the sheet isn't made anew, and is kept apart from the view itself, as in `PanelShell`.
struct PulledSheet: View {
    let width: Double
    let close: () -> Void
    private let content: AnyView
    @State private var pull = 0.0
    /// Whether this finger pulls, or `nil` before that is known.
    @State private var pulls: Bool?
    @State private var isClosing = false
    @GestureState private var isHeld = false
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    init(width: Double, close: @escaping () -> Void, @ViewBuilder content: () -> some View) {
        (self.width, self.close, self.content) = (width, close, AnyView(content()))
    }

    private static let place = "sheet"

    var body: some View {
        content
            .overlay(alignment: .top) {
                Capsule().fill(.white.opacity(0.35)).frame(width: 36, height: 5).padding(.top, 7).allowsHitTesting(false).accessibilityHidden(true)
            }
            .offset(y: pull)
            .simultaneousGesture(dragging)
            // Measured where it rests, or it would run away from the finger.
            .coordinateSpace(.named(Self.place))
            .onChange(of: isHeld) {
                guard !isHeld else { return }
                pulls = nil
                if !isClosing, pull != 0 { withAnimation(reducesMotion ? nil : .spring(duration: 0.3, bounce: 0.12)) { pull = 0 } }
            }
    }

    private var dragging: some Gesture {
        DragGesture(minimumDistance: 10, coordinateSpace: .named(Self.place))
            .updating($isHeld) { _, held, _ in held = true }
            .onChanged { finger in
                let isPull = pulls ?? begins(finger)
                if pulls == nil { pulls = isPull }
                if isPull { pull = max(0, Double(finger.translation.height)) }
            }
            .onEnded { finger in
                guard pulls == true, finger.translation.height > 110 || finger.predictedEndTranslation.height > 260 else { return }
                isClosing = true
                close()
            }
    }

    /// At its head, between the way back and the way out.
    private func begins(_ finger: DragGesture.Value) -> Bool {
        let start = finger.startLocation, way = finger.translation
        return start.y < 52 && start.x > 60 && start.x < width - 60 && way.height > abs(way.width)
    }
}

extension Theme {
    /// For the panels in the player. The film goes on behind them and shows through, so they are dark with white words whatever the
    /// page's colours are, and an accent that would vanish on that gives way to white.
    var onPanel: Theme {
        var theme = onFilm
        let back = Self.panelBack
        (theme.background, theme.sheet, theme.bar, theme.line) = (back, isSolid ? back : .black.opacity(Self.panelShade), back, .white.opacity(0.16))
        theme.selected = .white.opacity(0.24)
        if accent.contrast(with: back) < 4.5 { (theme.accent, theme.onAccent) = (.white, .black) }
        (theme.ink, theme.edge) = (theme.accent, nil)
        return theme
    }

    /// Small words have to be read over a white wall in the film, too.
    static let panelShade = 0.78
    /// What a panel looks like over a film that isn't dark or bright.
    private static let panelBack = Tone("#2B2B2B")
}

/// Puts the scroll bar into the empty edge of the panel, so that it doesn't run over switches.
extension View {
    /// For the first line of a panel with something at its end, where the way out is.
    func besideClose() -> some View { padding(.trailing, 36) }
    /// For a title with buttons beside it. They are taller than it, but its words stay where a plain title has them.
    func asPanelTop() -> some View { frame(minHeight: 44).padding(.top, -11).padding(.bottom, -5) }
    /// Lines go under the lower edge softly.
    func fadesBelow() -> some View {
        mask {
            VStack(spacing: 0) {
                Color.black
                LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom).frame(height: 18)
            }
        }
    }
    func besideScrollBar() -> some View { padding(.trailing, 14) }
    func barAtTheEdge() -> some View { padding(.trailing, -14) }
}

/// Two parts of a panel, beside each other where there is room. Kept apart from the view itself, as in `PanelShell`.
struct PanelParts: View {
    let layout: PlayerLayout
    let gap: Double
    private let first, second: AnyView
    @Environment(\.dynamicTypeSize) private var typeSize

    init(layout: PlayerLayout, gap: Double, @ViewBuilder first: () -> some View, @ViewBuilder second: () -> some View) {
        (self.layout, self.gap, self.first, self.second) = (layout, gap, AnyView(first()), AnyView(second()))
    }

    var body: some View {
        let isStacked = layout.stacksPanels || typeSize.isAccessibilitySize
        let parts = isStacked ? AnyLayout(VStackLayout(alignment: .leading, spacing: 18))
            : AnyLayout(HStackLayout(alignment: .top, spacing: gap))
        parts {
            VStack(alignment: .leading, spacing: 0) { first }.frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: .leading, spacing: 0) { second }.frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

struct PanelHead: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View { Text(text).lettering(18, .bold).padding(.bottom, 2).accessibilityAddTraits(.isHeader) }
}

/// Back to the panel that opened this one.
struct PanelWay {
    /// Such as "picture".
    let place: String
    let go: () -> Void
}

/// The title of a panel that another one opened, with the way back there.
struct PanelBack: View {
    let text: String
    /// Where it goes, such as "picture".
    let place: String
    let back: () -> Void

    init(_ text: String, to place: String, back: @escaping () -> Void) { (self.text, self.place, self.back) = (text, place, back) }

    var body: some View {
        HStack(spacing: 4) {
            IconButton(tr("Back to \(place)"), .back, action: back).padding(.leading, -11)
            PanelHead(text)
        }
    }
}

/// Something to look for in a panel.
struct PanelField: View {
    @Binding var text: String
    let prompt: String
    let label: String
    /// The viewer writes, so keys are letters.
    @Binding var isWriting: Bool
    @FocusState private var isFocused: Bool
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 10) {
            IconView(.search, size: 20).foregroundStyle(theme.muted)
            TextField("", text: $text, prompt: Text(prompt).foregroundStyle(theme.muted))
                .textFieldStyle(.plain).lettering(16).foregroundStyle(theme.text)
                .focused($isFocused)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .accessibilityLabel(label)
            if !text.isEmpty { IconButton(tr("Clear"), .close, size: 18) { text = "" }.foregroundStyle(theme.muted) }
        }
        .padding(.leading, 14).padding(.trailing, 4)
        .frame(minHeight: 44)
        .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 22)))
        .onChange(of: isFocused) { isWriting = isFocused }
        // Something was picked, so the keyboard goes.
        .onChange(of: isWriting) { if !isWriting { isFocused = false } }
        .onDisappear { isWriting = false }
    }
}

/// A line to choose, with a tick when it is chosen.
struct PickLine: View {
    let text: String
    /// Below it, in small letters.
    var note = ""
    let isOn: Bool
    var isLoading = false
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let parts = PlayerWords.parts(of: text)
        Button(action: action) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(parts.name).font(theme.font(16, isOn ? .bold : .medium)).foregroundStyle(isOn ? theme.ink : theme.text)
                        + Text(parts.rest).font(theme.font(16, .medium)).foregroundStyle(theme.muted)
                    if !note.isEmpty { Text(note).lettering(14).foregroundStyle(theme.muted) }
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                if isOn { LineTick(size: 21, isLoading: isLoading).foregroundStyle(theme.ink) }
            }
            .padding(.vertical, 4)
            .frame(minHeight: 44)
        }
        .buttonStyle(.press)
        .accessibilityLabel(note.isEmpty ? text : "\(text), \(note)")
        .accessibilityValue(isLoading ? tr("Loading") : "")
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// The tick of the line that is chosen, and a ring in its place while what it stands for is still on its way.
struct LineTick: View {
    let size: Double
    let isLoading: Bool
    @State private var takesLong = false
    @Environment(\.theme) private var theme

    var body: some View {
        ZStack {
            if isLoading, takesLong { ProgressView().controlSize(.small).tint(theme.text.color) } else { IconView(.check, size: size) }
        }
        .frame(width: size, height: size)
        .task(id: isLoading) {
            takesLong = false
            // Most are there at once, and a ring would only flash.
            guard isLoading else { return }
            try? await Task.sleep(for: .milliseconds(300))
            if !Task.isCancelled { takesLong = true }
        }
    }
}

/// A line that does something, with an icon and maybe how it is set now.
struct ActLine: View {
    let text: String
    let icon: Icon
    var value = ""
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                IconView(icon, size: 22)
                Text(text).lettering(16, .medium).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
                if !value.isEmpty { Text(value).lettering(15, .medium).foregroundStyle(theme.muted) }
            }
            .padding(.vertical, 4)
            .frame(minHeight: 44)
        }
        .buttonStyle(.press)
        .accessibilityLabel(text)
        .accessibilityValue(value)
    }
}

/// A value with less and more.
struct StepLine: View {
    let text: String
    let value: String
    /// -1 or 1.
    let step: (Double) -> Void
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        // Very large letters need the whole line for the name.
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            Text(text).lettering(16, .medium).frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 0) {
                button("−", -1).padding(.leading, textSize.isAccessibilitySize ? -5 : 0)
                Text(value).lettering(15, .semibold).monospacedDigit().lineLimit(1).frame(minWidth: 58)
                button("+", 1)
            }
        }
        .frame(minHeight: 44)
        .padding(.trailing, -5)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(text)
        .accessibilityValue(value)
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: step(1)
            case .decrement: step(-1)
            @unknown default: break
            }
        }
    }

    private func button(_ sign: String, _ way: Double) -> some View {
        Button { step(way) } label: {
            // The signs stand low in the letters' own height.
            Text(sign).font(theme.fixedFont(21, .medium)).offset(y: -1.5)
                .frame(width: 34, height: 34)
                .background(theme.surface, in: .rect(cornerRadius: min(theme.corner, 17)))
                .frame(width: 44, height: 44)
        }
        .buttonStyle(.press)
        .buttonRepeatBehavior(.enabled)
    }
}
