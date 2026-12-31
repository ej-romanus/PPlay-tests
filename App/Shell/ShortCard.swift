import SwiftUI

/// Something to know above the rows of Home, in two short lines, with one thing to do about it.
struct ShortCard: View {
    let icon: Icon
    let title: String
    let text: String
    /// What to do, and its name.
    var act: (name: String, run: () -> Void)?
    /// What it leads to, for VoiceOver.
    var hint = ""
    /// Takes the card away.
    var close: (() -> Void)?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            HStack(spacing: 12) {
                IconView(icon).foregroundStyle(theme.ink)
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).lettering(15, .semibold)
                    Text(text).lettering(13).foregroundStyle(theme.muted)
                }
                .fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            HStack(spacing: 0) {
                if let act {
                    Button(action: act.run) {
                        Text(act.name).lettering(15, .bold).foregroundStyle(theme.ink)
                            .padding(.horizontal, 14).frame(minHeight: 44)
                            .background(theme.selected, in: .rect(cornerRadius: theme.smallCorner))
                    }
                    .buttonStyle(.press)
                    .accessibilityHint(hint)
                }
                if let close { IconButton(tr("Close"), .close, size: 18, action: close).foregroundStyle(theme.muted) }
            }
        }
        .padding(.leading, 16).padding(.trailing, close == nil ? 8 : 2).padding(.vertical, 8)
        .frame(maxWidth: 560, minHeight: 60)
        .background(theme.surface, in: RoundedRectangle(cornerRadius: min(theme.corner, 30)))
        .padding(.horizontal, measures.margin)
    }
}
