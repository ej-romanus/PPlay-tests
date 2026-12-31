import Observation
import SwiftUI

/// Lets a title's page grow out of the picture that was tapped, and go back into it.
///
/// The system has such a movement too, but from iPadOS 26 on it sometimes leaves a hole where the picture was. In this one the
/// page itself comes and goes in one step below a sheet in its colour, so nothing of the app's moves while it is laid out.
@MainActor @Observable
final class Openings {
    static let shared = Openings()

    struct Now: Identifiable {
        var id = UUID()
        var origin: PageOrigin
        /// It covers the page, rather than only the picture.
        var isLarge: Bool
        /// The picture can be seen on it.
        var showsArt: Bool
        var isThere: Bool
        /// The page was pulled down, and starts from there.
        var pulled: PulledPage?
        /// Its picture is still on it.
        var showsPage = false
        /// What the page has below its artwork is hinted at.
        var showsBlanks = false
        /// The page that opened is there.
        var hasShown = false
        /// The page that closed is gone. Whoever taps now means what is below the sheet.
        var isLeaving = false
    }

    /// So many seconds until the sheet covers everything. It ends for certain, as a spring doesn't: the page is laid out right after it, and
    /// that would hold up the last points of the way.
    nonisolated static let growth = 0.27, covered = 0.29
    static let growing = Animation.timingCurve(0.22, 0.9, 0.3, 1, duration: growth), shrinking = Animation.spring(duration: 0.32, bounce: 0.04)

    private(set) var now: Now?

    /// Nothing moves, or only the end of something that another page may cut short.
    var isFree: Bool { now.map { $0.isLeaving || $0.hasShown && !$0.isThere } ?? true }

    /// Neither for someone who wants less motion, nor while VoiceOver would read what goes away again.
    static var isWanted: Bool {
        #if os(iOS)
        !UIAccessibility.isReduceMotionEnabled && !UIAccessibility.isVoiceOverRunning
        #else
        !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion && !NSWorkspace.shared.isVoiceOverEnabled
        #endif
    }

    /// - Parameters:
    ///   - stays: the page starts with the picture at its top.
    ///   - show: puts the page there. It is called once, whatever happens.
    func open(from origin: PageOrigin, stays: Bool = false, show: @escaping () -> Void) {
        guard isFree, Self.isWanted else { return show() }
        let new = Now(origin: origin, isLarge: false, showsArt: true, isThere: true)
        now = new
        Task {
            // It has to be on screen in its first place before it can leave it.
            await Self.pause(.milliseconds(20))
            // The bars go over to the page's colour together with it.
            withAnimation(Self.growing) {
                now?.isLarge = true
                Look.shared.tint = origin.tint
                Look.shared.isPastGlow = false
            }
            // A picture that stands at the top of the page as well stays all the way.
            if !stays { withAnimation(.easeIn(duration: 0.24)) { now?.showsArt = false } }
            withAnimation(.easeOut(duration: 0.12).delay(0.15)) { now?.showsBlanks = true }
            await Self.pause(.seconds(Self.covered))
            Self.atOnce(show)
            now?.hasShown = true
            // The page takes a moment to lay out, and until then there is nothing to see of it.
            await Self.pause(.milliseconds(30))
            await Self.quiet()
            await fade(new.id, for: 0.2)
        }
    }

    /// - Parameters:
    ///   - pulled: the page as it is, or where a finger let go of it.
    ///   - hide: takes the page away. It is called once, whatever happens.
    func close(into origin: PageOrigin, from pulled: PulledPage? = nil, hide: @escaping () -> Void) {
        guard isFree, Self.isWanted else {
            pulled?.isGone()
            return hide()
        }
        if let pulled { return close(pulled, into: origin, hide: hide) }
        // With the picture from the start, where the page has its own. Without it there would be an empty page for a moment.
        let new = Now(origin: origin, isLarge: true, showsArt: true, isThere: false)
        now = new
        Task {
            await Self.pause(.milliseconds(20))
            withAnimation(.easeOut(duration: 0.1)) { now?.isThere = true }
            await Self.pause(.milliseconds(110))
            Self.atOnce(hide)
            now?.isLeaving = true
            await Self.pause(.milliseconds(30))
            await shrink(new.id)
        }
    }

    /// It covers nothing but the pulled page, so what is below that is there from the start.
    private func close(_ pulled: PulledPage, into origin: PageOrigin, hide: @escaping () -> Void) {
        let new = Now(origin: origin, isLarge: true, showsArt: true, isThere: true, pulled: pulled, showsPage: true)
        now = new
        Task {
            await Self.pause(.milliseconds(16))
            Self.atOnce(hide)
            now?.isLeaving = true
            await Self.pause(.milliseconds(30))
            pulled.isGone()
            await shrink(new.id)
        }
    }

    // From here on another page can have taken its place after every pause.

    /// Into the card, and all the way: a spring is close to its end long before it is there.
    private func shrink(_ id: UUID) async {
        guard now?.id == id else { return }
        withAnimation(Self.shrinking) { now?.isLarge = false }
        withAnimation(.easeOut(duration: 0.2)) { now?.showsPage = false }
        await Self.pause(.milliseconds(400))
        // What the card has over its picture comes back softly.
        await fade(id, for: 0.1)
    }

    private func fade(_ id: UUID, for time: Double) async {
        guard now?.id == id else { return }
        withAnimation(.easeOut(duration: time)) { now?.isThere = false }
        await Self.pause(.seconds(time + 0.01))
        if now?.id == id { now = nil }
    }

    /// Without the movement that pages have of their own.
    static func atOnce(_ change: () -> Void) {
        var plain = Transaction()
        plain.disablesAnimations = true
        withTransaction(plain, change)
    }

    /// Waits until the app has time again, after pages were laid out. It never waits long.
    static func quiet() async {
        for _ in 0..<12 {
            let start = ContinuousClock.now
            await pause(.milliseconds(16))
            if start.duration(to: .now) < .milliseconds(34) { return }
        }
    }

    /// Nothing stops it halfway, as the page would never come.
    private static func pause(_ time: Duration) async { try? await Task.sleep(for: time) }
}

/// How round the sheet is on its way between a card and the page: soon much rounder than either, as the screen's own corners are.
struct SheetCorners: Equatable {
    /// Of the card, on the way, and of the page.
    var small, middle, end: Double

    /// - Parameter part: 0 in the card, 1 as the page. A spring goes a little past both.
    func radius(at part: Double) -> Double {
        let part = min(1, max(0, part))
        return part > 0.94 ? middle + (end - middle) * min(1, (part - 0.94) / 0.06) : small + (middle - small) * min(1, part * 4)
    }
}

private struct SheetCorner: ViewModifier, Animatable {
    let corners: SheetCorners
    var part: Double

    var animatableData: Double {
        get { part }
        set { part = newValue }
    }

    func body(content: Content) -> some View { content.clipShape(RoundedRectangle(cornerRadius: corners.radius(at: part))) }
}

/// The sheet in the page's colour, with the picture at its top. It lies over the pages and below the bar.
struct OpeningSheet: View {
    @State private var openings = Openings.shared
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures
    @Environment(\.displayScale) private var scale
    @ViewersEyes private var eyes

    var body: some View {
        GeometryReader { window in
            if let now = openings.now {
                sheet(now, window.frame(in: .global), eyes(look.theme(tint: now.origin.tint)))
                    .opacity(now.isThere ? 1 : 0)
                    // A second tap would open a second page.
                    .contentShape(Rectangle())
                    .allowsHitTesting(!now.isLeaving)
                    .id(now.id)
            }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }

    private func sheet(_ now: Openings.Now, _ whole: CGRect, _ theme: Theme) -> some View {
        let area = now.isLarge ? now.pulled?.area ?? whole : now.origin.area, end = now.pulled?.corner ?? 0
        let corners = SheetCorners(small: now.origin.corner, middle: max(end, measures.hasTopBar ? 28 : 44), end: end)
        let corner = SheetCorner(corners: corners, part: now.isLarge ? 1 : 0)
        return ZStack(alignment: .topLeading) {
            // What is below a page that was pulled down is dark, and gets its light back on the way.
            if let pulled = now.pulled { Color.black.opacity(now.isLarge ? pulled.dim : 0) }
            LinearGradient(colors: [theme.glow.color, theme.background.color, theme.background.color], startPoint: .top, endPoint: .bottom)
                .frame(width: area.width, height: area.height)
                .modifier(corner)
                .offset(x: area.minX - whole.minX, y: area.minY - whole.minY)
            picture(now, whole, corners, theme)
            // On an iPhone the artwork is only half of the page.
            if !measures.hasWideHero { blanks(now, whole, theme) }
            if let pulled = now.pulled {
                pulled.picture
                    .frame(width: pulled.page.width, height: pulled.page.height)
                    .scaleEffect(area.width / pulled.page.width, anchor: .topLeading)
                    .frame(width: area.width, height: area.height, alignment: .topLeading)
                    .modifier(corner)
                    .opacity(now.showsPage ? 1 : 0)
                    .offset(x: area.minX - whole.minX, y: area.minY - whole.minY)
            }
        }
    }

    /// It goes to where the page has its artwork, and takes on what the page lays over that, so that nothing changes when the page takes over.
    private func picture(_ now: Openings.Now, _ whole: CGRect, _ corners: SheetCorners, _ theme: Theme) -> some View {
        let spread = theme.meltsArt ? measures.titleSpread : nil
        var top = measures.titleArt.offsetBy(dx: whole.minX, dy: whole.minY)
        if let spread { top.size.height = spread }
        let art = now.isLarge ? now.pulled?.place(of: top) ?? top : now.origin.area
        // Between the margins it is a card on the sheet. Elsewhere it is as wide as the sheet, and as round.
        let own = measures.hasTopBar ? SheetCorners(small: corners.small, middle: theme.cardCorner, end: theme.cardCorner) : corners
        return ZStack {
            now.origin.art(filling: art.size, anchor: measures.titleAnchor)
            if let address = upright(now.origin) {
                PageArt(address: address, cut: measures.titleCut(theme, scale: scale), size: art.size).opacity(now.isLarge ? 1 : 0)
            }
            if spread == nil {
                let fades = shades(theme)
                ForEach(fades.indices, id: \.self) { fades[$0].gradient }.opacity(now.isLarge ? 1 : 0)
            }
        }
        .frame(width: art.width, height: art.height)
        .modifier(SheetCorner(corners: own, part: now.isLarge ? 1 : 0))
        .melts(now.isLarge, if: spread != nil)
        .opacity(now.showsArt ? 1 : 0)
        .offset(x: art.minX - whole.minX, y: art.minY - whole.minY)
    }

    /// The same that `Hero` has.
    private func shades(_ theme: Theme) -> [Theme.Fade] {
        measures.hasTopBar ? theme.cardFades(isWide: measures.hasWideHero) : measures.hasWideHero ? theme.heroWideFades : [theme.heroFade]
    }

    /// Where the page has an upright part of the artwork, and what was tapped a wide one, both would be seen in two sizes.
    private func upright(_ origin: PageOrigin) -> URL? {
        !measures.hasWideHero && origin.isStill && origin.area.width > origin.area.height ? origin.title?.background : nil
    }

    private func blanks(_ now: Openings.Now, _ whole: CGRect, _ theme: Theme) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            TitleBlank(height: 54)
            TitleBlank(height: 14)
            TitleBlank(width: 180, height: 14)
        }
        .padding(.horizontal, measures.margin)
        .frame(width: whole.width)
        .environment(\.theme, theme)
        .opacity(now.showsBlanks ? 1 : 0)
        .offset(y: measures.titleArt.maxY + 18)
    }
}

/// The artwork as the page itself has it. Until that is there, there is nothing.
private struct PageArt: View {
    let address: URL
    let cut: Cut
    let size: CGSize
    @State private var picture: CGImage?

    var body: some View {
        ZStack {
            if let picture {
                Image(decorative: picture, scale: 1).resizable().scaledToFill()
                    .frame(width: size.width, height: size.height, alignment: .top)
                    .clipped()
                    .accessibilityIgnoresInvertColors()
                    .transition(.opacity)
            }
        }
        .frame(width: size.width, height: size.height)
        .task {
            let found = await Pictures.shared.picture(address, cut)
            withAnimation(Motion.fade) { picture = found }
        }
    }
}
