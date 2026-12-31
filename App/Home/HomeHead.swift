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
                AccountMenu(size: 34, disc: theme.faint(0.12), ink: theme.text)
                let name = places.only?.name ?? Place.home.name
                Text(name).titleLettering(26, for: name).lineLimit(1).accessibilityAddTraits(.isHeader)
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
        HStack(spacing: 13) {
            // Both have air of their own around them, and the mark has none.
            HStack(spacing: 0) {
                IconButton(tr("What shall I watch?"), .cards) { places.openDeck() }
                IconButton(tr("Downloads"), .drop) { places.open(.downloads) }
            }
            Logo(height: 22, front: theme.ink, back: theme.muted)
        }
    }

    @ViewBuilder private var choices: some View {
        if let only = places.only {
            // The way back and what was chosen have round ends together.
            let inner = min(theme.smallCorner, 10)
            Chip(text: "", isOn: false, icon: .close, trailing: inner) { places.choose(only: nil) }.accessibilityLabel("Show everything")
            Chip(text: only.name, isOn: true, leading: inner) { places.choose(only: nil) }
        } else {
            Chip(text: HomeKind.series.name, isOn: false) { places.choose(only: .series) }.accessibilityLabel("Only series")
            Chip(text: HomeKind.films.name, isOn: false) { places.choose(only: .films) }.accessibilityLabel("Only films")
            Chip(text: Place.discover.name, isOn: false) { places.openDiscover() }
        }
    }
}
