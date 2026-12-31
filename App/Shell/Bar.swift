import SwiftUI

extension Place {
    var name: String {
        switch self {
        case .home: tr("Home")
        case .search: tr("Search")
        case .discover: tr("Discover")
        case .library: tr("Library")
        case .calendar: tr("Calendar")
        case .addons: tr("Add-ons")
        case .settings: tr("Settings")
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

extension TopChoice {
    var name: String {
        switch self {
        case .place(let place): place.name
        case .only(let kind): kind.name
        }
    }

    var icon: Icon {
        switch self {
        case .place(let place): place.icon
        case .only(let kind): kind == .films ? .film : .tv
        }
    }
}

/// The places on an iPhone and in a small window, from edge to edge, in one solid colour.
struct Bar: View {
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures
    @Environment(Places.self) private var places
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Namespace private var pill
    @ViewersEyes private var eyes

    var body: some View {
        let theme = eyes(look.barTheme)
        HStack(spacing: 0) {
            ForEach(Array(Place.inBottomBar.enumerated()), id: \.element) { BarButton(place: $1, number: $0 + 1, pill: pill) }
        }
        // The mark goes along to the place that is chosen, as in the bar at the top.
        .animation(Motion.bar(reduced: reducesMotion), value: places.current)
        .frame(maxWidth: 520)
        .frame(height: Measures.bar)
        .padding(.horizontal, 8)
        .padding(.bottom, measures.barBelow)
        .frame(maxWidth: .infinity)
        .background { theme.background.color.animation(Motion.fade, value: theme.background) }
        .overlay(alignment: .top) { theme.line.color.frame(height: 0.5).accessibilityHidden(true) }
        .background { FindKey().hiddenKeys() }
        .environment(\.theme, theme)
        // Like the system's own bars, it stays as it is with larger text, and shows it large when it is held.
        .dynamicTypeSize(.large)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Main")
        .accessibilityAddTraits(.isTabBar)
        .frame(maxHeight: .infinity, alignment: .bottom)
        // Also of the keyboard, which covers the bar.
        .ignoresSafeArea()
    }
}

private struct BarButton: View {
    let place: Place
    let number: Int
    let pill: Namespace.ID
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme

    var body: some View {
        let isCurrent = places.current == place
        Button { places.choose(place) } label: {
            VStack(spacing: 3) {
                IconView(place.icon, size: 24)
                    .hops(when: isCurrent) { !$0 && $1 }
                    .answersKeeping(place == .library)
                    .frame(width: 54, height: 28)
                    .background {
                        if isCurrent {
                            RoundedRectangle(cornerRadius: min(14, theme.barCorner)).fill(theme.faint(0.14)).matchedGeometryEffect(id: "pill", in: pill)
                        }
                    }
                Text(place.name).font(theme.fixedFont(11, .semibold)).lineLimit(1)
            }
            .foregroundStyle(isCurrent ? theme.text : theme.muted)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .goes(to: place.name, number: number, isCurrent: isCurrent)
        .accessibilityShowsLargeContentViewer { Label { Text(place.name) } icon: { Image("icon-\(place.icon.rawValue)") } }
    }
}

/// ⌘F on an iPad. On a Mac the menu has it.
struct FindKey: View {
    @Environment(Places.self) private var places

    var body: some View {
        #if os(iOS)
        Button("Find…") { places.find() }.keyboardShortcut("f", modifiers: .command)
        #endif
    }
}

extension View {
    /// For keys that nothing on screen has.
    func hiddenKeys() -> some View { opacity(0).allowsHitTesting(false).accessibilityHidden(true) }

    /// What the bars have for the library: posters fly to it, and it jumps when one arrives.
    @ViewBuilder func answersKeeping(_ isLibrary: Bool) -> some View {
        if isLibrary { tellsPlace().environment(\.cardPlace, Keeping.shared.library).hops(when: Keeping.shared.arrivals) } else { self }
    }

    /// What every button to a place has, in both bars.
    func goes(to name: String, number: Int, isCurrent: Bool) -> some View {
        keyboardShortcut(KeyEquivalent(Character("\(number)")), modifiers: .command)
            .accessibilityLabel(name)
            .accessibilityAddTraits(isCurrent ? .isSelected : [])
    }
}
