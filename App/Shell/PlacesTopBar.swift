import SwiftUI

/// The places in a window with room for them at the top: the account, the places in the middle and PPlay's mark. The pages
/// begin below it and go under its lower edge, so it needs no blur.
struct PlacesTopBar: View {
    @Environment(Look.self) private var look
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Namespace private var pill

    var body: some View {
        let theme = look.theme(tint: look.tint)
        ZStack {
            HStack(spacing: 2) {
                ForEach(Array(Place.inTopBar.enumerated()), id: \.element) { TopButton(place: $1, number: $0 + 1, pill: pill) }
            }
            .animation(Motion.quick(reduced: reducesMotion), value: places.current)
            HStack {
                Group { if places.isAtStart(of: places.current) { AccountMenu(disc: theme.text.opacity(0.12), ink: theme.text) } else { back(theme) } }.besideWindowButtons()
                Spacer(minLength: 0)
                Mark(height: 24, front: theme.ink, back: theme.muted)
            }
        }
        .padding(.horizontal, measures.margin)
        .frame(height: Measures.topBar)
        .padding(.top, measures.safe.top)
        .background {
            ground(theme)
                #if os(macOS)
                .overlay { WindowGrip() }
                #endif
        }
        .background { hiddenShortcuts }
        .environment(\.theme, theme)
        // Like the system's own bars, it stays as it is with larger text, and shows it large when it is held.
        .dynamicTypeSize(.large)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Main")
        .accessibilityAddTraits(.isTabBar)
        .frame(maxHeight: .infinity, alignment: .top)
        .ignoresSafeArea()
    }

    /// The colour at the top of the page below, with a soft lower edge.
    private func ground(_ theme: Theme) -> some View {
        theme.glow.color
            .overlay(alignment: .bottom) {
                LinearGradient(colors: [theme.glow.color, theme.glow.opacity(0).color], startPoint: .top, endPoint: .bottom)
                    .frame(height: Measures.topBarEdge)
                    .offset(y: Measures.topBarEdge)
                    .allowsHitTesting(false)
            }
            .animation(Motion.quick(reduced: reducesMotion), value: theme.glow)
    }

    private func back(_ theme: Theme) -> some View {
        IconButton("Back", .back, size: 26, disc: theme.text.opacity(0.12)) { places.goBack() }
            .keyboardShortcut("[", modifiers: .command)
    }

    /// The places in the menu have keys too, and a menu only knows them while it is open.
    private var hiddenShortcuts: some View {
        ZStack {
            ForEach(Array([Place.addons, .settings].enumerated()), id: \.element) { index, place in
                Button(place.name) { places.choose(place) }
                    .keyboardShortcut(KeyEquivalent(Character("\(Place.inTopBar.count + 1 + index)")), modifiers: .command)
            }
        }
        .opacity(0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct TopButton: View {
    let place: Place
    let number: Int
    let pill: Namespace.ID
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme

    var body: some View {
        let isCurrent = places.current == place
        Button { places.choose(place) } label: {
            Group {
                // As in the bar at the bottom, everyone knows what it is.
                if place == .search { IconView(.search, size: 23) } else { Text(place.name).font(theme.fixedFont(17, .semibold)).lineLimit(1).fixedSize() }
            }
            .foregroundStyle(isCurrent ? theme.background : theme.text)
            .padding(.horizontal, place == .search ? 10 : 18)
            .frame(minWidth: 44, minHeight: 40)
            .background {
                if isCurrent {
                    RoundedRectangle(cornerRadius: min(20, theme.barCorner)).fill(theme.text).matchedGeometryEffect(id: "pill", in: pill)
                }
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .goes(to: place, number: number, isCurrent: isCurrent)
        .accessibilityShowsLargeContentViewer { Label { Text(place.name) } icon: { Image("icon-\(place.icon.rawValue)") } }
    }
}

extension View {
    /// A window that doesn't fill the screen has buttons of its own in this corner. On iPadOS that is so from 26 on.
    @ViewBuilder fileprivate func besideWindowButtons() -> some View {
        #if os(macOS)
        padding(.leading, TitleBar.buttons)
        #else
        if #available(iOS 26, *) { containerCornerOffset(.leading) } else { self }
        #endif
    }
}
