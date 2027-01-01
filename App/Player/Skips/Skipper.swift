import Foundation
import Observation

/// Knows which part of the film can be left out now, and leaves it out by itself where the viewer wants that. It never moves
/// the film: it says where to. Main thread only.
@Observable
final class Skipper {
    enum Offer: Equatable {
        case skip(SkipPart)
        /// It was just skipped without being asked, or because a list said so that may be wrong.
        case back(SkipPart)
    }

    /// A part that was just left out.
    private struct Jump {
        var part: SkipPart
        /// Where the film goes on.
        var goal: TimeInterval
        /// Where it was before, when a viewer did it.
        var from: TimeInterval?
    }

    /// What the button does now.
    private(set) var offer: Offer?
    /// The button is there while the controls are hidden too.
    private(set) var standsAlone = false
    /// An opening follows the recap at once, and goes with it.
    private(set) var takesOpening = false

    /// What can be skipped, which the timeline marks too.
    private(set) var parts: [SkipPart] = []
    @ObservationIgnored private var length: TimeInterval = 0
    @ObservationIgnored private var isSeries = false
    @ObservationIgnored private let choice: (SkipKind) -> SkipChoice
    /// Those that were skipped by themselves. A viewer who goes back to one wants to see it.
    @ObservationIgnored private var done: [SkipPart] = []
    /// When the button came, in the film's time.
    @ObservationIgnored private var since: TimeInterval = 0
    @ObservationIgnored private var jump: Jump?
    @ObservationIgnored private var time: TimeInterval = 0

    /// A film lands a little before the place that it was sent to, rather than after it.
    private static let landing: TimeInterval = 8
    static let briefly: TimeInterval = 3, undo: TimeInterval = 6
    /// Too little is left of a part then.
    private static let least: TimeInterval = 2

    init(choice: @escaping (SkipKind) -> SkipChoice = PlaybackSettings.choice) { self.choice = choice }

    func knows(_ parts: [SkipPart], length: TimeInterval, isSeries: Bool) {
        if parts != self.parts { self.parts = parts }
        (self.length, self.isSeries) = (length, isSeries)
    }

    /// Call it whenever the picture is somewhere else.
    /// - Parameter isWatching: it plays, and nobody is doing anything with it.
    /// - Returns: where to go, for a part that is skipped at once.
    func moved(to time: TimeInterval, isWatching: Bool) -> TimeInterval? {
        self.time = time
        if let jump, time < jump.goal - Self.landing || time > jump.goal + Self.undo { self.jump = nil }
        // What was just left out isn't offered once more for the moment before its end.
        let here = parts.filter { part in
            time >= part.start && time < part.end - Self.least && isOffered(part) && !(jump.map { part.end <= $0.goal } ?? false)
        }
        if isWatching, let part = here.first(where: { choice($0.kind) == .atOnce && isSureToSkip($0) }) {
            let next = opening(after: part).flatMap { isSureToSkip($0) ? $0 : nil }, goal = next?.end ?? part.end
            done.append(part)
            if let next { done.append(next) }
            jump = Jump(part: part, goal: goal)
            set(.back(part), alone: true)
            return goal
        }
        if case .back = offer, jump != nil { return nil }
        guard let part = here.first else {
            set(nil, alone: false)
            return nil
        }
        let takesBoth = opening(after: part) != nil
        if takesBoth != takesOpening { takesOpening = takesBoth }
        // Its times can still change a little. A viewer who goes back to its start sees the button again.
        if case .skip(let last) = offer, last.kind == part.kind { since = min(since, time) } else { since = time }
        let choice = choice(part.kind)
        set(.skip(part), alone: choice != .brief || time - since < Self.briefly)
        return nil
    }

    /// The button was used.
    /// - Returns: where to go.
    func take() -> TimeInterval? {
        switch offer {
        case .skip(let part):
            let next = opening(after: part), goal = next?.end ?? part.end
            jump = Jump(part: part, goal: goal, from: time)
            // Whoever presses it means it, so there is a way back only where a single list may be wrong.
            let isAgreed = part.isAgreed && next?.isAgreed ?? true
            set(isAgreed ? nil : .back(part), alone: !isAgreed)
            return goal
        case .back(let part):
            let from = jump?.from
            jump = nil
            set(nil, alone: false)
            return from ?? part.start
        case nil: return nil
        }
    }

    /// The opening often follows a recap at once, and then one step is enough for both.
    private func opening(after recap: SkipPart) -> SkipPart? {
        guard recap.kind == .recap, choice(.recap) == choice(.opening) else { return nil }
        return parts.first { $0.kind == .opening && $0.isSure && $0.start > recap.end - 2 && $0.start < recap.end + 5 && $0.end > recap.end }
    }

    /// Credits that run to the end lead nowhere.
    private func isOffered(_ part: SkipPart) -> Bool {
        choice(part.kind) != .never && !(part.kind.isLate && length > 0 && part.end > length - 8)
    }

    private func isSureToSkip(_ part: SkipPart) -> Bool {
        // A list that is wrong must not throw the viewer out of a film.
        guard isSeries, part.isSure, length > 0, part.kind.isLate ? part.start > length / 2 : part.end < length / 2 else { return false }
        return !done.contains { $0.kind == part.kind && abs($0.start - part.start) < 30 }
    }

    /// Only what changed, because each change draws the button again.
    private func set(_ offer: Offer?, alone: Bool) {
        if offer != self.offer { self.offer = offer }
        if alone != standsAlone { standsAlone = alone }
    }
}
