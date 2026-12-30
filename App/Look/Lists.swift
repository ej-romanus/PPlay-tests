import SwiftUI

/// A card with lines in it.
///
/// The lines are kept elsewhere than in the view itself, as in `PanelShell`: with all of them on the stack, Settings took most of what an iPad gives.
struct Card: View {
    private let content: AnyView
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    init(@ViewBuilder content: () -> some View) { self.content = AnyView(content()) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(theme.surface)
            .clipShape(.rect(cornerRadius: theme.stillCorner))
            .padding(.horizontal, measures.margin)
    }
}

/// Between two lines of a card.
struct Rule: View {
    @Environment(\.theme) private var theme

    var body: some View { Rectangle().fill(theme.line).frame(height: 1).accessibilityHidden(true) }
}

/// A name with its value at the end of the line, or below it when the text is very large.
struct NamedValue<Value: View>: View {
    let name: String
    @ViewBuilder let value: Value
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 13))
        layout {
            // It only takes what it needs, or half of the line would be its own while a longer value is cut off.
            Text(name).lettering(16, .medium).frame(maxWidth: isLarge ? .infinity : nil, alignment: .leading)
            if !isLarge { Spacer(minLength: 0) }
            value.lineLimit(isLarge ? nil : 1)
        }
        .multilineTextAlignment(.leading)
    }
}

/// A line that opens something.
struct Line: View {
    let text: String
    var icon: Icon?
    var value = ""
    /// What is behind it, in a few words below the name.
    var note = ""
    /// The small arrow at the end.
    var opens = true
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 13) {
            if let icon { IconView(icon, size: 22) }
            VStack(alignment: .leading, spacing: 1) {
                NamedValue(name: text) { if !value.isEmpty { Text(value).lettering(15).foregroundStyle(theme.muted) } }
                if !note.isEmpty { Text(note).lettering(14).foregroundStyle(theme.muted).multilineTextAlignment(.leading) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if opens { IconView(.right, size: 16).foregroundStyle(theme.muted) }
        }
        .foregroundStyle(theme.text)
        .padding(.horizontal, 14).padding(.vertical, 10)
        .frame(minHeight: 54)
        .contentShape(Rectangle())
    }
}

/// Nothing here yet, or nothing found: what happened, what to do, and the buttons that do it.
struct Notice<Buttons: View>: View {
    let icon: Icon
    let title: String
    let text: String
    /// In the place of the icon, where nothing went wrong.
    var scene: EmptyScene?
    @ViewBuilder let buttons: Buttons
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(spacing: 14) {
            if let scene { scene } else { IconView(icon, size: 40).foregroundStyle(theme.ink) }
            Text(title).lettering(21, .bold).accessibilityAddTraits(.isHeader)
            Text(text).lettering(16).lineSpacing(2.4).foregroundStyle(theme.muted).frame(maxWidth: 300)
            VStack(spacing: 10) { buttons }.frame(maxWidth: 320).padding(.top, 6)
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: .infinity)
    }
}

/// Text to type into, in a box of the theme's.
struct BoxedField: ViewModifier {
    @Environment(\.theme) private var theme

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: min(theme.corner, 26))
        content
            .textFieldStyle(.plain)
            .lettering(17, .medium)
            .foregroundStyle(theme.text)
            .padding(.horizontal, 16)
            .frame(minHeight: 52)
            .background(theme.surface, in: shape)
            .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
    }
}

extension View {
    func boxed() -> some View { modifier(BoxedField()) }
}
