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
    }

    /// So many seconds until the sheet covers everything. It ends for certain, as a spring doesn't: the page is laid out right after it, and
    /// that would hold up the last points of the way.
    nonisolated static let growth = 0.27, covered = 0.29
    static let growing = Animation.timingCurve(0.22, 0.9, 0.3, 1, duration: growth), shrinking = Animation.spring(duration: 0.32, bounce: 0.04)

    private(set) var now: Now?
    @ObservationIgnored private var moving: Task<Void, Never>?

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
        guard now == nil, Self.isWanted else { return show() }
        now = Now(origin: origin, isLarge: false, showsArt: true, isThere: true)
        moving = Task {
            // It has to be on screen in its first place before it can leave it.
            await Self.pause(.milliseconds(20))
            // The bars go over to the page's colour together with it.
            withAnimation(Self.growing) {
                now?.isLarge = true
                Look.shared.tint = origin.tint
            }
            // A picture that stands at the top of the page as well stays all the way.
            if !stays { withAnimation(.easeIn(duration: 0.24)) { now?.showsArt = false } }
            withAnimation(.easeOut(duration: 0.12).delay(0.15)) { now?.showsBlanks = true }
            await Self.pause(.seconds(Self.covered))
            Self.atOnce(show)
            // The page takes a moment to lay out, and until then there is nothing to see of it.
            await Self.pause(.milliseconds(30))
            await Self.quiet()
            withAnimation(.easeOut(duration: 0.2)) { now?.isThere = false }
            await Self.pause(.milliseconds(210))
            now = nil
        }
    }

    /// - Parameters:
    ///   - pulled: where a finger let go of the page.
    ///   - hide: takes the page away. It is called once, whatever happens.
    func close(into origin: PageOrigin, from pulled: PulledPage? = nil, hide: @escaping () -> Void) {
        guard now == nil, Self.isWanted else {
            pulled?.isGone()
            return hide()
        }
        if let pulled { return close(pulled, into: origin, hide: hide) }
        // With the picture from the start, where the page has its own. Without it there would be an empty page for a moment.
        now = Now(origin: origin, isLarge: true, showsArt: true, isThere: false)
        moving = Task {
            await Self.pause(.milliseconds(20))
            withAnimation(.easeOut(duration: 0.1)) { now?.isThere = true }
            await Self.pause(.milliseconds(110))
            Self.atOnce(hide)
            await Self.pause(.milliseconds(30))
            withAnimation(Self.shrinking) { now?.isLarge = false }
            await Self.pause(.milliseconds(330))
            now = nil
        }
    }

    /// It covers nothing but the pulled page, so what is below that is there from the start.
    private func close(_ pulled: PulledPage, into origin: PageOrigin, hide: @escaping () -> Void) {
        now = Now(origin: origin, isLarge: true, showsArt: true, isThere: true, pulled: pulled, showsPage: true)
        moving = Task {
            await Self.pause(.milliseconds(16))
            Self.atOnce(hide)
            await Self.pause(.milliseconds(30))
            pulled.isGone()
            withAnimation(Self.shrinking) { now?.isLarge = false }
            withAnimation(.easeOut(duration: 0.2)) { now?.showsPage = false }
            await Self.pause(.milliseconds(330))
            now = nil
        }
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

/// The sheet in the page's colour, with the picture at its top. It lies over the pages and below the bar.
struct OpeningSheet: View {
    @State private var openings = Openings.shared
    @Environment(Look.self) private var look
    @Environment(\.measures) private var measures

    var body: some View {
        GeometryReader { window in
            if let now = openings.now {
                let whole = window.frame(in: .global), small = now.origin.area, large = now.pulled?.area ?? whole, area = now.isLarge ? large : small
                let theme = look.theme(tint: now.origin.tint), corner = now.isLarge ? now.pulled?.corner ?? 0 : now.origin.corner
                // The picture goes to where the page has its artwork.
                let top = measures.titleArt.offsetBy(dx: whole.minX, dy: whole.minY), art = now.isLarge ? now.pulled?.place(of: top) ?? top : small
                ZStack(alignment: .topLeading) {
                    LinearGradient(colors: [theme.glow.color, theme.background.color, theme.background.color], startPoint: .top, endPoint: .bottom)
                        .frame(width: area.width, height: area.height)
                        .clipShape(RoundedRectangle(cornerRadius: corner))
                        .offset(x: area.minX - whole.minX, y: area.minY - whole.minY)
                    now.origin.art(filling: art.size, corner: now.isLarge && measures.hasTopBar ? theme.cardCorner : corner, anchor: measures.titleAnchor)
                        .opacity(now.showsArt ? 1 : 0)
                        .offset(x: art.minX - whole.minX, y: art.minY - whole.minY)
                    // On an iPhone the artwork is only half of the page.
                    if !measures.hasWideHero {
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
                    if let pulled = now.pulled {
                        pulled.picture
                            .frame(width: pulled.page.width, height: pulled.page.height)
                            .scaleEffect(area.width / pulled.page.width, anchor: .topLeading)
                            .frame(width: area.width, height: area.height, alignment: .topLeading)
                            .clipShape(RoundedRectangle(cornerRadius: corner))
                            .opacity(now.showsPage ? 1 : 0)
                            .offset(x: area.minX - whole.minX, y: area.minY - whole.minY)
                    }
                }
                .opacity(now.isThere ? 1 : 0)
                // A second tap would open a second page.
                .contentShape(Rectangle())
                .id(now.id)
            }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }
}
