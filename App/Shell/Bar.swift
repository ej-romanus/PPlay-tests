import SwiftUI

extension Place {
    var name: String {
        switch self {
        case .home: "Home"
        case .search: "Search"
        case .discover: "Discover"
        case .library: "Library"
        case .calendar: "Calendar"
        case .addons: "Add-ons"
        case .settings: "Settings"
        }
    }

    var icon: Icon {
        switch self {
        case .home: .home
        case .search: .search
        case .discover: .film
        case .library: .library
        case .calendar: .calendar
        case .addons: .puzzle
        case .settings: .gear
        }
    }
}

/// The places on an iPhone and in a small window, with Search apart. It floats over the page, in one solid colour.
struct Bar: View {
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures

    var body: some View {
        let theme = look.theme(tint: look.tint), shape = RoundedRectangle(cornerRadius: theme.barCorner)
        let shown = Place.inBottomBar
        HStack(spacing: 10) {
            HStack(spacing: 0) {
                ForEach(Array(shown.enumerated()), id: \.element) { BarButton(place: $1, number: $0 + 1) }
            }
            .padding(6)
            .frame(height: 64)
            .background(theme.bar, in: shape)
            .overlay { shape.strokeBorder(theme.line, lineWidth: 1).allowsHitTesting(false) }
            SearchButton(number: shown.count + 1)
        }
        .environment(\.theme, theme)
        // Like the system's own bars, it stays as it is with larger text, and shows it large when it is held.
        .dynamicTypeSize(.large)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Main")
        .accessibilityAddTraits(.isTabBar)
        .frame(maxWidth: 520)
        .padding(.horizontal, 14)
        .padding(.bottom, measures.barBelow)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
        // Also of the keyboard, which covers the bar.
        .ignoresSafeArea(edges: .bottom)
    }
}

private struct BarButton: View {
    let place: Place
    let number: Int
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme

    var body: some View {
        let isCurrent = places.current == place
        Button { places.choose(place) } label: {
            VStack(spacing: 3) {
                IconView(place.icon, size: 23)
                Text(place.name).font(theme.fixedFont(11, .semibold)).lineLimit(1)
            }
            .foregroundStyle(isCurrent ? theme.ink : theme.muted)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background { if isCurrent { RoundedRectangle(cornerRadius: min(26, theme.barCorner)).fill(theme.selected) } }
        }
        .buttonStyle(.press)
        .goes(to: place, number: number, isCurrent: isCurrent)
        .accessibilityShowsLargeContentViewer { Label { Text(place.name) } icon: { Image("icon-\(place.icon.rawValue)") } }
    }
}

/// Beside the bar, and as high as it is.
private struct SearchButton: View {
    let number: Int
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme

    var body: some View {
        let isCurrent = places.current == .search, shape = RoundedRectangle(cornerRadius: theme.barCorner)
        Button { places.choose(.search) } label: {
            IconView(.search, size: 25)
                .foregroundStyle(isCurrent ? theme.ink : theme.muted)
                .frame(width: 64, height: 64)
                .background(isCurrent ? theme.selected : theme.bar, in: shape)
                .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
        }
        .buttonStyle(.press)
        .goes(to: .search, number: number, isCurrent: isCurrent)
        .accessibilityShowsLargeContentViewer { Label { Text(Place.search.name) } icon: { Image("icon-search") } }
    }
}

extension View {
    /// What every button to a place has, in both bars.
    func goes(to place: Place, number: Int, isCurrent: Bool) -> some View {
        keyboardShortcut(KeyEquivalent(Character("\(number)")), modifiers: .command)
            .accessibilityLabel(place.name)
            .accessibilityAddTraits(isCurrent ? .isSelected : [])
    }
}
