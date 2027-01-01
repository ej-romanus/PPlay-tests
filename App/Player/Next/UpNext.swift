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
        /// Nothing follows, but there are other titles like it. `standsAlone` for as long as it is there without the controls.
        case over(standsAlone: Bool)

        /// Outside of known credits it may lie over a scene, so until the last seconds it is no more than a line.
        var isSmall: Bool { if case .next(let seconds, false) = self { seconds ?? .max > 10 } else { false } }
        /// It has the corner for itself.
        var isLarge: Bool { if case .over = self { false } else { !isSmall } }
    }

    /// What the viewer set.
    struct Wishes: Equatable {
        var playsNext = true
        /// How many episodes may play without a touch. 0 for any number.
        var limit = 3
        var credits = SkipChoice.button
        /// How long there is to answer, in seconds.
        var countdown = UpNext.countdown

        static var saved: Wishes {
            Wishes(playsNext: PlaybackSettings.playsNext, limit: PlaybackSettings.asksAfter, credits: PlaybackSettings.choice(for: .credits),
                   countdown: Device.needsTime ? 30 : UpNext.countdown)
        }
    }

    /// When it is time to offer it.
    struct Closing: Equatable {
        var offer: TimeInterval
        /// The offer is at the credits, and nothing comes after them.
        var isCredits = false
        /// Sure enough of that to leave before the end. A single list that is wrong would cut off the last act.
        var mayLeave = true
    }

    private(set) var card: Card?
    /// The viewer wants to see the credits.
    @ObservationIgnored private var isDismissed = false
    @ObservationIgnored private var last: TimeInterval?
    /// How long the card has counted, in seconds of the clock on the wall.
    @ObservationIgnored private var counted: TimeInterval = 0
    /// Nobody had touched anything for long when it was first offered. A card that counts doesn't become a question.
    @ObservationIgnored private var isLong: Bool?

    static let countdown: TimeInterval = 10
    /// Without known credits it is offered this long before the end.
    private static let usual: TimeInterval = 30
    /// A scene after the credits is part of the episode, so then there is only a short moment.
    private static let short: TimeInterval = 8
    /// How long an offer stays that may be too early.
    private static let early: TimeInterval = 12
    /// Three episodes of a short series are less than one film, so it also takes this long before it asks.
    static let long: TimeInterval = 2 * 3600

    /// - Parameters:
    ///   - parts: the sure ones among what can be skipped.
    ///   - alone: how many episodes began by themselves since the last touch.
    ///   - untouched: how long ago that was.
    ///   - isWatching: it plays in front of the viewer, and nobody is doing anything with it.
    /// - Returns: true to start the next one now.
    func moved(to time: TimeInterval, of length: TimeInterval, parts: [SkipPart], speed: Double, alone: Int, untouched: TimeInterval = 0,
               isWatching: Bool, wishes: Wishes) -> Bool {
        let passed = last.map { time - $0 } ?? 0
        last = time
        guard length > 0 else { return false }
        let closing = Self.closing(length, parts, wishes.credits)
        guard time >= closing.offer else {
            // Gone back from the credits.
            (isDismissed, counted, isLong) = (false, 0, nil)
            set(nil)
            return false
        }
        let isLong = isLong ?? (untouched >= Self.long)
        self.isLong = isLong
        guard !isDismissed else { return false }
        // The film has the screen for itself again after a moment, until its last seconds.
        if !closing.mayLeave, length - time > Self.usual {
            set(time - closing.offer < Self.early ? .next(seconds: nil, isInCredits: false) : nil)
            return false
        }
        if wishes.asksFirst(alone, isLong) {
            set(.asking(episodes: alone + 1))
            return false
        }
        guard wishes.playsNext else {
            set(.next(seconds: nil, isInCredits: closing.isCredits && closing.mayLeave))
            return false
        }
        guard closing.isCredits, closing.mayLeave else {
            // It may be a scene, so it plays to its end.
            set(.next(seconds: Self.whole((length - time) / max(0.1, speed)), isInCredits: false))
            return false
        }
        // Not for a viewer who went into the credits to see something there.
        if isWatching, wishes.credits == .atOnce, time - closing.offer < 5 { return true }
        // From when the card is there, and not for a jump.
        if isWatching, case .next = card, passed > 0, passed < 3 { counted += passed / max(0.1, speed) }
        // Back from the small window, there is a moment to see what comes.
        if isWatching, counted >= wishes.countdown { return true }
        set(.next(seconds: Self.whole(wishes.countdown - counted), isInCredits: true))
        return false
    }

    /// Nothing comes after this one, and in its credits nobody misses anything by looking at what else there is. Call it in place of `moved`.
    func closes(at time: TimeInterval, of length: TimeInterval, parts: [SkipPart]) {
        forget()
        guard length > 0, let start = parts.first(where: { $0.isSure && $0.kind == .credits && $0.start >= length * 0.75 && $0.end > length - 8 })?.start,
              time >= start else { return set(nil) }
        set(.over(standsAlone: time - start < Self.early))
    }

    /// The film is over.
    /// - Parameter isSeen: the viewer has the player in front of them. Nothing starts out of sight.
    /// - Returns: true to start the next one now.
    func ended(alone: Int, untouched: TimeInterval = 0, isSeen: Bool, wishes: Wishes) -> Bool {
        if wishes.asksFirst(alone, isLong ?? (untouched >= Self.long)) {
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
        forget()
        set(nil)
    }

    private func forget() { (isDismissed, last, counted, isLong) = (false, nil, 0, nil) }

    /// Only what changed, because each change draws the card again.
    private func set(_ card: Card?) { if card != self.card { self.card = card } }

    private static func whole(_ seconds: TimeInterval) -> Int { max(1, Int(seconds.rounded(.up))) }

    /// Credits that run to the end are the moment for the next episode.
    static func closing(_ length: TimeInterval, _ parts: [SkipPart], _ credits: SkipChoice) -> Closing {
        let usual = Closing(offer: length - min(Self.usual, length / 4)), short = Closing(offer: length - min(Self.short, length / 4))
        let late = late(parts)
        var closing = usual
        for (at, first) in late.enumerated() where first.kind == .credits && first.start >= length / 2 && length - first.start <= 600 {
            if length - Self.end(of: at, in: late) <= 8 {
                // Whoever wants to see them all is only asked in their last seconds.
                return credits == .never ? short : Closing(offer: first.start, isCredits: true,
                                                           mayLeave: first.isAgreed || length - first.start <= max(150, length * 0.08))
            }
            closing = short
        }
        return closing
    }

    /// Where the credits begin with which it is over. `nil` unless that is agreed, as a film is then taken for seen.
    static func credits(_ length: TimeInterval, _ parts: [SkipPart]) -> TimeInterval? {
        let late = late(parts)
        return late.indices.first { at in
            let first = late[at]
            return first.kind == .credits && first.isAgreed && first.start >= length / 2 && length - first.start <= 1500 && length - end(of: at, in: late) <= 8
        }.map { late[$0].start }
    }

    private static func late(_ parts: [SkipPart]) -> [SkipPart] {
        parts.filter { $0.isSure && $0.kind.isLate && $0.end > $0.start }.sorted { $0.start < $1.start }
    }

    /// A preview of the next episode often follows the credits.
    private static func end(of at: Int, in late: [SkipPart]) -> TimeInterval {
        late[(at + 1)...].reduce(late[at].end) { $1.start <= $0 + 6 ? max($0, $1.end) : $0 }
    }
}

private extension UpNext.Wishes {
    /// Whether to ask if anyone is still there, before the next one starts by itself.
    func asksFirst(_ alone: Int, _ isLong: Bool) -> Bool {
        playsNext && limit > 0 && alone + 1 >= limit && (limit != PlaybackSettings.usualAsking || isLong)
    }
}
