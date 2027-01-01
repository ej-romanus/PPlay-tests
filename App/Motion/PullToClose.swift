import SwiftUI

extension View {
    /// Put this on the first thing of a page that scrolls. Pulling the page down with a finger while it is at its top then closes it.
    @ViewBuilder func pullsToClose(_ isOn: Bool, in places: Places) -> some View {
        #if os(iOS)
        background {
            PullToClose(isOn: isOn, before: { places.origin(of: places.current)?.before }, close: { Pulls.shared.close(in: places) }).accessibilityHidden(true)
        }
        #else
        self
        #endif
    }
}

#if os(iOS)
/// The page that is being pulled down. What moves is a picture of it, over one of the page below, so nothing is laid out again
/// and the page itself stays as it is until it closes.
@MainActor @Observable
final class Pulls {
    static let shared = Pulls()

    struct Now {
        let page: UIView
        /// The window as it was before the page came. `nil` for a page that didn't grow out of a picture.
        let before: UIView?
        /// Of the page in the window.
        let area: CGRect
        let finger: CGPoint
        var pull = Pull()
        /// It was let go, and moves by itself.
        var isFree = false
        /// It has nothing to go back into, so it goes away downwards.
        var falls = false

        /// While the finger is where it began, or above that, the page scrolls as usual.
        var isSeen: Bool { pull.distance > 0 || isFree }
    }

    private(set) var now: Now?
    @ObservationIgnored private var going: Task<Void, Never>?
    /// Of every page there is that can be pulled.
    @ObservationIgnored private let finders = NSHashTable<PullFinder>.weakObjects()

    func add(_ finder: PullFinder) { finders.add(finder) }
    func remove(_ finder: PullFinder) { finders.remove(finder) }

    /// The page on top as it is now, so that the way back can take it along from where it stands. `nil` when it can't be had.
    func still() -> PulledPage? {
        guard now == nil else { return nil }
        for finder in finders.allObjects { if let page = finder.still() { return page } }
        return nil
    }

    func begin(_ page: UIView, before: UIView?, area: CGRect, finger: CGPoint) {
        going?.cancel()
        now = Now(page: page, before: before, area: area, finger: finger)
    }

    func move(to distance: Double) { Motion.followed { now?.pull.distance = max(0, distance) } }

    /// Back into its place.
    func letGo() {
        guard now != nil else { return }
        guard now?.isSeen == true else { return now = nil }
        now?.isFree = true
        withAnimation(.spring(duration: 0.32, bounce: 0.12)) { now?.pull.distance = 0 }
        leave(after: .milliseconds(360))
    }

    /// Into the card that it came from, or the ordinary way.
    func close(in places: Places) {
        guard var now else { return places.goBack() }
        now.isFree = true
        self.now = now
        if places.origin(of: places.current) != nil {
            let picture = AnyView(StillPicture(picture: now.page))
            let pulled = PulledPage(page: now.area, area: now.pull.area(of: now.area, finger: now.finger), corner: now.pull.corner, dim: now.pull.dim,
                                    picture: picture) { [weak self] in self?.now = nil }
            return places.goBack(from: pulled)
        }
        Openings.atOnce { places.goBack() }
        going = Task {
            // The page below takes a moment to come.
            do { try await Task.sleep(for: .milliseconds(40)) } catch { return }
            withAnimation(.easeIn(duration: 0.24)) {
                self.now?.falls = true
                self.now?.pull.distance += 280
            }
            leave(after: .milliseconds(260))
        }
    }

    private func leave(after time: Duration) {
        going = Task {
            do { try await Task.sleep(for: time) } catch { return }
            now = nil
        }
    }
}

/// Lies over the pages and below the bar. It has nothing in it until a page is pulled.
struct PulledLayer: View {
    @State private var pulls = Pulls.shared
    @Environment(\.theme) private var theme

    var body: some View {
        GeometryReader { window in
            if let now = pulls.now, now.isSeen { picture(now, window.frame(in: .global).origin) }
        }
        .ignoresSafeArea()
        // Whoever goes on in the meantime does so on the page itself.
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func picture(_ now: Pulls.Now, _ corner: CGPoint) -> some View {
        let area = now.pull.area(of: now.area, finger: now.finger), scale = now.pull.scale
        return ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                theme.background.color
                if let before = now.before { StillPicture(picture: before).frame(width: before.bounds.width, height: before.bounds.height) }
                Color.black.opacity(now.pull.dim)
            }
            .opacity(now.falls ? 0 : 1)
            StillPicture(picture: now.page)
                .frame(width: now.area.width, height: now.area.height)
                .clipShape(RoundedRectangle(cornerRadius: now.pull.corner / scale))
                .scaleEffect(scale, anchor: .topLeading)
                .offset(x: area.minX - corner.x, y: area.minY - corner.y)
                .opacity(now.falls ? 0 : 1)
        }
    }
}

/// What the system took a picture of. It can only be in one place, and goes to the last one that shows it.
struct StillPicture: UIViewRepresentable {
    let picture: UIView

    /// The window as it is on screen now.
    @MainActor static func ofWindow() -> UIView? {
        guard !Device.isTesting, Device.appIsActive else { return nil }
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        return windows.first(where: \.isKeyWindow)?.snapshotView(afterScreenUpdates: false)
    }

    func makeUIView(context: Context) -> UIView {
        let place = UIView()
        place.isUserInteractionEnabled = false
        picture.frame.origin = .zero
        place.addSubview(picture)
        return place
    }

    func updateUIView(_ place: UIView, context: Context) {}
}

/// Finds the scroll view it is in, and goes along with its drags. The page scrolls with the very same drag, so neither gets in the
/// other's way, and what lies under the finger isn't tapped.
private struct PullToClose: UIViewRepresentable {
    let isOn: Bool
    let before: () -> UIView?
    let close: () -> Void

    func makeUIView(context: Context) -> PullFinder { PullFinder() }

    func updateUIView(_ finder: PullFinder, context: Context) { (finder.isOn, finder.before, finder.close) = (isOn, before, close) }

    static func dismantleUIView(_ finder: PullFinder, coordinator: ()) { finder.stop() }
}

final class PullFinder: UIView {
    var isOn = false
    /// What the page came over.
    var before: () -> UIView? = { nil }
    var close: () -> Void = {}
    private weak var page: UIScrollView?
    /// How far the finger had come when the pull began. `nil` while there is none.
    private var start: Double?
    private var isFar = false
    private var lastScroll: ContinuousClock.Instant?
    private var bouncing: Task<Void, Never>?

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
    }

    required init?(coder: NSCoder) { fatalError("Not from a file") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        guard window != nil else { return stop() }
        var above = superview
        while let view = above, !(view is UIScrollView) { above = view.superview }
        guard let found = above as? UIScrollView, found !== page else { return }
        stop()
        page = found
        Pulls.shared.add(self)
        found.panGestureRecognizer.addTarget(self, action: #selector(dragged))
        #if DEBUG
        Showcase.puller = self
        #endif
    }

    func stop() {
        if start != nil { letGo() }
        page?.panGestureRecognizer.removeTarget(self, action: #selector(dragged))
        page = nil
        Pulls.shared.remove(self)
    }

    @objc private func dragged(_ drag: UIPanGestureRecognizer) {
        let way = Double(drag.translation(in: window).y), speed = drag.velocity(in: window)
        switch drag.state {
        case .began:
            // A wheel or a trackpad has no finger on the page.
            guard drag.numberOfTouches == 1, let page else { return }
            let above = page.contentOffset.y + page.adjustedContentInset.top, still = lastScroll.map { $0.duration(to: .now) }
            if Pull.begins(above: above, speed: speed, still: still), begin(at: drag.location(in: nil)) { start = way }
        case .changed:
            if let start { move(to: way - start) }
        case .ended:
            if way <= start ?? .infinity { lastScroll = ContinuousClock.now }
            guard let start else { return }
            end(at: way - start, speed: speed.y)
        case .cancelled, .failed:
            if start != nil { letGo() }
        default: break
        }
    }

    /// - Returns: false if this page can't be pulled now.
    func begin(at finger: CGPoint) -> Bool {
        guard isOn, Openings.isWanted, Openings.shared.now == nil, let stack, let picture = stack.view.snapshotView(afterScreenUpdates: false) else { return false }
        Pulls.shared.begin(picture, before: before(), area: stack.view.convert(stack.view.bounds, to: nil), finger: finger)
        isFar = false
        Feel.ready()
        // The page itself stays at its top meanwhile.
        bouncing?.cancel()
        page?.bounces = false
        return true
    }

    /// The page where it is, for the way back without a finger. What is below it gets a little of the dark that a pull gives it.
    func still() -> PulledPage? {
        guard isOn, window != nil, Openings.isWanted, Openings.shared.isFree, let stack, let picture = stack.view.snapshotView(afterScreenUpdates: false) else { return nil }
        let area = stack.view.convert(stack.view.bounds, to: nil)
        return PulledPage(page: area, area: area, corner: 0, dim: 0.35, picture: AnyView(StillPicture(picture: picture)))
    }

    func move(to distance: Double) {
        Pulls.shared.move(to: distance)
        // A finger that trembles there feels it once.
        let isFar = distance >= (isFar ? Pull.far - 15 : Pull.far)
        if isFar, !self.isFar { Feel.step.play() }
        self.isFar = isFar
    }

    func end(at distance: Double, speed: Double) {
        // Another page can have come over this one meanwhile, and that one isn't to go.
        guard isOn, Pull.closes(distance: distance, speed: speed) else { return letGo() }
        start = nil
        bounceAgain()
        close()
    }

    private func letGo() {
        start = nil
        bounceAgain()
        Pulls.shared.letGo()
    }

    /// Not before the page is back in its place.
    private func bounceAgain() {
        bouncing = Task { [weak page] in
            try? await Task.sleep(for: .milliseconds(400))
            if !Task.isCancelled { page?.bounces = true }
        }
    }

    private var stack: UINavigationController? {
        var next: UIResponder? = self
        while let one = next {
            if let stack = one as? UINavigationController { return stack }
            next = one.next
        }
        return nil
    }
}
#endif
