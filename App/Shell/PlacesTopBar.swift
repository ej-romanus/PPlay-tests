import SwiftUI

/// The places in a window with room for them at the top: the account, the places in the middle and PPlay's mark. The pages
/// begin below it and go under its lower edge, so it needs no blur.
struct PlacesTopBar: View {
    @Environment(Look.self) private var look
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Namespace private var pill
    @ViewersEyes private var eyes

    var body: some View {
        let theme = eyes(look.barTheme)
        ZStack {
            HStack(spacing: measures.window.width < 780 ? 0 : 2) {
                ForEach(Array(TopChoice.all.enumerated()), id: \.element) { TopButton(choice: $1, number: $0 + 1, pill: pill) }
            }
            .animation(Motion.quick(reduced: reducesMotion), value: places.topChoice)
            HStack(spacing: 12) {
                Group { if places.isAtStart(of: places.current) { AccountMenu(disc: theme.faint(0.12), ink: theme.text) } else { back(theme) } }.besideWindowButtons()
                Spacer(minLength: 0)
                HDRPickTopButton()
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
        IconButton(tr("Back"), .back, size: 26, disc: theme.faint(0.12)) { places.goBack() }
            .keyboardShortcut("[", modifiers: .command)
    }

    /// The places in the menu have keys too, and a menu only knows them while it is open.
    private var hiddenShortcuts: some View {
        ZStack {
            ForEach(Array([Place.addons, .settings].enumerated()), id: \.element) { index, place in
                Button(place.name) { places.choose(place) }
                    .keyboardShortcut(KeyEquivalent(Character("\(TopChoice.all.count + 1 + index)")), modifiers: .command)
            }
        }
        .opacity(0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct TopButton: View {
    let choice: TopChoice
    let number: Int
    let pill: Namespace.ID
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let isCurrent = places.topChoice == choice, isSearch = choice == .place(.search), (size, room) = words
        Button { places.choose(choice) } label: {
            Group {
                // As in the bar at the bottom, everyone knows what it is.
                if isSearch { IconView(.search, size: 23) } else { Text(choice.name).font(theme.fixedFont(size, .semibold)).lineLimit(1).fixedSize() }
            }
            .answersKeeping(choice == .place(.library))
            .foregroundStyle(isCurrent ? theme.background : theme.text)
            .padding(.horizontal, isSearch ? min(10, room) : room)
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
        .goes(to: choice.name, number: number, isCurrent: isCurrent)
        .accessibilityShowsLargeContentViewer { Label { Text(choice.name) } icon: { Image("icon-\(choice.icon.rawValue)") } }
    }

    /// The size of the words and the room beside them. A narrow window's own buttons need some of the bar too.
    private var words: (Double, Double) {
        switch measures.window.width {
        case ..<780: (14.5, 6)
        case ..<834: (15.5, 8)
        case ..<930: (17, 12)
        default: (17, 18)
        }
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
