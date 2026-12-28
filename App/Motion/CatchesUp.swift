import SwiftUI

extension EnvironmentValues {
    /// A film lies over this page, so nobody sees what changes on it.
    @Entry var isUnderFilm = false
}

/// Where the lines that say how far someone is were when they were last seen.
struct LinesSeen {
    @MainActor static var shared = LinesSeen()

    private var parts: [String: Double] = [:]

    /// What a line starts from. One that nobody has seen yet doesn't move.
    func start(of line: String, now part: Double) -> Double { parts[line] ?? part }

    mutating func saw(_ line: String, at part: Double) { parts[line] = part }
}

/// Shows a value as it was for as long as a film lies over the page, and goes over to what it is now once it can be seen again.
/// What changes on an open page changes at once.
struct CatchesUp<Value: Equatable, Content: View>: View {
    let value: Value
    /// `nil` for the value itself.
    var start: Value?
    let motion: Animation
    var isSeen: (Value) -> Void = { _ in }
    @ViewBuilder let content: (Value) -> Content

    @State private var shown: Value?
    /// From then on nothing lies over it any more.
    @State private var free: ContinuousClock.Instant?
    @Environment(\.isUnderFilm) private var isUnderFilm
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private struct Now: Equatable {
        var value: Value
        var isUnderFilm: Bool
    }

    var body: some View {
        content(shown ?? start ?? value)
            .task(id: Now(value: value, isUnderFilm: isUnderFilm)) { await catchUp() }
            .onDisappear { free = nil }
    }

    private func catchUp() async {
        if shown == nil { shown = start ?? value }
        if isUnderFilm { return free = nil }
        // The film takes a moment to go, and so does a page above this one.
        let end = free ?? ContinuousClock.now + .milliseconds(450)
        free = end
        if shown != value {
            do { try await Task.sleep(until: end, clock: .continuous) } catch { return }
            withAnimation(reducesMotion ? .easeOut(duration: 0.2) : motion) { shown = value }
        }
        isSeen(value)
    }
}

/// How far someone is, in a line that moves on from where it was last seen.
struct MovingLine<Line: View>: View {
    /// The title and its video, and the place where the line stands. Another episode has another line.
    let id: String
    let part: Double
    @ViewBuilder let line: (Double) -> Line

    var body: some View {
        CatchesUp(value: part, start: LinesSeen.shared.start(of: id, now: part), motion: .spring(duration: 0.55, bounce: 0),
                  isSeen: { LinesSeen.shared.saw(id, at: $0) }, content: line)
            .id(id)
    }
}

/// The part of a line that is filled. It is as wide as the whole line and made smaller, so that nothing is laid out again while it moves.
struct FilledPart: View {
    let part: Double
    let width: Double
    let tone: Tone

    var body: some View {
        // Never so short that nobody sees it.
        let least: Double = 6 / max(6, width), size: Double = min(1, max(least, part))
        RoundedRectangle(cornerRadius: 2).fill(tone)
            .frame(width: width)
            .scaleEffect(x: size, anchor: .leading)
    }
}

/// A check that jumps into its place when something was watched to its end.
struct DoneCheck<Check: View>: View {
    let isDone: Bool
    @ViewBuilder let check: Check

    static var motion: Animation { .spring(duration: 0.36, bounce: 0.45) }
    static func coming(reduced: Bool) -> AnyTransition { reduced ? .opacity : .scale(scale: 0.3).combined(with: .opacity) }

    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        CatchesUp(value: isDone, motion: Self.motion, content: { isDone in
            ZStack { if isDone { check.transition(Self.coming(reduced: reducesMotion)) } }
        })
    }
}
