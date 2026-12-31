import CoreText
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
    /// Follows the page with a movement of its own, as pages come and go without any.
    @State private var isAtStart = true
    /// Where the round button begins.
    @State private var corner = 0.0

    /// What a window's own buttons take beside the margin.
    private var lead: Double {
        #if os(macOS)
        TitleBar.buttons
        #else
        corner == 0 ? 0 : max(0, corner + 2 - measures.margin)
        #endif
    }

    var body: some View {
        let theme = eyes(look.barTheme)
        let form = TopForm.fitting(width: measures.window.width - 2 * measures.margin, lead: lead,
                                   names: TopForm.widths(TopChoice.all.filter { $0 != .place(.search) }.map(\.name), theme))
        ZStack {
            HStack(spacing: form.spacing) {
                ForEach(Array(TopChoice.all.enumerated()), id: \.element) { TopButton(choice: $1, number: $0 + 1, form: form, pill: pill) }
            }
            .animation(Motion.bar(reduced: reducesMotion), value: places.topChoice)
            HStack(spacing: 12) {
                corner(theme)
                    .onGeometryChange(for: Double.self) { $0.frame(in: .global).minX.rounded() } action: { corner = $0 }
                    .besideWindowButtons()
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
        .onChange(of: places.isAtStart(of: places.current), initial: true) { was, isNow in
            if was == isNow { isAtStart = isNow } else { withAnimation(Motion.fade) { isAtStart = isNow } }
        }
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
        let tone = look.isPastGlow && look.barTone == nil ? theme.background : theme.glow
        return tone.color
            .overlay(alignment: .bottom) {
                LinearGradient(colors: [tone.color, tone.opacity(0).color], startPoint: .top, endPoint: .bottom)
                    .frame(height: Measures.topBarEdge)
                    .offset(y: Measures.topBarEdge)
                    .allowsHitTesting(false)
            }
            .animation(Motion.fade, value: tone)
    }

    /// The account, or the way back from a page. The disc behind them stays, and only what is on it changes.
    private func corner(_ theme: Theme) -> some View {
        let change = reducesMotion ? AnyTransition.opacity : .scale(scale: 0.7).combined(with: .opacity)
        return ZStack {
            if isAtStart {
                AccountMenu(disc: .black.opacity(0), ink: theme.text).transition(change)
            } else {
                IconButton(tr("Back"), .back, size: 26) { places.goBack() }
                    .keyboardShortcut("[", modifiers: .command)
                    .foregroundStyle(theme.text)
                    .transition(change)
            }
        }
        .frame(width: 44, height: 44)
        .background { Circle().fill(theme.faint(0.12)).padding(2) }
        // Its disc begins at the margin.
        .padding(.leading, -2)
    }

    /// The places in the menu have keys too, and a menu only knows them while it is open.
    private var hiddenShortcuts: some View {
        ZStack {
            ForEach(Array([Place.addons, .settings].enumerated()), id: \.element) { index, place in
                Button(place.name) { places.choose(place) }
                    .keyboardShortcut(KeyEquivalent(Character("\(TopChoice.all.count + 1 + index)")), modifiers: .command)
            }
        }
        .hiddenKeys()
    }
}

private struct TopButton: View {
    let choice: TopChoice
    let number: Int
    let form: TopForm
    let pill: Namespace.ID
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme

    var body: some View {
        let isCurrent = places.topChoice == choice, isSearch = choice == .place(.search)
        Button { places.choose(choice) } label: {
            Group {
                // As in the bar at the bottom, everyone knows what it is.
                if isSearch { IconView(.search, size: TopForm.search) } else if form.hasIcons, !isCurrent { IconView(choice.icon, size: TopForm.icon) } else { Text(choice.name).font(theme.fixedFont(form.size, .semibold)).lineLimit(1).fixedSize() }
            }
            .answersKeeping(choice == .place(.library))
            .foregroundStyle(isCurrent ? theme.background : theme.text)
            .padding(.horizontal, isSearch ? min(10, form.room) : form.room)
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
}

/// How the places are written, so that they never lie on what is beside them.
struct TopForm: Equatable {
    var size: Double
    /// On each side of a word.
    var room: Double
    var spacing: Double
    /// Only the current place has its word, and the others are icons.
    var hasIcons = false

    /// The best looking first. The last one is taken if nothing fits.
    static let all = [TopForm(size: 17, room: 18, spacing: 2), TopForm(size: 17, room: 12, spacing: 2), TopForm(size: 15.5, room: 8, spacing: 2),
                      TopForm(size: 14.5, room: 6, spacing: 0), TopForm(size: 15.5, room: 8, spacing: 0, hasIcons: true)]
    static let search = 23.0, icon = 22.0

    /// Of the round button in the corner, with what has to stay free beside it.
    static let corner = 46.0 + 10

    /// - Parameters:
    ///   - width: of the bar without its margins, and `lead` is what a window's own buttons take of it.
    ///   - names: how wide the places' words are in letters of one point. The search has an icon.
    static func fitting(width: Double, lead: Double, names: [Double]) -> TopForm {
        // The row stands in the middle, so what is kept free on one side is on the other too.
        all.first { $0.row(names) <= width - 2 * (lead + corner) } ?? all[all.count - 1]
    }

    func row(_ names: [Double]) -> Double {
        func button(_ inside: Double, _ room: Double) -> Double { max(44, inside + 2 * room) }
        let search = button(Self.search, min(10, room)), gaps = Double(names.count) * spacing
        guard hasIcons else { return search + gaps + names.map { button($0 * size, room) }.reduce(0, +) }
        // As if the longest were the current one, or the form could change with the place.
        return search + gaps + button((names.max() ?? 0) * size, room) + Double(max(0, names.count - 1)) * button(Self.icon, room)
    }

    /// Measured once for each font and language.
    @MainActor static func widths(_ names: [String], _ theme: Theme) -> [Double] {
        let font = "\(theme.lettering.family)-SemiBold", key = [font] + names
        if let known = measured[key] { return known }
        let letters = CTFontCreateWithName(font as CFString, 100, nil)
        let widths = names.map { name in
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: name, attributes: [NSAttributedString.Key(kCTFontAttributeName as String): letters]))
            return CTLineGetTypographicBounds(line, nil, nil, nil) / 100
        }
        measured[key] = widths
        return widths
    }

    @MainActor private static var measured: [[String]: [Double]] = [:]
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
