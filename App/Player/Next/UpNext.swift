import Foundation
import Observation

/// Decides when the next episode is offered, and when it starts by itself. It only counts: what it says is done elsewhere.
/// Main thread only.
@Observable
final class UpNext {
    enum Card: Equatable {
        /// With the seconds until it starts, or `nil` when that takes a touch.
        case next(seconds: Int?, isInCredits: Bool)
        /// So many episodes have played without a touch.
        case asking(episodes: Int)
    }

    /// What the viewer set.
    struct Wishes: Equatable {
        var playsNext = true
        /// How many episodes may play without a touch. 0 for any number.
        var limit = 3
        var credits = SkipChoice.button

        static var saved: Wishes {
            Wishes(playsNext: PlaybackSettings.playsNext, limit: PlaybackSettings.asksAfter, credits: PlaybackSettings.choice(for: .credits))
        }
    }

    /// When it is time to offer it.
    struct Closing: Equatable {
        var offer: TimeInterval
        /// The offer is at the credits, and nothing comes after them.
        var isCredits = false
    }

    private(set) var card: Card?
    /// The viewer wants to see the credits.
    @ObservationIgnored private var isDismissed = false
    @ObservationIgnored private var last: TimeInterval?
    /// How long the card has counted, in seconds of the clock on the wall.
    @ObservationIgnored private var counted: TimeInterval = 0

    static let countdown: TimeInterval = 10
    /// Without known credits it is offered this long before the end.
    private static let usual: TimeInterval = 30
    /// A scene after the credits is part of the episode, so then there is only a short moment.
    private static let short: TimeInterval = 8

    /// - Parameters:
    ///   - parts: the sure ones among what can be skipped.
    ///   - alone: how many episodes began by themselves since the last touch.
    ///   - isWatching: it plays, and nobody is doing anything with it.
    /// - Returns: true to start the next one now.
    func moved(to time: TimeInterval, of length: TimeInterval, parts: [SkipPart], speed: Double, alone: Int, isWatching: Bool,
               wishes: Wishes) -> Bool {
        let passed = last.map { time - $0 } ?? 0
        last = time
        guard length > 0 else { return false }
        let closing = Self.closing(length, parts, wishes.credits)
        guard time >= closing.offer else {
            // Gone back from the credits.
            isDismissed = false
            counted = 0
            set(nil)
            return false
        }
        guard !isDismissed else { return false }
        if wishes.asksFirst(alone) {
            set(.asking(episodes: alone + 1))
            return false
        }
        guard wishes.playsNext else {
            set(.next(seconds: nil, isInCredits: closing.isCredits))
            return false
        }
        guard closing.isCredits else {
            // It may be a scene, so it plays to its end.
            set(.next(seconds: Self.whole((length - time) / max(0.1, speed)), isInCredits: false))
            return false
        }
        // Not for a viewer who went into the credits to see something there.
        if isWatching, wishes.credits == .atOnce, time - closing.offer < 5 { return true }
        // From when the card is there, and not for a jump.
        if isWatching, case .next = card, passed > 0, passed < 3 { counted += passed / max(0.1, speed) }
        if counted >= Self.countdown { return true }
        set(.next(seconds: Self.whole(Self.countdown - counted), isInCredits: true))
        return false
    }

    /// The film is over.
    /// - Parameter isSeen: the viewer has the player in front of them. Nothing starts out of sight.
    /// - Returns: true to start the next one now.
    func ended(alone: Int, isSeen: Bool, wishes: Wishes) -> Bool {
        if wishes.asksFirst(alone) {
            set(.asking(episodes: alone + 1))
            return false
        }
        if wishes.playsNext, isSeen { return true }
        set(.next(seconds: nil, isInCredits: false))
        return false
    }

    /// The next one still starts at the end.
    func dismiss() {
        isDismissed = true
        set(nil)
    }

    /// For when there is no next one after all, or it is starting.
    func clear() {
        (isDismissed, last, counted) = (false, nil, 0)
        set(nil)
    }

    /// Only what changed, because each change draws the card again.
    private func set(_ card: Card?) { if card != self.card { self.card = card } }

    private static func whole(_ seconds: TimeInterval) -> Int { max(1, Int(seconds.rounded(.up))) }

    /// Credits that run to the end are the moment for the next episode.
    static func closing(_ length: TimeInterval, _ parts: [SkipPart], _ credits: SkipChoice) -> Closing {
        let usual = Closing(offer: length - min(Self.usual, length / 4)), short = Closing(offer: length - min(Self.short, length / 4))
        let late = parts.filter { $0.isSure && $0.kind.isLate && $0.end > $0.start }.sorted { $0.start < $1.start }
        var closing = usual
        for (at, first) in late.enumerated() where first.kind == .credits && first.start >= length / 2 && length - first.start <= 600 {
            // A preview of the next episode often follows the credits.
            let end = late[(at + 1)...].reduce(first.end) { $1.start <= $0 + 6 ? max($0, $1.end) : $0 }
            if length - end <= 8 {
                // Whoever wants to see them all is only asked in their last seconds.
                return credits == .never ? short : Closing(offer: first.start, isCredits: true)
            }
            closing = short
        }
        return closing
    }
}

private extension UpNext.Wishes {
    /// Whether to ask if anyone is still there, before the next one starts by itself.
    func asksFirst(_ alone: Int) -> Bool { playsNext && limit > 0 && alone + 1 >= limit }
}
