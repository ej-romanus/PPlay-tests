import SwiftUI

/// The top of Home on an iPhone and in a small window: the viewer, the page's name, and films or series alone. The bar at the
/// top has all of that already.
struct HomeHead: View {
    /// Only what one can choose, for the way back up.
    var isShort = false
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        if isShort { short } else { whole }
    }

    private var short: some View {
        HStack(spacing: 6) {
            choices
            Spacer(minLength: 0)
            IconButton(tr("Downloads"), .drop) { places.open(.downloads) }
        }
        .padding(.horizontal, measures.margin)
        .padding(.top, 2)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder private var whole: some View {
        // Beside each other where the page is low.
        let layout = measures.isHomeCardTall ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 18))
        layout {
            HStack(spacing: 10) {
                AccountMenu(size: 34, disc: theme.text.opacity(0.12), ink: theme.text)
                Text(places.only?.name ?? Place.home.name).titleLettering(26).lineLimit(1).accessibilityAddTraits(.isHeader)
                if measures.isHomeCardTall {
                    Spacer(minLength: 8)
                    aside
                }
            }
            HStack(spacing: 6) { choices }
            if !measures.isHomeCardTall {
                Spacer(minLength: 0)
                aside
            }
        }
        .padding(.horizontal, measures.margin)
        .padding(.top, measures.top + (measures.kind == .phone ? 4 : 10))
        .padding(.bottom, 10)
        // Larger words would push each other out of these lines.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityElement(children: .contain)
        .accessibilitySortPriority(1)
    }

    private var aside: some View {
        HStack(spacing: 8) {
            IconButton(tr("What shall I watch?"), .cards) { places.openDeck() }
            IconButton(tr("Downloads"), .drop) { places.open(.downloads) }
            Logo(height: 22, front: theme.ink, back: theme.muted)
        }
    }

    @ViewBuilder private var choices: some View {
        if let only = places.only {
            HomeChoice(name: tr("Close"), icon: .close, isFirst: true) { places.choose(only: nil) }.accessibilityLabel("Show everything")
            HomeChoice(name: only.name, isLast: true, isOn: true) { places.choose(only: nil) }
        } else {
            HomeChoice(name: HomeKind.series.name, isFirst: true, isLast: true) { places.choose(only: .series) }.accessibilityLabel("Only series")
            HomeChoice(name: HomeKind.films.name, isFirst: true, isLast: true) { places.choose(only: .films) }.accessibilityLabel("Only films")
            HomeChoice(name: Place.discover.name, isFirst: true, isLast: true) { places.openDiscover() }
        }
    }
}

/// One of a few beside each other. The way back and what was chosen have round ends together, and the others each their own.
private struct HomeChoice: View {
    let name: String
    var icon: Icon?
    var isFirst = false
    var isLast = false
    var isOn = false
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let isRound = theme.corner >= 10, inner = min(theme.smallCorner, 10), first = isFirst && isRound ? 19 : inner, last = isLast && isRound ? 19 : inner
        let shape = UnevenRoundedRectangle(topLeadingRadius: first, bottomLeadingRadius: first, bottomTrailingRadius: last, topTrailingRadius: last)
        Button(action: action) {
            Group { if let icon { IconView(icon, size: 17) } else { Text(name).lettering(15, .semibold).lineLimit(1) } }
                .foregroundStyle(isOn ? theme.background : theme.text)
                .padding(.horizontal, icon == nil ? 17 : 12)
                .frame(minHeight: 38)
                .background(isOn ? theme.text : theme.text.opacity(0.08), in: shape)
                .overlay { if !isOn { shape.strokeBorder(theme.text.opacity(0.22), lineWidth: 1) } }
                // Room for a finger.
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}
