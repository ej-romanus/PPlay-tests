import Foundation
import Observation

/// Knows which part of the film can be left out now, and leaves it out by itself where the viewer wants that. It never moves
/// the film: it says where to. Main thread only.
@Observable
final class Skipper {
    enum Offer: Equatable {
        case skip(SkipPart)
        /// It was just skipped without being asked.
        case back(SkipPart)
    }

    /// What the button does now.
    private(set) var offer: Offer?
    /// The button is there while the controls are hidden too.
    private(set) var standsAlone = false

    /// What can be skipped, which the timeline marks too.
    private(set) var parts: [SkipPart] = []
    @ObservationIgnored private var length: TimeInterval = 0
    @ObservationIgnored private var isSeries = false
    @ObservationIgnored private let choice: (SkipKind) -> SkipChoice
    /// Those that were skipped by themselves. A viewer who goes back to one wants to see it.
    @ObservationIgnored private var done: [SkipPart] = []
    /// When the button came, in the film's time.
    @ObservationIgnored private var since: TimeInterval = 0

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
        let here = parts.filter { time >= $0.start && time < $0.end - Self.least && isOffered($0) }
        // The opening often follows a recap at once.
        if isWatching, let part = here.first(where: { choice($0.kind) == .atOnce && isSureToSkip($0) }) {
            done.append(part)
            set(.back(part), alone: true)
            return part.end
        }
        if case .back(let part) = offer, time > part.end - 3, time < part.end + Self.undo { return nil }
        guard let part = here.first else {
            set(nil, alone: false)
            return nil
        }
        // Its times can still change a little. A viewer who goes back to its start sees the button again.
        if case .skip(let last) = offer, last.kind == part.kind { since = min(since, time) } else { since = time }
        let choice = choice(part.kind)
        set(.skip(part), alone: choice != .brief || time - since < Self.briefly)
        return nil
    }

    /// The button was used.
    /// - Returns: where to go.
    func take() -> TimeInterval? {
        defer { set(nil, alone: false) }
        return switch offer {
        case .skip(let part): part.end
        case .back(let part): part.start
        case nil: nil
        }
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
