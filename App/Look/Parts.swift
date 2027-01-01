import SwiftUI

// What the pages of Settings, the add-ons and the account are put together from.

/// A line that says something and opens nothing.
struct InfoLine: View {
    let name: String
    let value: String
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 14))
        layout {
            Text(name).lettering(16, .medium)
            if !isLarge { Spacer(minLength: 0) }
            Text(value).lettering(15).foregroundStyle(theme.muted).multilineTextAlignment(isLarge ? .leading : .trailing)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 14).padding(.vertical, 10)
        .frame(minHeight: 52)
        .accessibilityElement(children: .combine)
    }
}

/// A line whose value is one of a few.
struct ChoiceLine<Value: Hashable>: View {
    let text: String
    var icon: Icon?
    let choices: [Value]
    @Binding var value: Value
    let name: (Value) -> String
    @Environment(\.theme) private var theme

    var body: some View {
        Menu {
            Picker(text, selection: $value) {
                ForEach(choices, id: \.self) { Text(name($0)).tag($0) }
            }
            .pickerStyle(.inline)
        } label: {
            HStack(spacing: 13) {
                if let icon { IconView(icon, size: 22) }
                NamedValue(name: text) { Text(name(value)).lettering(15).foregroundStyle(theme.muted) }
                IconView(.updown, size: 16).foregroundStyle(theme.muted)
            }
            .foregroundStyle(theme.text)
            .padding(.horizontal, 14).padding(.vertical, 10)
            .frame(minHeight: 54)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel(text)
        .accessibilityValue(name(value))
    }
}

/// The theme's own switch, over the whole width of a card.
struct SwitchLook: ToggleStyle {
    /// What it leaves free at its sides.
    var inset = 14.0
    var height = 54.0

    func makeBody(configuration: Configuration) -> some View { Box(configuration: configuration, inset: inset, height: height) }

    private struct Box: View {
        let configuration: Configuration
        let inset, height: Double
        @Environment(\.theme) private var theme
        @Environment(\.accessibilityReduceMotion) private var reducesMotion
        @Environment(\.accessibilityDifferentiateWithoutColor) private var needsShapes

        /// Some see better by a sign than by a colour whether it is on.
        private var hasSigns: Bool {
            #if os(iOS)
            needsShapes || UIAccessibility.isOnOffSwitchLabelsEnabled
            #else
            needsShapes
            #endif
        }

        var body: some View {
            let isOn = configuration.isOn, track = RoundedRectangle(cornerRadius: min(theme.barCorner, 15))
            Button { configuration.isOn.toggle() } label: {
                HStack(spacing: 13) {
                    configuration.label.lettering(16, .medium).multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    RoundedRectangle(cornerRadius: 10).fill(isOn ? theme.onAccent : theme.muted)
                        .frame(width: 20, height: 20)
                        .padding(5)
                        .frame(width: 50, height: 30, alignment: isOn ? .trailing : .leading)
                        .overlay(alignment: isOn ? .leading : .trailing) {
                            if hasSigns {
                                Group { if isOn { Capsule().fill(theme.onAccent).frame(width: 2, height: 11) } else { Circle().strokeBorder(theme.muted, lineWidth: 2).frame(width: 11, height: 11) } }
                                    .frame(width: 24)
                            }
                        }
                        .background { if isOn { track.fill(theme.accent) } }
                        .overlay {
                            if !isOn { track.strokeBorder(theme.muted, lineWidth: 2) }
                            else if let edge = theme.edge { track.strokeBorder(edge, lineWidth: 2) }
                        }
                        .animation(Motion.quick(reduced: reducesMotion), value: isOn)
                }
                .foregroundStyle(theme.text)
                .padding(.horizontal, inset).padding(.vertical, inset > 0 ? 11 : 4)
                .frame(minHeight: height)
            }
            .buttonStyle(.press)
            .accessibilityAddTraits(.isToggle)
            .accessibilityValue(isOn ? tr("On") : tr("Off"))
        }
    }
}

/// The name of a line, with a sentence about it below.
struct LineWords: View {
    let name: String
    let note: String
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(name)
            Text(note).lettering(14).foregroundStyle(theme.muted)
        }
    }
}

/// The first letter of an add-on's name, in place of a logo. Logos come in every shape and colour.
struct LetterTile: View {
    let name: String
    var size = 44.0
    @Environment(\.theme) private var theme

    var body: some View {
        Text(name.prefix(1).uppercased())
            .titleLettering((size * 0.48).rounded(), for: name.prefix(1).uppercased())
            .foregroundStyle(theme.ink)
            .frame(width: size, height: size)
            .background(theme.selected, in: .rect(cornerRadius: theme.smallCorner))
            .accessibilityHidden(true)
    }
}

/// An add-on's own logo, or its letter while there is none.
struct AddonTile: View {
    let addon: Addon
    var size = 44.0
    @Environment(\.theme) private var theme
    @Environment(\.displayScale) private var scale
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var made: CGImage?

    var body: some View {
        let address = addon.shownLogo, logo = made ?? Pictures.shared.ready(address, cut)
        LetterTile(name: addon.name, size: size)
            .overlay {
                if let logo {
                    Image(decorative: logo, scale: scale).resizable().scaledToFit().padding(5)
                        .frame(width: size, height: size)
                        .background(theme.surface.mixed(with: .white, by: 0.08), in: .rect(cornerRadius: theme.smallCorner))
                        .accessibilityIgnoresInvertColors()
                        .transition(.opacity)
                }
            }
            .task(id: address) {
                made = nil
                guard let address, logo == nil, let picture = await Pictures.shared.picture(address, cut), !Task.isCancelled else { return }
                withAnimation(reducesMotion ? nil : .easeOut(duration: 0.15)) { made = picture }
            }
    }

    /// The small corner keeps what is clear in a logo clear.
    private var cut: Cut { Cut(size: CGSize(width: size - 10, height: size - 10), scale: scale, corner: 3, keepsShape: true) }
}

/// A word that does something, without a shape around it.
struct WordButton: View {
    let text: String
    var size = 16.0
    /// It takes something away.
    var isDangerous = false
    let action: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityShowButtonShapes) private var showsShapes

    init(_ text: String, size: Double = 16, isDangerous: Bool = false, action: @escaping () -> Void) {
        (self.text, self.size, self.isDangerous, self.action) = (text, size, isDangerous, action)
    }

    var body: some View {
        Button(action: action) {
            Text(text).underline(showsShapes).lettering(size, .semibold).foregroundStyle(isDangerous ? theme.danger : theme.ink).frame(minWidth: 44, minHeight: 44)
        }
        .buttonStyle(.press)
    }
}

/// A sentence under a card or a field.
struct Remark: View {
    let text: String
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text).lettering(14).lineSpacing(2).foregroundStyle(theme.muted)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, measures.margin)
    }
}

/// Something to know, with what to do about it.
struct Message: View {
    let icon: Icon
    let title: String
    let text: String
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(alignment: .top, spacing: 13) {
            IconView(icon).foregroundStyle(theme.ink)
            VStack(alignment: .leading, spacing: 4) {
                Text(title).lettering(16, .bold)
                Text(text).lettering(15).lineSpacing(2).foregroundStyle(theme.muted)
            }
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .padding(14)
        .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
        .accessibilityElement(children: .combine)
    }
}

extension HomeShelf {
    /// Wide artwork for the pages that have none of their own.
    var artwork: URL? { featured?.title.background }

    /// The first few posters.
    var posters: [URL] { Array(rows.lazy.flatMap(\.items).filter { $0.shape == .poster }.compactMap(\.poster).prefix(3)) }
}
