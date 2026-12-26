import SwiftUI

/// The sizes a page is laid out with. They follow from the window, not from the device, because an iPad and a Mac can give
/// the app any window.
struct Measures: Equatable {
    enum Kind {
        /// Everything in one column.
        case phone
        /// Larger pictures.
        case upright
        /// Room for things beside each other.
        case wide
    }

    /// The whole window, with what is under the clock and the home bar.
    var window = CGSize(width: 390, height: 844)
    var safe = EdgeInsets()
    /// How far `safe` was moved down, so that the page begins below the window's own buttons.
    private(set) var buttons = 0.0

    /// From iPadOS 26 on, a window that doesn't fill the screen has buttons of its own at the top left, `corner` large from the
    /// window's edge. The bar at the top has room beside them. A narrow window has not, so there everything begins below them.
    mutating func makeRoom(for corner: CGSize) {
        guard !hasTopBar, corner.width > 0, corner.height > safe.top else { return }
        buttons = corner.height - safe.top
        safe.top = corner.height
    }

    /// The bar at the top, below the clock.
    static let topBar = 54.0
    /// How far its soft lower edge lies over the page.
    static let topBarEdge = 12.0

    var kind: Kind { window.width < 700 ? .phone : window.width >= 1000 && window.width > window.height ? .wide : .upright }

    /// The places stand at the top where there is room for them. An iPhone has them at the bottom, where a thumb reaches them.
    var hasTopBar: Bool { window.width >= 700 && window.height >= 480 }

    /// The page's own size. It begins below the bar at the top, and otherwise goes under the clock.
    var page: Double { window.width }
    var pageHeight: Double { window.height - (hasTopBar ? safe.top + Self.topBar : 0) }
    /// The widest that posters beside each other get.
    var grid: Double { min(hasTopBar ? 1500 : 960, page) }

    /// From the edge to the text, also beside a camera.
    var margin: Double { kind == .wide ? 34 : max(kind == .phone ? 20 : 34, safe.leading, safe.trailing) }
    /// Between the margins.
    var column: Double { page - 2 * margin }

    /// Artwork is wide and the text stands beside its subject, or else it is tall and the text stands below.
    var hasWideHero: Bool { kind == .wide || window.width > window.height }
    var homeHero: Double { hasTopBar ? card(upright: 600, shape: 2.5, least: 440) : hero(phone: 596) }
    var titleHero: Double { hasTopBar ? card(upright: 560, shape: 2.3, least: 470) : hero(phone: 520) }
    /// Between the margins of what lies in the artwork.
    var heroColumn: Double { hasTopBar ? column - 2 * margin : column }

    private func hero(phone: Double) -> Double {
        hasWideHero ? max(window.height * 0.68, min(330, window.height)) : min(phone, window.height * 0.72)
    }

    /// Below the bar at the top the artwork is a card. Home's is a little lower, so that the names in its first row stay in sight.
    private func card(upright: Double, shape: Double, least: Double) -> Double {
        hasWideHero ? max(260, min(max(column / shape, least), pageHeight * 0.68, 760)) : min(upright, pageHeight * 0.55)
    }

    var poster: CGSize { kind == .phone ? CGSize(width: 116, height: 174) : CGSize(width: 148, height: 222) }
    var still: CGSize { kind == .phone ? CGSize(width: 244, height: 137) : CGSize(width: 272, height: 153) }
    var rowHead: Double { kind == .phone ? 20 : 22 }
    /// Between the rows of a page.
    var rowGap: Double { kind == .phone ? 30 : 32 }

    /// Room at the end of a page, so that the bar doesn't cover it.
    var below: Double { hasTopBar ? 40 : 64 + barBelow + 30 }
    /// From the bar to the edge.
    var barBelow: Double { max(14, safe.bottom - 12) }
    /// What a page keeps free at its top: under the clock, or under the edge of the bar there.
    var top: Double { hasTopBar ? Self.topBarEdge : safe.top }
}

extension EnvironmentValues {
    @Entry var measures = Measures()
}

extension View {
    /// Reads the window once for everything inside. The window's outermost view does this.
    func measured() -> some View { modifier(Measured()) }
}

private struct Measured: ViewModifier {
    @State private var measures = Measures()
    @State private var reading: Reading?
    @State private var corner = CGSize.zero

    func body(content: Content) -> some View {
        content
            .safeAreaPadding(.top, measures.buttons)
            .environment(\.measures, measures)
            // With both ends it is as large as the window, also while what is inside is still laid out for a larger one.
            .frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
            .background {
                GeometryReader { window in
                    // The background goes under the clock, so its size is the window's and its insets are the system's.
                    Color.clear.onChange(of: Reading(window), initial: true) { _, new in
                        reading = new
                        measure()
                    }
                }
                .ignoresSafeArea(.keyboard)
            }
            .background { WindowButtons { corner = $0; measure() } }
    }

    private func measure() {
        guard let reading else { return }
        var new = Measures(window: CGSize(width: reading.width, height: reading.height), safe: reading.safe)
        new.makeRoom(for: corner)
        measures = new
    }

    private struct Reading: Equatable {
        var width, height: Double
        var safe: EdgeInsets

        init(_ window: GeometryProxy) {
            safe = window.safeAreaInsets
            width = window.size.width + safe.leading + safe.trailing
            height = window.size.height + safe.top + safe.bottom
        }
    }
}

/// Tells how much of the window's upper left corner its own buttons take, from the window's edge. Only an iPad's windows have them there.
private struct WindowButtons: View {
    let tell: (CGSize) -> Void

    var body: some View {
        #if os(iOS)
        if #available(iOS 26, *), UIDevice.current.userInterfaceIdiom == .pad {
            GeometryReader { window in
                Color.clear.onChange(of: window.containerCornerInsets.topLeading, initial: true) { _, corner in tell(corner) }
            }
            .ignoresSafeArea()
        }
        #endif
    }
}
