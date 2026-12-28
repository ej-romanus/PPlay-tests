import Observation
import SwiftUI

/// A pointer that rests on a card gets a larger one with the title's wide artwork, what it is about and its buttons, without
/// opening its page. A finger never sees any of this.
@MainActor @Observable
final class Glances {
    static let shared = Glances()

    static let key = "ShowsGlances"
    static var isWanted: Bool { UserDefaults.standard.object(forKey: key) as? Bool ?? true }

    struct Now: Identifiable {
        var id = UUID()
        var poster: Poster
        /// The card it comes out of.
        var origin: PageOrigin
        /// Opens the title's page in the card's own place.
        var open: (PageOrigin) -> Void
    }

    /// Someone who only passes over a card doesn't want to know more. What is to be shown is asked for a little earlier.
    private static let asks = Duration.milliseconds(250), waits = Duration.milliseconds(400)

    private(set) var now: Now?
    @ObservationIgnored private var resting: (id: String, wait: Task<Void, Never>)?

    /// The pointer came to a card.
    func rest(on poster: Poster, origin: @escaping () -> PageOrigin?, open: @escaping (PageOrigin) -> Void) {
        guard Self.isWanted, now == nil, Openings.shared.now == nil else { return }
        stopWaiting()
        resting = (poster.id, Task { [weak self] in
            do {
                try await Task.sleep(for: Self.asks)
                HomeShelf.shared.tellMore(about: Described(type: poster.type, id: poster.id))
                try await Task.sleep(for: Self.waits)
            } catch { return }
            // The card may have moved on below the pointer, or gone.
            guard let self, now == nil, Openings.shared.now == nil, let origin = origin() else { return }
            now = Now(poster: poster, origin: origin, open: open)
        })
    }

    /// It left the card before anything was shown.
    func leave(_ poster: Poster) { if resting?.id == poster.id { stopWaiting() } }

    func close() {
        stopWaiting()
        if now != nil { now = nil }
    }

    private func stopWaiting() {
        resting?.wait.cancel()
        resting = nil
    }
}

extension View {
    /// Shows more about a title when a pointer rests here.
    /// - Parameter poster: `nil` where there is nothing more to show.
    @ViewBuilder func previews(_ poster: Poster?, origin: @escaping () -> PageOrigin?, open: @escaping (PageOrigin) -> Void) -> some View {
        if let poster {
            onHover { isOn in
                if isOn { Glances.shared.rest(on: poster, origin: origin, open: open) } else { Glances.shared.leave(poster) }
            }
            .onDisappear { Glances.shared.leave(poster) }
        } else {
            self
        }
    }
}

/// Where the preview goes, apart from the view, so that it can be tested.
enum GlancePlace {
    static let edge = 12.0
    /// Its words and buttons, below the artwork.
    static let foot = 148.0

    /// - Parameters:
    ///   - card: what it comes out of.
    ///   - room: what the window has for it, without the bar at its top.
    static func area(over card: CGRect, in room: CGRect) -> CGRect {
        let width = min(max(320, card.width * 1.3), 420, room.width - 2 * edge).rounded(), height = (width * 9 / 16).rounded() + foot
        let x = min(max(card.midX - width / 2, room.minX + edge), room.maxX - edge - width)
        let y = min(max(card.midY - height / 2, room.minY + edge), max(room.minY + edge, room.maxY - edge - height))
        return CGRect(x: x.rounded(), y: y.rounded(), width: width, height: height)
    }
}

/// Lies over the pages. It has nothing in it until a pointer rests on a card.
struct GlanceLayer: View {
    @State private var previews = Glances.shared
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        GeometryReader { window in
            let whole = window.frame(in: .global)
            ZStack(alignment: .topLeading) {
                if let now = previews.now {
                    let card = now.origin.area.offsetBy(dx: -whole.minX, dy: -whole.minY), bar = measures.hasTopBar ? measures.safe.top + Measures.topBar : 0
                    let area = GlancePlace.area(over: card, in: CGRect(x: 0, y: bar, width: whole.width, height: whole.height - bar))
                    PointerWatch(area: area.insetBy(dx: -8, dy: -8)) { Glances.shared.close() }
                    GlanceCard(now: now, size: area.size)
                        .themed(tint: now.origin.tint)
                        .id(now.id)
                        .transition(reducesMotion ? .opacity : .scale(scale: 0.72).combined(with: .opacity))
                        .offset(x: area.minX, y: area.minY)
                }
            }
            .frame(width: whole.width, height: whole.height, alignment: .topLeading)
            .animation(reducesMotion ? Motion.quick(reduced: false) : .spring(duration: 0.28, bounce: 0.12), value: previews.now?.id)
        }
        .ignoresSafeArea()
        // VoiceOver has all of it in the card's menu.
        .accessibilityHidden(true)
    }
}

private struct GlanceCard: View {
    let now: Glances.Now
    let size: CGSize

    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.theme) private var theme

    private var title: TitleRef { TitleRef(now.poster) }
    private var about: About? { core.about.first { $0.id == now.poster.id && $0.type == now.poster.type && $0.state == .ready } }
    private var picture: CGSize { CGSize(width: size.width, height: size.height - GlancePlace.foot) }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: theme.cardCorner)
        VStack(alignment: .leading, spacing: 0) {
            artwork
            VStack(alignment: .leading, spacing: 10) {
                buttons
                Facts(facts: about.map(HomeWords.facts) ?? known, imdb: Rating.imdb(about?.rating)?.value)
                    .foregroundStyle(theme.text)
                if let story = about?.description.flatMap(HomeWords.story) {
                    Text(story).lettering(13).foregroundStyle(theme.muted).lineLimit(2)
                }
            }
            .padding(.horizontal, 16).padding(.top, 14)
            Spacer(minLength: 0)
        }
        .dynamicTypeSize(...DynamicTypeSize.large)
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .background(theme.sheet)
        .clipShape(shape)
        .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
        .background { shape.fill(theme.sheet).shadow(color: .black.opacity(0.55), radius: 26, y: 12) }
        .contentShape(shape)
        .onTapGesture(perform: open)
        .titleMenu(now.poster)
    }

    /// The row's list says this much.
    private var known: [String] { [now.poster.genres.first.map { tr(known: $0) }, now.poster.release.flatMap(HomeWords.year)].compactMap { $0 } }

    /// More about it is on its way.
    private var isAsking: Bool {
        core.about.first { $0.id == now.poster.id && $0.type == now.poster.type }.map { $0.state == .loading || $0.state == .waiting } ?? true
    }

    private var shown: TitleRef {
        var shown = title
        shown.background = about?.background ?? shown.background
        return shown
    }

    private var artwork: some View {
        ZStack(alignment: .bottomLeading) {
            TitlePicture(title: shown, kind: .wide, size: picture, shape: .plain, before: now.origin, writesName: false, isDecided: !isAsking)
            LinearGradient(colors: [.black.opacity(0), .black.opacity(0.7)], startPoint: .top, endPoint: .bottom).frame(height: picture.height * 0.6)
            TitleName(name: now.poster.name, logo: about?.logo ?? now.poster.logo, size: 26, width: (picture.width * 0.62).rounded())
                .foregroundStyle(.white)
                .padding(.horizontal, 16).padding(.bottom, 12)
        }
        .frame(width: picture.width, height: picture.height)
        .clipped()
    }

    private var buttons: some View {
        let isKept = core.saved.contains(now.poster.id)
        return HStack(spacing: 8) {
            if core.givesSources {
                Button(action: play) { Caption(tr("Play"), .play, size: 18) }.buttonStyle(style(.heroMain, padding: 18))
            }
            Button(action: keep) { ChangingIcon(isKept ? .check : .plus, size: 19).frame(minWidth: 38) }
                .buttonStyle(style(.hero, padding: 0))
                .help(isKept ? tr("Remove from library") : tr("Add to library"))
            Spacer(minLength: 0)
            Button("More info", action: open).buttonStyle(style(.hero, padding: 16))
        }
    }

    private func style(_ look: ThemeButtonStyle.Look, padding: Double) -> ThemeButtonStyle {
        ThemeButtonStyle(look: look, height: 38, padding: padding, isPill: true)
    }

    private func play() {
        Glances.shared.close()
        stage.play(title, with: core)
    }

    private func keep() {
        core.send(core.saved.contains(now.poster.id) ? .removeFromLibrary(id: now.poster.id) : .keepTitle(title: Listed(title, shape: now.poster.shape)))
    }

    private func open() {
        let open = now.open, origin = now.origin
        Glances.shared.close()
        open(origin)
    }
}

// MARK: The pointer

#if os(macOS)
/// Tells when the pointer leaves an area of the window, or moves the page below it. Clicks go through.
private struct PointerWatch: NSViewRepresentable {
    let area: CGRect
    let onLeave: () -> Void

    final class Watch: NSView {
        var area = CGRect.zero
        var onLeave: () -> Void = {}
        private var scrolling: Any?

        override var isFlipped: Bool { true }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func updateTrackingAreas() {
            super.updateTrackingAreas()
            trackingAreas.forEach(removeTrackingArea)
            addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
        }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            scrolling.map(NSEvent.removeMonitor)
            scrolling = window == nil ? nil : NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] event in
                self?.onLeave()
                return event
            }
        }

        override func mouseMoved(with event: NSEvent) { if !area.contains(convert(event.locationInWindow, from: nil)) { onLeave() } }
        override func mouseExited(with event: NSEvent) { onLeave() }
    }

    func makeNSView(context: Context) -> Watch { Watch() }

    func updateNSView(_ view: Watch, context: Context) { (view.area, view.onLeave) = (area, onLeave) }

    static func dismantleNSView(_ view: Watch, coordinator: ()) { view.removeFromSuperview() }
}
#else
/// Tells when the pointer leaves an area of the window, or moves the page below it. Touches go through.
private struct PointerWatch: UIViewRepresentable {
    let area: CGRect
    let onLeave: () -> Void

    final class Watch: UIView, UIGestureRecognizerDelegate {
        var area = CGRect.zero
        var onLeave: () -> Void = {}
        private lazy var moves = UIHoverGestureRecognizer(target: self, action: #selector(moved))
        private lazy var scrolls = UIPanGestureRecognizer(target: self, action: #selector(scrolled))

        override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? { nil }

        override func willMove(toWindow new: UIWindow?) {
            super.willMove(toWindow: new)
            // The window's, because what lies over this one gets the pointer otherwise.
            for sign in [moves, scrolls] {
                sign.view?.removeGestureRecognizer(sign)
                (sign.delegate, sign.cancelsTouchesInView) = (self, false)
                new?.addGestureRecognizer(sign)
            }
            // Only a wheel or two fingers on a trackpad.
            (scrolls.allowedScrollTypesMask, scrolls.allowedTouchTypes) = (.all, [])
        }

        func gestureRecognizer(_ one: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

        /// A click ends the hovering too, so the end alone says nothing.
        @objc private func moved() { if moves.state == .changed, !area.contains(moves.location(in: self)) { onLeave() } }
        @objc private func scrolled() { if scrolls.state == .began { onLeave() } }
    }

    func makeUIView(context: Context) -> Watch { Watch() }

    func updateUIView(_ view: Watch, context: Context) { (view.area, view.onLeave) = (area, onLeave) }
}
#endif
