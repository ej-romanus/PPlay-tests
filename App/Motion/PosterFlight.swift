import SwiftUI

/// The way of a poster into the library: a short arc, on which it gets as small as the icon there. Apart from the view, so that it can be tested.
struct FlightArc: Equatable {
    /// The middles of where it starts and where it ends.
    let from, to: CGPoint
    /// Its size at the end, 1 being that at the start.
    let last: Double
    /// The arc bends towards this.
    private let bend: CGPoint

    init(from start: CGRect, to end: CGRect) {
        from = CGPoint(x: start.midX, y: start.midY)
        to = CGPoint(x: end.midX, y: end.midY)
        let high: Double = max(1, start.height)
        last = min(1, 26 / high)
        // Down to the bar it goes up a little first, as if it was thrown. Up to the bar it turns towards it early.
        let across: Double = to.x - from.x, down: Double = to.y - from.y
        let rise: Double = min(80, (across * across + down * down).squareRoot() * 0.2)
        bend = CGPoint(x: from.x + across * 0.45, y: down < 0 ? to.y : from.y - rise)
    }

    /// - Parameter part: of the way, from 0 to 1.
    func middle(at part: Double) -> CGPoint {
        CGPoint(x: Self.between(from.x, bend.x, to.x, part), y: Self.between(from.y, bend.y, to.y, part))
    }

    private static func between(_ first: Double, _ bend: Double, _ last: Double, _ part: Double) -> Double {
        let start = first + (bend - first) * part, end = bend + (last - bend) * part
        return start + (end - start) * part
    }

    func scale(at part: Double) -> Double { 1 + (last - 1) * part }

    /// It goes into the icon rather than onto it.
    func opacity(at part: Double) -> Double { part < 0.8 ? 1 : max(0, 1 - (part - 0.8) * 4) }

    /// The poster as it starts, in the middle of a picture that can be much larger and partly out of sight.
    static func start(in area: CGRect, poster: CGSize, window: CGRect) -> CGRect {
        let seen = area.intersection(window), around = seen.isNull || seen.isEmpty ? area : seen
        let height: Double = max(1, min(poster.height, around.height)), width: Double = height * poster.width / max(1, poster.height)
        return CGRect(x: around.midX - width / 2, y: around.midY - height / 2, width: width, height: height)
    }
}

/// Lies over everything in the window, also the bar. It has nothing in it until a title is kept.
struct FlightLayer: View {
    @State private var keeping = Keeping.shared

    var body: some View {
        GeometryReader { window in
            if let flight = keeping.flight { FlyingPoster(flight: flight, window: window.frame(in: .global)).id(flight.id) }
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct FlyingPoster: View {
    let flight: Keeping.Flight
    let window: CGRect
    @State private var isThere = false
    @State private var part = 0.0
    @Environment(\.measures) private var measures

    var body: some View {
        let start = FlightArc.start(in: flight.start, poster: measures.poster, window: window)
        // In the size of the rows, which is mostly there already.
        TitlePicture(title: flight.title, size: measures.poster)
            .scaleEffect(start.height / max(1, measures.poster.height) * (isThere ? 1 : 0.92))
            .opacity(isThere ? 1 : 0)
            .modifier(AlongArc(part: part, arc: FlightArc(from: start, to: flight.end), corner: window.origin))
            .task {
                withAnimation(.easeOut(duration: 0.12)) { isThere = true }
                try? await Task.sleep(for: .milliseconds(80))
                withAnimation(.timingCurve(0.4, 0, 0.75, 0.75, duration: 0.44)) { part = 1 }
                try? await Task.sleep(for: .milliseconds(430))
                Keeping.shared.arrived(flight.id)
            }
    }
}

private struct AlongArc: ViewModifier, Animatable {
    var part: Double
    let arc: FlightArc
    /// The window's own, because the arc is in the coordinates of the screen's.
    let corner: CGPoint

    var animatableData: Double {
        get { part }
        set { part = newValue }
    }

    func body(content: Content) -> some View {
        let middle = arc.middle(at: part)
        content
            .scaleEffect(arc.scale(at: part))
            .opacity(arc.opacity(at: part))
            .position(x: middle.x - corner.x, y: middle.y - corner.y)
    }
}
