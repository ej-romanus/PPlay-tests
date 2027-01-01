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

    /// How large the viewer wants posters, 1 being the usual size.
    var posterScale = 1.0
    /// Not over a film, whose controls have sizes of their own.
    var grows = true

    /// How much larger pictures are in a window that is far larger than a tablet or a small laptop. Otherwise a large display would show more and
    /// more of the same small posters. In steps, so that a window that is being pulled larger isn't laid out anew for every point.
    var growth: Double {
        guard grows, hasTopBar else { return 1 }
        return min(1.6, max(1, (min(window.width / 1400, window.height / 790) * 20).rounded(.down) / 20))
    }
    /// The same for words and icons. They are read from further away, but not from as far as the window is larger.
    var letters: Double { 1 + (growth - 1) / 2 }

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
    var grid: Double { min(hasTopBar ? 1500 * growth : 960, page) }

    /// From the edge to the text, also beside a camera.
    var margin: Double { kind == .wide ? 34 : max(kind == .phone ? 20 : 34, safe.leading, safe.trailing) }
    /// Between the margins.
    var column: Double { page - 2 * margin }

    /// Artwork is wide and the text stands beside its subject, or else it is tall and the text stands below.
    var hasWideHero: Bool { kind == .wide || window.width > window.height }
    /// Home's is a card everywhere. On an upright iPhone it is a tall one, with the words in its middle.
    var homeHero: Double {
        if hasTopBar { return card(upright: 600, shape: 2.17, least: 440 * letters) }
        return hasWideHero ? max(250, window.height * 0.68) : min(homeCard * 1.32, window.height * 0.6, 600)
    }
    /// With a row of stills below it, whose names and how much is left are in sight on a page that was just opened.
    /// - Parameter aboveRow: there is one.
    func homeHero(aboveRow: Bool) -> Double {
        guard aboveRow, hasTopBar, hasWideHero else { return homeHero }
        // The gap above the row, its name and the gap below that, the still, its line, and two lines of words.
        return min(homeHero, max(420, pageHeight - top - 26 - (rowHead * letters + 16 + still.height + (17 + 42) * letters)))
    }
    /// How high Home's picture can be for a card of this height below it to be seen, clear of the bar.
    /// - Parameter head: what stands above the picture where there is no bar at the top.
    func homeRoom(above card: Double, below head: Double) -> Double {
        let top = hasTopBar ? safe.top + Self.topBar + self.top : head, bottom = hasTopBar ? safe.bottom + 24 : Self.bar + barBelow + 16
        return window.height - top - (hasTopBar ? 26 : 22) - card - bottom
    }
    var homeCard: Double { column }
    /// From the card's edge to its words.
    var homeInset: Double { hasTopBar ? 30 : isHomeCardTall ? 14 : 20 }
    /// Its words stand in its middle.
    var isHomeCardTall: Bool { !hasTopBar && !hasWideHero }
    /// With a row of episodes below it, of which at least the upper half is in sight.
    var titleHero: Double { hasTopBar ? card(upright: 560, shape: 2.3, least: 470 * letters, holds: 330) : hero(phone: 520) }
    /// The widest that the title's name and the words below it get in its artwork.
    var heroWords: Double { hasWideHero ? min((460 * letters).rounded(), heroColumn) : heroColumn }
    /// Where that artwork is in the window while the page is at its top.
    var titleArt: CGRect {
        CGRect(x: hasTopBar ? margin : 0, y: hasTopBar ? safe.top + Self.topBar + top : 0, width: hasTopBar ? column : page, height: titleHero)
    }
    /// How high it is where it goes over into the page, behind what comes first below it. `nil` where nearly all of it is seen anyway, or
    /// where it is upright. In a small window the words reach into the middle of the picture, so there it keeps the card and its shade.
    var titleSpread: Double? {
        guard hasTopBar, kind == .wide, column >= 1040, titleHero >= 440 else { return nil }
        let high = min((column * 9 / 16).rounded(.down), titleHero + 190)
        return high >= titleHero + 60 ? high : nil
    }
    /// Where all of it can be seen in the window, between the bars.
    var artRoom: CGRect {
        let first = hasTopBar ? safe.top + Self.topBar + top : safe.top, bottom = window.height - (hasTopBar ? safe.bottom + 20 : Self.bar + barBelow)
        return CGRect(x: hasTopBar ? margin : 0, y: first, width: hasTopBar ? column : page, height: max(1, bottom - first))
    }
    /// The part of the artwork that stays when it is cut. Heads are near its upper edge, so wide artwork only loses something below, where
    /// the shade and the words are.
    var titleAnchor: UnitPoint { hasWideHero ? UnitPoint(x: 0.75, y: 0) : UnitPoint(x: 0.5, y: 0.12) }
    /// Between the margins of what lies in the artwork.
    var heroColumn: Double { hasTopBar ? column - 2 * margin : column }

    private func hero(phone: Double) -> Double {
        hasWideHero ? max(window.height * 0.68, min(330, window.height)) : min(phone, window.height * 0.72)
    }

    /// Below the bar at the top the artwork is a card, low enough that the first row stays in sight.
    /// - Parameter holds: what has to fit into it in the lowest window.
    private func card(upright: Double, shape: Double, least: Double, holds: Double = 260) -> Double {
        hasWideHero ? max(holds, min(max(column / shape, least), pageHeight * 0.68, 760 * growth)) : min(upright * growth, pageHeight * 0.55)
    }

    /// As wide as a design has it, times what the viewer chose, and larger in a very large window.
    private func sized(_ width: Double) -> CGSize {
        let width = (width * posterScale * growth).rounded()
        return CGSize(width: width, height: (width * 1.5).rounded())
    }

    var poster: CGSize {
        switch kind {
        case .phone: sized(116)
        case .upright: sized(148)
        case .wide: sized(166)
        }
    }
    /// The first ones that a search finds.
    var topPoster: CGSize {
        switch kind {
        case .phone: sized(138)
        case .upright: sized(176)
        case .wide: sized(196)
        }
    }
    /// In a row with numbers, which need some of the room.
    var rankedPoster: CGSize {
        switch kind {
        case .phone: sized(106)
        case .upright: sized(136)
        case .wide: sized(150)
        }
    }
    /// A picture that isn't a poster, as large as the window allows.
    func grown(_ width: Double, _ height: Double) -> CGSize { CGSize(width: (width * growth).rounded(), height: (height * growth).rounded()) }

    var still: CGSize { kind == .phone ? CGSize(width: 212, height: 119) : grown(272, 153) }
    /// A card with wide artwork, in a row of those.
    var wideCard: CGSize {
        switch kind {
        case .phone: CGSize(width: 264, height: 149)
        case .upright: grown(324, 182)
        case .wide: grown(364, 205)
        }
    }
    var rowHead: Double { hasTopBar ? 22 : 20 }
    /// Between the rows of a page.
    var rowGap: Double { kind == .phone ? 30 : 32 }

    /// Room at the end of a page, so that the bar doesn't cover it.
    var below: Double { hasTopBar ? 40 : Self.bar + barBelow + 30 }
    /// The bar at the bottom, above the home bar.
    static let bar = 54.0
    /// From the bar's words to the edge.
    var barBelow: Double { max(4, safe.bottom - 8) }
    /// What a page keeps free at its top: under the clock, or under the edge of the bar there.
    var top: Double { hasTopBar ? Self.topBarEdge : safe.top }
}

/// How large the viewer wants the posters in rows and lists.
enum PosterSize: String, CaseIterable, Identifiable {
    case smaller, usual, larger

    var id: Self { self }
    var name: String {
        switch self {
        case .smaller: tr("Smaller")
        case .usual: tr("Usual")
        case .larger: tr("Larger")
        }
    }
    var scale: Double { self == .smaller ? 0.82 : self == .larger ? 1.22 : 1 }
}

extension Measures {
    func with(_ size: PosterSize) -> Measures {
        var measures = self
        measures.posterScale = size.scale
        return measures
    }
}

extension EnvironmentValues {
    @Entry var measures = Measures()
    /// How much larger than usual words and icons are, see `Measures.letters`.
    @Entry var letters = 1.0
}

extension View {
    /// Reads the window once for everything inside. The window's outermost view does this.
    /// - Parameter grows: everything in it is larger in a very large window.
    func measured(grows: Bool = true) -> some View { modifier(Measured(grows: grows)) }
}

private struct Measured: ViewModifier {
    let grows: Bool
    @State private var measures = Measures()
    @State private var reading: Reading?
    @State private var corner = CGSize.zero

    func body(content: Content) -> some View {
        content
            .safeAreaPadding(.top, measures.buttons)
            .environment(\.measures, measures.with(Look.shared.posterSize))
            .environment(\.letters, measures.letters)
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
        new.grows = grows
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
